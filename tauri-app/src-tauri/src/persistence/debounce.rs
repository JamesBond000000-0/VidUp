//! Debounced/coalesced saves for the all-uploads and template-list
//! files (mirrors the C# `JsonSerializationContent` debounce timers,
//! P-4): edit-driven callers schedule a save, bursts collapse into
//! one write 250 ms after the last schedule (trailing reset).
//! Implemented as a std worker thread with a `Mutex` state and a
//! `Condvar`; callbacks run outside the lock. Callback failures are
//! swallowed silently (the C# timer callbacks catch-and-trace; the
//! tracer is a Phase-later concern, so there is deliberately no
//! `eprintln!` here). [`Debouncer::stop`] flushes pending saves
//! first, then disables scheduling and joins the worker.
//! `Drop` shuts the thread down without flushing.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{JoinHandle, ThreadId};
use std::time::{Duration, Instant};

/// Trailing debounce delay (C# `debounceMilliseconds = 250`).
pub const DEBOUNCE_DELAY: Duration = Duration::from_millis(250);

struct DebounceState {
    pending_all_uploads: bool,
    pending_template_list: bool,
    deadline_all_uploads: Option<Instant>,
    deadline_template_list: Option<Instant>,
    stopped: bool,
}

type Callback = Arc<dyn Fn() + Send + Sync>;

/// Runs one callback, swallowing any panic so the worker thread
/// (and `flush_pending` callers) survive a failing save, mirroring
/// the C# timer callbacks' catch-all.
fn run_quietly(callback: &Callback) {
    let _ = catch_unwind(AssertUnwindSafe(|| callback()));
}

fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Trailing-edge debouncer for the two edit-driven saves.
pub struct Debouncer {
    state: Arc<Mutex<DebounceState>>,
    condvar: Arc<Condvar>,
    handle: Mutex<Option<JoinHandle<()>>>,
    worker_id: Arc<Mutex<Option<ThreadId>>>,
    on_all_uploads: Callback,
    on_template_list: Callback,
}

impl Debouncer {
    /// Creates the debouncer and spawns its worker thread. The
    /// callbacks perform the actual saves (for `ContentStore` they
    /// call the synchronous serialize methods and ignore their
    /// errors, matching the C# catch-and-trace swallow).
    pub fn new(on_all_uploads: Callback, on_template_list: Callback) -> Self {
        let state = Arc::new(Mutex::new(DebounceState {
            pending_all_uploads: false,
            pending_template_list: false,
            deadline_all_uploads: None,
            deadline_template_list: None,
            stopped: false,
        }));
        let condvar = Arc::new(Condvar::new());
        let worker_id = Arc::new(Mutex::new(None::<ThreadId>));
        let thread = {
            let state = state.clone();
            let condvar = condvar.clone();
            let all = on_all_uploads.clone();
            let templates = on_template_list.clone();
            let worker_id = worker_id.clone();
            std::thread::spawn(move || {
                *lock_unpoisoned(&worker_id) = Some(std::thread::current().id());
                worker_loop(&state, &condvar, &all, &templates);
            })
        };
        Self {
            state,
            condvar,
            handle: Mutex::new(Some(thread)),
            worker_id,
            on_all_uploads,
            on_template_list,
        }
    }

    /// Schedules a trailing all-uploads save (250 ms after the last
    /// schedule). No-op after [`stop`](Self::stop) or while disabled
    /// by the owning store.
    pub fn schedule_all_uploads(&self) {
        let mut state = lock_unpoisoned(&self.state);
        if state.stopped {
            return;
        }
        state.pending_all_uploads = true;
        state.deadline_all_uploads = Some(Instant::now() + DEBOUNCE_DELAY);
        self.condvar.notify_all();
    }

    /// Schedules a trailing template-list save. See
    /// [`schedule_all_uploads`](Self::schedule_all_uploads).
    pub fn schedule_template_list(&self) {
        let mut state = lock_unpoisoned(&self.state);
        if state.stopped {
            return;
        }
        state.pending_template_list = true;
        state.deadline_template_list = Some(Instant::now() + DEBOUNCE_DELAY);
        self.condvar.notify_all();
    }

    /// Runs any pending saves synchronously now and consumes them
    /// (called on shutdown so a scheduled save is never lost just
    /// because the process ends within 250 ms).
    pub fn flush_pending(&self) {
        let (do_all, do_templates) = {
            let mut state = lock_unpoisoned(&self.state);
            let do_all = state.pending_all_uploads;
            let do_templates = state.pending_template_list;
            state.pending_all_uploads = false;
            state.pending_template_list = false;
            state.deadline_all_uploads = None;
            state.deadline_template_list = None;
            (do_all, do_templates)
        };
        if do_all {
            run_quietly(&self.on_all_uploads);
        }
        if do_templates {
            run_quietly(&self.on_template_list);
        }
    }

    /// Flushes pending saves, then disables scheduling and joins
    /// the worker thread. Idempotent.
    pub fn stop(&self) {
        self.flush_pending();
        self.shutdown();
    }

    fn shutdown(&self) {
        {
            let mut state = lock_unpoisoned(&self.state);
            state.stopped = true;
            state.pending_all_uploads = false;
            state.pending_template_list = false;
            state.deadline_all_uploads = None;
            state.deadline_template_list = None;
        }
        self.condvar.notify_all();
        let handle = lock_unpoisoned(&self.handle).take();
        if let Some(handle) = handle {
            let worker = *lock_unpoisoned(&self.worker_id);
            if worker != Some(std::thread::current().id()) {
                let _ = handle.join();
            }
        }
    }
}

