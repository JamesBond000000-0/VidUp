use crate::tracer::Tracer;
use std::marker::PhantomData;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

/// RAII guard that keeps the system from sleeping while it is held.
///
/// `SetThreadExecutionState` applies to the calling thread only, so
/// `acquire`, `release`, and drop must happen on the same thread
/// (the BUG-02 lesson from `PowerSavingHelper` on the .NET side).
/// The `_not_send` marker (`PhantomData<*mut ()>`) makes the guard
/// `!Send`/`!Sync`, enforcing same-thread acquire/release/drop at
/// compile time. Dropping the guard releases the execution state.
pub struct ExecutionStateGuard {
    held: bool,
    /// `GetLastError` code captured at a failed `acquire` (Windows);
    /// `None` before any acquire or after a successful one.
    acquire_error: Option<u32>,
    _not_send: PhantomData<*mut ()>,
}

impl ExecutionStateGuard {
    /// An unacquired guard; call [`ExecutionStateGuard::acquire`] on
    /// the thread that will hold and release it.
    pub fn new() -> Self {
        Self {
            held: false,
            acquire_error: None,
            _not_send: PhantomData,
        }
    }

    /// Last-error detail from a failed `acquire`, if one was recorded.
    pub fn last_acquire_error(&self) -> Option<u32> {
        self.acquire_error
    }
}

#[cfg(windows)]
impl ExecutionStateGuard {
    /// Acquires sleep inhibition on the calling thread. Returns
    /// `true` only when `SetThreadExecutionState` returned non-zero;
    /// `held` becomes true only on success. A failed acquire leaves
    /// the guard unheld (upload continues without inhibition, C#
    /// parity) and records the last-error code.
    pub fn acquire(&mut self) -> bool {
        // Already held: a previous acquire succeeded on this
        // thread, so the inhibition is in effect.
        if self.held {
            return true;
        }
        use windows::Win32::Foundation::GetLastError;
        use windows::Win32::System::Power::{
            ES_AWAYMODE_REQUIRED, ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
        };

        // Same flags as PowerSavingHelper.DisablePowerSaving:
        // ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_AWAYMODE_REQUIRED.
        // A zero return is failure (non-zero is the previous state).
        let previous = unsafe {
            SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_AWAYMODE_REQUIRED)
        };
        if previous.0 != 0 {
            self.held = true;
            self.acquire_error = None;
            true
        } else {
            // Capture immediately, before any other API call can
            // overwrite the thread's last-error value.
            let code = unsafe { GetLastError() }.0;
            self.held = false;
            self.acquire_error = Some(code);
            false
        }
    }

    pub fn release(&mut self) {
        if !self.held {
            return;
        }
        self.held = false;

        use windows::Win32::System::Power::{ES_CONTINUOUS, SetThreadExecutionState};

        // ES_CONTINUOUS only: clears the continuous requirement set by acquire.
        let _ = unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
}

#[cfg(not(windows))]
impl ExecutionStateGuard {
    pub fn acquire(&mut self) -> bool {
        self.held = true;
        self.acquire_error = None;
        true
    }

    pub fn release(&mut self) {
        if !self.held {
            return;
        }
        self.held = false;
    }
}

/// The user's Documents folder via
/// `SHGetKnownFolderPath(FOLDERID_Documents)` — the same resolution
/// .NET's `Environment.GetFolderPath(SpecialFolder.MyDocuments)`
/// performs, so OneDrive/registry-redirection of Documents is
/// honored. Returns `None` on any failure (callers fall back).
#[cfg(windows)]
pub fn documents_known_folder() -> Option<std::path::PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Documents, KF_FLAG_DEFAULT, SHGetKnownFolderPath};

    // SAFETY: SHGetKnownFolderPath returns a CoTaskMem-allocated
    // PWSTR the caller owns; it is freed with CoTaskMemFree below
    // exactly once. A null token (None) means the current user.
    unsafe {
        let path_ptr = match SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None) {
            Ok(path_ptr) if !path_ptr.is_null() => path_ptr,
            _ => return None,
        };
        let converted = path_ptr.to_string().ok().map(std::path::PathBuf::from);
        CoTaskMemFree(Some(path_ptr.as_ptr().cast::<std::ffi::c_void>()));
        converted
    }
}

#[cfg(not(windows))]
pub fn documents_known_folder() -> Option<std::path::PathBuf> {
    None
}

impl Drop for ExecutionStateGuard {
    fn drop(&mut self) {
        self.release();
    }
}

/// Thread-owning sleep inhibition for one upload session.
///
/// `SetThreadExecutionState` is thread-scoped and
/// [`ExecutionStateGuard`] is `!Send`, so the guard cannot live in
/// the async session task. This handle spawns a dedicated
/// `std::thread` that acquires the guard on that thread, blocks
/// until signaled, then drops the guard on the same thread before
/// exiting. The handle itself (channel sender + `JoinHandle` +
/// shared flag) is `Send` and is held in the session's spawn frame.
///
/// Failure is trace-only (C# parity): a failed acquire or thread
/// spawn is traced via the given tracer and never fails or blocks
/// the session. After acquiring, the owner thread waits only on
/// the stop signal, so [`SleepInhibitionHandle::stop`] and `Drop`
/// always complete promptly; a join error (owner-thread panic) is
/// ignored. Stop/drop after stop is a safe no-op.
pub struct SleepInhibitionHandle {
    stop_tx: Option<mpsc::Sender<()>>,
    join_handle: Option<std::thread::JoinHandle<()>>,
    acquired_flag: Arc<AtomicBool>,
}