impl Drop for Debouncer {
    fn drop(&mut self) {
        // No flush on drop (explicit stop() flushes); just make sure
        // the worker thread cannot outlive the debouncer.
        self.shutdown();
    }
}

fn worker_loop(
    state: &Arc<Mutex<DebounceState>>,
    condvar: &Arc<Condvar>,
    on_all_uploads: &Callback,
    on_template_list: &Callback,
) {
    let mut guard = lock_unpoisoned(state);
    loop {
        if guard.stopped {
            return;
        }
        let now = Instant::now();
        let mut do_all = false;
        let mut do_templates = false;
        if guard.pending_all_uploads
            && guard
                .deadline_all_uploads
                .is_some_and(|deadline| deadline <= now)
        {
            guard.pending_all_uploads = false;
            guard.deadline_all_uploads = None;
            do_all = true;
        }
        if guard.pending_template_list
            && guard
                .deadline_template_list
                .is_some_and(|deadline| deadline <= now)
        {
            guard.pending_template_list = false;
            guard.deadline_template_list = None;
            do_templates = true;
        }
        if do_all || do_templates {
            drop(guard);
            if do_all {
                run_quietly(on_all_uploads);
            }
            if do_templates {
                run_quietly(on_template_list);
            }
            guard = lock_unpoisoned(state);
            continue;
        }

        // Wait until the nearest pending deadline (or indefinitely
        // when nothing is pending); spurious wakeups re-loop.
        let mut nearest: Option<Instant> = None;
        for (pending, deadline) in [
            (guard.pending_all_uploads, guard.deadline_all_uploads),
            (guard.pending_template_list, guard.deadline_template_list),
        ] {
            if pending {
                if let Some(deadline) = deadline {
                    nearest = Some(match nearest {
                        Some(current) => current.min(deadline),
                        None => deadline,
                    });
                }
            }
        }
        guard = match nearest {
            Some(deadline) => {
                let remaining = deadline.saturating_duration_since(Instant::now());
                condvar
                    .wait_timeout(guard, remaining)
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .0
            }
            None => condvar
                .wait(guard)
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        };
    }
}

#[cfg(test)]
mod tests {
    use crate::persistence::debounce::Debouncer;
    use crate::persistence::paths::StoragePaths;
    use crate::persistence::save::ContentStore;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    fn counting_debouncer() -> (Debouncer, Arc<AtomicUsize>, Arc<AtomicUsize>) {
        let all = Arc::new(AtomicUsize::new(0));
        let templates = Arc::new(AtomicUsize::new(0));
        let all_cb = all.clone();
        let tpl_cb = templates.clone();
        let debouncer = Debouncer::new(
            Arc::new(move || {
                all_cb.fetch_add(1, Ordering::SeqCst);
            }),
            Arc::new(move || {
                tpl_cb.fetch_add(1, Ordering::SeqCst);
            }),
        );
        (debouncer, all, templates)
    }

    fn wait_for_count(counter: &AtomicUsize, want: usize, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if counter.load(Ordering::SeqCst) >= want {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        counter.load(Ordering::SeqCst) >= want
    }

    #[test]
    fn debounce_trailing_reset_writes_once_after_last_schedule() {
        let (debouncer, all, _templates) = counting_debouncer();
        debouncer.schedule_all_uploads();
        std::thread::sleep(Duration::from_millis(100));
        let last_schedule = Instant::now();
        debouncer.schedule_all_uploads();

        // 100 ms after the last schedule is well before the 250 ms
        // trailing deadline: no write yet.
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(all.load(Ordering::SeqCst), 0);

        assert!(
            wait_for_count(&all, 1, Duration::from_secs(5)),
            "one coalesced write fires"
        );
        assert!(
            last_schedule.elapsed() >= Duration::from_millis(240),
            "write happens only after the trailing 250ms (lower bound)"
        );
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(all.load(Ordering::SeqCst), 1, "exactly one write");
        debouncer.stop();
    }

    #[test]
    fn debounce_flush_pending_writes_immediately_and_consumes() {
        let (debouncer, _all, templates) = counting_debouncer();
        debouncer.schedule_template_list();
        debouncer.flush_pending();
        assert_eq!(
            templates.load(Ordering::SeqCst),
            1,
            "flush writes synchronously, before any delay"
        );
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(
            templates.load(Ordering::SeqCst),
            1,
            "flushed job does not fire again at its deadline"
        );
        debouncer.stop();
    }

    #[test]
    fn debounce_stop_flushes_then_disables_and_is_idempotent() {
        let (debouncer, all, _templates) = counting_debouncer();
        debouncer.schedule_all_uploads();
        debouncer.stop();
        assert_eq!(all.load(Ordering::SeqCst), 1, "stop flushes pending");

        // After stop, scheduling is a no-op and a second stop is safe.
        debouncer.schedule_all_uploads();
        debouncer.stop();
        std::thread::sleep(Duration::from_millis(350));
        assert_eq!(all.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn content_store_debouncer_integration_writes_and_stop_flushes() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ContentStore::new_arc(StoragePaths::from_dir(tmp.path().to_path_buf()));

        store.schedule_all_uploads();
        store.flush_pending();
        assert!(
            tmp.path().join("uploads.json").exists(),
            "flush_pending writes uploads through the store"
        );

        store.schedule_template_list();
        assert!(store.stop(), "store stop drains");
        assert!(
            tmp.path().join("templatelist.json").exists(),
            "store stop flushes the pending template save first"
        );
        assert!(!store.is_enabled());
    }
}