impl SleepInhibitionHandle {
    pub fn start(tracer: Arc<Tracer>) -> Self {
        let acquired_flag = Arc::new(AtomicBool::new(false));
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let thread_acquired = Arc::clone(&acquired_flag);
        let thread_tracer = Arc::clone(&tracer);
        let spawn_result = std::thread::Builder::new()
            .name("vidup-sleep-inhibition".to_string())
            .spawn(move || {
                let mut guard = ExecutionStateGuard::new();
                if guard.acquire() {
                    thread_acquired.store(true, Ordering::SeqCst);
                } else {
                    let detail = guard
                        .last_acquire_error()
                        .map(|code| format!(" (last error {code})"))
                        .unwrap_or_default();
                    thread_tracer.trace(&format!(
                        "Sleep inhibition acquire failed; uploads continue without sleep inhibition{detail}"
                    ));
                }
                // Only wait: stop signal (or sender drop). Wakes
                // promptly on stop; no other hang path exists here.
                let _ = stop_rx.recv();
                // Release on this same thread before exiting (drop
                // also releases during unwind if anything panicked).
                drop(guard);
            });
        match spawn_result {
            Ok(join_handle) => Self {
                stop_tx: Some(stop_tx),
                join_handle: Some(join_handle),
                acquired_flag,
            },
            Err(error) => {
                tracer.trace(&format!(
                    "Sleep inhibition thread spawn failed ({error}); uploads continue without sleep inhibition"
                ));
                Self {
                    stop_tx: None,
                    join_handle: None,
                    acquired_flag,
                }
            }
        }
    }

    /// Whether the owner thread has successfully acquired sleep
    /// inhibition. Stays `false` on acquire failure.
    pub fn acquired(&self) -> bool {
        self.acquired_flag.load(Ordering::SeqCst)
    }

    /// Signals the owner thread to release and exit, then joins it.
    /// The following `Drop` is a no-op.
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            // Unbounded channel: send never blocks. Fails only if
            // the owner thread already panicked/exited — ignored.
            let _ = tx.send(());
        }
        if let Some(join_handle) = self.join_handle.take() {
            // Owner thread blocks only on the stop signal, so join
            // returns promptly; a panic there yields Err — ignored.
            let _ = join_handle.join();
        }
    }
}

impl Drop for SleepInhibitionHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tracer::Tracer;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    /// Polls `acquired` until it turns true or the deadline passes
    /// (no fixed sleeps: the owner thread reports asynchronously).
    fn wait_for_acquired(handle: &SleepInhibitionHandle, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if handle.acquired() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        handle.acquired()
    }

    /// Runs `f` on a helper thread and asserts it completes within
    /// `timeout`, so a hung stop/drop fails the test instead of
    /// hanging the whole suite.
    fn assert_completes_within<F>(timeout: Duration, what: &str, f: F)
    where
        F: FnOnce() + Send + 'static,
    {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            f();
            let _ = tx.send(());
        });
        rx.recv_timeout(timeout)
            .unwrap_or_else(|_| panic!("{what} did not complete within {timeout:?} (hang)"));
    }

    #[test]
    fn acquire_and_drop_do_not_panic_and_release_is_idempotent() {
        let mut guard = ExecutionStateGuard::new();
        let _ = guard.acquire();
        guard.release();
        guard.release();
        drop(guard);
    }

    #[test]
    fn sleep_inhibition_handle_acquires_then_stop_completes_without_hang() {
        let handle = SleepInhibitionHandle::start(Arc::new(Tracer::new()));
        assert!(
            wait_for_acquired(&handle, Duration::from_secs(2)),
            "sleep inhibition acquired within timeout"
        );
        // `stop(self)`: after its body runs, `Drop` also runs on the
        // moved value — that double path must be a safe no-op.
        assert_completes_within(Duration::from_secs(2), "stop", move || handle.stop());
    }

    #[test]
    fn sleep_inhibition_handle_drop_stops_owner_thread_without_hang() {
        let handle = SleepInhibitionHandle::start(Arc::new(Tracer::new()));
        assert!(
            wait_for_acquired(&handle, Duration::from_secs(2)),
            "sleep inhibition acquired within timeout"
        );
        assert_completes_within(Duration::from_secs(2), "drop", move || drop(handle));
    }

    #[cfg(windows)]
    #[test]
    fn documents_known_folder_resolves_to_existing_documents_dir() {
        let documents = documents_known_folder().expect("known folder resolves on this machine");
        assert!(
            documents.is_dir(),
            "not an existing directory: {documents:?}"
        );
        assert_eq!(
            documents.file_name().and_then(|name| name.to_str()),
            Some("Documents")
        );
    }

    #[test]
    fn held_transitions_on_acquire_and_release_and_stays_false() {
        let mut guard = ExecutionStateGuard::new();
        assert!(!guard.held);
        let acquired = guard.acquire();
        // `held` is true only when the OS call succeeded.
        assert_eq!(acquired, guard.held);
        guard.release();
        assert!(!guard.held);
        guard.release();
        assert!(!guard.held);
    }
}
