//! Automation hook executor (Phase 6b): writes the upload-result
//! JSON payload and spawns the configured executable with it,
//! serialized and spaced. Port of
//! `UploadRibbonViewModel.serializeandExecute`
//! (`VidUp.UI/ViewModels/UploadRibbonViewModel.cs:613-672`):
//! single-flight, minimum-interval wait before the payload write,
//! `lastExecution` stamped just before `proc.Start()`, and the
//! flight lock released on every path (BUG-19).
//!
//! Process launching sits behind [`ProcessSpawner`] so tests can
//! record spawns with a fake; no test ever launches a real process.

use crate::persistence::raw::automation::UploadResultAutomationInfo;
use crate::persistence::save::ContentStore;
use crate::tracer::Tracer;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Seam between the executor and the operating system. Implementations
/// must never wait for the spawned process to finish.
pub trait ProcessSpawner: Send + Sync {
    fn spawn(&self, exe: &Path, arg: &Path, cwd: &Path) -> Result<(), String>;
}

/// Production spawner: `Command::new(exe).current_dir(cwd).arg(arg)`
/// `.spawn()`, dropping the child handle without waiting (the C#
/// fire-and-forget behavior; the child runs to completion at the OS
/// level). A single argument is passed (deliberate hardening versus
/// C#'s unquoted concatenation, so paths with spaces work).
pub struct CommandSpawner;

impl ProcessSpawner for CommandSpawner {
    fn spawn(&self, exe: &Path, arg: &Path, cwd: &Path) -> Result<(), String> {
        std::process::Command::new(exe)
            .current_dir(cwd)
            .arg(arg)
            .spawn()
            .map(|_child| ())
            .map_err(|error| format!("failed to spawn {exe:?} with {arg:?}: {error}"))
    }
}

/// Payload file name, C# `UploadRibbonViewModel.cs:650`:
/// `automationinfo_uploadfinished_{midText}_{DateTime.Now:yyyy-MM-dd_HH-mm-ss-fff}_{Guid.NewGuid().ToString("N").Substring(0, 8)}.json`.
/// The Rust `Uuid::simple()` rendering is the hyphen-less hex that
/// C#'s `"N"` format produces, so the first 8 chars correspond.
fn payload_file_name(mid_text: &str) -> String {
    let guid = uuid::Uuid::new_v4().simple().to_string();
    format!(
        "automationinfo_uploadfinished_{mid_text}_{}_{}.json",
        chrono::Local::now().format("%Y-%m-%d_%H-%M-%S-%3f"),
        &guid[..8]
    )
}

/// Serialized, spaced automation-hook execution. Shared as
/// `Arc<AutomationExecutor>`; all state is internally synchronized.
pub struct AutomationExecutor {
    spawner: Arc<dyn ProcessSpawner>,
    flight_lock: Mutex<()>,
    last_execution: Mutex<Option<Instant>>,
    /// Spacing override (test seam): when `Some`, replaces the live
    /// `automation_delay_in_seconds` settings read, so spacing tests
    /// run in milliseconds. Always present (not `#[cfg(test)]`);
    /// production never sets it, so production reads settings live
    /// on every execution. See [`set_delay_override`](Self::set_delay_override).
    delay_override: Mutex<Option<Duration>>,
}

impl AutomationExecutor {
    pub fn new(spawner: Arc<dyn ProcessSpawner>) -> Self {
        Self {
            spawner,
            flight_lock: Mutex::new(()),
            last_execution: Mutex::new(None),
            delay_override: Mutex::new(None),
        }
    }

    /// Test seam for the minimum-interval spacing: `Some(duration)`
    /// makes executions enforce that interval instead of the
    /// settings value; `None` restores the live settings read.
    #[allow(dead_code)] // test seam: production never sets the override
    pub(crate) fn set_delay_override(&self, delay: Option<Duration>) {
        *lock_unpoisoned(&self.delay_override) = delay;
    }

    /// The spacing for this execution: the override when set, else
    /// the live `automation_delay_in_seconds` setting (0 or negative
    /// means no wait, as in C#'s int-seconds comparison).
    fn effective_delay(&self, store: &ContentStore) -> Duration {
        if let Some(delay) = *lock_unpoisoned(&self.delay_override) {
            return delay;
        }
        let seconds = store.settings_snapshot().automation_delay_in_seconds;
        if seconds <= 0 {
            Duration::ZERO
        } else {
            Duration::from_secs(seconds as u64)
        }
    }

    /// Synchronous core (C# `serializeandExecute`): blank `exe_path`
    /// is a traced no-op; otherwise, under the single-flight lock,
    /// wait out the remaining spacing since the last execution
    /// (never on the first), write the payload via
    /// `ContentStore::write_upload_result`, stamp `last_execution`
    /// immediately before spawning, and spawn with the exe's parent
    /// directory as cwd (falling back to the store's data directory
    /// when the exe path has none, C# parity). Failures return
    /// `Err` for the caller to trace; the flight lock is released
    /// on every path, including write and spawn failures (BUG-19).
    pub fn execute(
        &self,
        store: &ContentStore,
        tracer: &Tracer,
        exe_path: &str,
        mid_text: &str,
        template_name: Option<&str>,
        uploaded_files: &[(String, String)],
    ) -> Result<(), String> {
        if exe_path.trim().is_empty() {
            tracer.trace(&format!(
                "AutomationExecutor.execute: No execution file given, skipping execution ({mid_text})."
            ));
            return Ok(());
        }

        // C# parity (`new FileInfo(executeFile).FullName`, :653): a
        // relative exe path resolves against the process cwd before
        // spawn and before the parent-folder derivation below.
        let exe: PathBuf =
            std::path::absolute(exe_path).unwrap_or_else(|_| PathBuf::from(exe_path));

        // Single flight: the guard lives until this returns or
        // unwinds, so spacing, write and spawn are serialized and
        // the lock can never be leaked by an error path (BUG-19).
        let _flight = lock_unpoisoned(&self.flight_lock);

        let delay = self.effective_delay(store);
        let last = *lock_unpoisoned(&self.last_execution);
        if let Some(last) = last {
            if let Some(remaining) = delay.checked_sub(last.elapsed()) {
                if !remaining.is_zero() {
                    std::thread::sleep(remaining);
                }
            }
        }

        let info = UploadResultAutomationInfo {
            template_name: template_name.map(str::to_owned),
            uploaded_files: uploaded_files.iter().cloned().collect(),
        };
        let file_name = payload_file_name(mid_text);
        store
            .write_upload_result(&file_name, &info)
            .map_err(|error| format!("failed to write automation payload {file_name}: {error}"))?;

        let json_path = store.paths().dir.join(&file_name);
        let cwd: PathBuf = exe
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| store.paths().dir.clone());

        *lock_unpoisoned(&self.last_execution) = Some(Instant::now());
        self.spawner
            .spawn(&exe, &json_path, &cwd)
            .map_err(|error| format!("failed to spawn automation executable {exe_path}: {error}"))
    }

    /// Fire-and-forget wrapper: runs [`execute`](Self::execute) on a
    /// dedicated thread so the spacing wait never blocks the caller
    /// (the C# `Task.Run` equivalent). Takes owned `Arc`s and values
    /// because the work outlives the call. Any `execute` error, and
    /// even a thread-spawn failure, is traced — never panicked and
    /// never propagated into the upload flow.
    pub fn fire_and_forget(
        self: &Arc<Self>,
        store: Arc<ContentStore>,
        tracer: Arc<Tracer>,
        exe_path: String,
        mid_text: String,
        template_name: Option<String>,
        uploaded_files: Vec<(String, String)>,
    ) {
        let executor = self.clone();
        let thread_tracer = tracer.clone();
        let spawned = std::thread::Builder::new()
            .name("automation-hook".to_string())
            .spawn(move || {
                if let Err(error) = executor.execute(
                    &store,
                    &thread_tracer,
                    &exe_path,
                    &mid_text,
                    template_name.as_deref(),
                    &uploaded_files,
                ) {
                    thread_tracer.trace(&format!("AutomationExecutor.fire_and_forget: {error}"));
                }
            });
        if let Err(error) = spawned {
            tracer.trace(&format!(
                "AutomationExecutor.fire_and_forget: failed to spawn thread: {error}"
            ));
        }
    }
}

/// Startup cleanup (C# `MainWindowViewModel.deleteAutomationInfoFiles`):
/// deletes `automationinfo_uploadfinished_*.json` files directly in
/// `dir` (non-recursive), best-effort per file; a missing directory
/// is skipped silently.
pub fn delete_automation_info_files(dir: &Path) {
    const PREFIX: &str = "automationinfo_uploadfinished_";
    const SUFFIX: &str = ".json";
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        // C# `Directory.GetFiles` pattern matching on Windows is
        // case-insensitive, so prefix/suffix compare ignoring ASCII
        // case. `get` (not slicing) keeps multi-byte names safe.
        if name.len() >= PREFIX.len() + SUFFIX.len()
            && name
                .get(..PREFIX.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(PREFIX))
            && name
                .get(name.len() - SUFFIX.len()..)
                .is_some_and(|tail| tail.eq_ignore_ascii_case(SUFFIX))
        {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::StoragePaths;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    struct RecordedSpawn {
        exe: PathBuf,
        arg: PathBuf,
        cwd: PathBuf,
        at: Instant,
    }

    #[derive(Default)]
    struct RecordingState {
        calls: Mutex<Vec<RecordedSpawn>>,
        failure: Mutex<Option<String>>,
    }

    struct RecordingSpawner {
        state: Arc<RecordingState>,
    }

    impl ProcessSpawner for RecordingSpawner {
        fn spawn(&self, exe: &Path, arg: &Path, cwd: &Path) -> Result<(), String> {
            lock_unpoisoned(&self.state.calls).push(RecordedSpawn {
                exe: exe.to_path_buf(),
                arg: arg.to_path_buf(),
                cwd: cwd.to_path_buf(),
                at: Instant::now(),
            });
            match lock_unpoisoned(&self.state.failure).clone() {
                Some(message) => Err(message),
                None => Ok(()),
            }
        }
    }

    fn executor_with_recorder() -> (AutomationExecutor, Arc<RecordingState>) {
        let state = Arc::new(RecordingState::default());
        let spawner: Arc<dyn ProcessSpawner> = Arc::new(RecordingSpawner {
            state: state.clone(),
        });
        (AutomationExecutor::new(spawner), state)
    }

    fn store_in(dir: &Path) -> ContentStore {
        ContentStore::new(StoragePaths::from_dir(dir.to_path_buf()))
    }

    fn sample_files() -> Vec<(String, String)> {
        vec![
            (r"C:\Videos\a.mkv".to_string(), "Finished".to_string()),
            (r"C:\Videos\b.mkv".to_string(), "Failed".to_string()),
        ]
    }

    fn assert_payload_file_name(path: &Path, mid_text: &str, store_dir: &Path) {
        let name = path
            .file_name()
            .expect("payload path has a file name")
            .to_string_lossy()
            .into_owned();
        let prefix = format!("automationinfo_uploadfinished_{mid_text}_");
        assert!(
            name.starts_with(&prefix),
            "payload name {name:?} starts with {prefix:?}"
        );
        assert!(name.ends_with(".json"), "payload name {name:?} is JSON");
        assert_eq!(
            path.parent(),
            Some(store_dir),
            "payload is written under the store dir: {path:?}"
        );
        let stem = &name[..name.len() - ".json".len()];
        let guid8 = stem.rsplit('_').next().expect("guid8 segment");
        assert_eq!(guid8.len(), 8, "guid8 segment of {name:?}");
        assert!(
            guid8.chars().all(|ch| ch.is_ascii_hexdigit()),
            "guid8 segment {guid8:?} of {name:?} is hex"
        );
    }

    #[test]
    fn execute_spawns_with_payload_and_template_name() {
        let tmp = tempfile::tempdir().unwrap();
        let store = store_in(tmp.path());
        let tracer = Tracer::new();
        let (executor, state) = executor_with_recorder();
        let exe = tmp.path().join("tools").join("hook.exe");

        executor
            .execute(
                &store,
                &tracer,
                exe.to_str().unwrap(),
                "template",
                Some("Template One"),
                &sample_files(),
            )
            .unwrap();

        let calls = lock_unpoisoned(&state.calls);
        assert_eq!(calls.len(), 1);
        let call = &calls[0];
        assert_eq!(call.exe, exe);
        assert_eq!(call.cwd, tmp.path().join("tools"));
        assert_payload_file_name(&call.arg, "template", tmp.path());

        let value: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&call.arg).unwrap()).unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "templateName": "Template One",
                "uploadedFiles": {
                    r"C:\Videos\a.mkv": "Finished",
                    r"C:\Videos\b.mkv": "Failed",
                },
            })
        );
    }

    #[test]
    fn execute_without_template_name_omits_the_field() {
        let tmp = tempfile::tempdir().unwrap();
        let store = store_in(tmp.path());
        let tracer = Tracer::new();
        let (executor, state) = executor_with_recorder();
        let exe = tmp.path().join("hook.exe");

        executor
            .execute(
                &store,
                &tracer,
                exe.to_str().unwrap(),
                "each",
                None,
                &sample_files(),
            )
            .unwrap();

        let calls = lock_unpoisoned(&state.calls);
        assert_eq!(calls.len(), 1);
        let call = &calls[0];
        assert_eq!(call.exe, exe);
        // No parent component beyond the store root join: the exe sits
        // directly in tmp, so its parent is the tmp dir itself.
        assert_eq!(call.cwd, tmp.path());
        assert_payload_file_name(&call.arg, "each", tmp.path());

        let value: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&call.arg).unwrap()).unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "uploadedFiles": {
                    r"C:\Videos\a.mkv": "Finished",
                    r"C:\Videos\b.mkv": "Failed",
                },
            })
        );
        assert!(
            value.get("templateName").is_none(),
            "templateName omitted entirely: {value}"
        );
    }

    #[test]
    fn execute_with_blank_exe_path_is_a_noop() {
        let tmp = tempfile::tempdir().unwrap();
        let store = store_in(tmp.path());
        let tracer = Tracer::new();
        let (executor, state) = executor_with_recorder();

        for blank in ["", "   ", "\t"] {
            executor
                .execute(&store, &tracer, blank, "each", None, &sample_files())
                .unwrap();
        }

        assert!(
            lock_unpoisoned(&state.calls).is_empty(),
            "blank exe path spawns nothing"
        );
        let leftovers: Vec<_> = std::fs::read_dir(tmp.path())
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with("automationinfo_uploadfinished_"))
            .collect();
        assert!(
            leftovers.is_empty(),
            "blank exe path writes no payload: {leftovers:?}"
        );
    }

    #[test]
    fn execute_waits_the_spacing_between_consecutive_runs() {
        let tmp = tempfile::tempdir().unwrap();
        let store = store_in(tmp.path());
        let tracer = Tracer::new();
        let (executor, state) = executor_with_recorder();
        // Test-only seam: milliseconds instead of the settings' seconds.
        executor.set_delay_override(Some(Duration::from_millis(200)));
        let exe = tmp.path().join("hook.exe").to_string_lossy().into_owned();

        // Warm the store's first-write path (backup scan + first
        // atomic write) with a throwaway executor, so the measured
        // first execution below reflects only executor behavior.
        let (warmup, _warmup_state) = executor_with_recorder();
        warmup
            .execute(&store, &tracer, &exe, "each", None, &sample_files())
            .unwrap();

        let started = Instant::now();
        executor
            .execute(&store, &tracer, &exe, "each", None, &sample_files())
            .unwrap();
        executor
            .execute(&store, &tracer, &exe, "each", None, &sample_files())
            .unwrap();

        let calls = lock_unpoisoned(&state.calls);
        assert_eq!(calls.len(), 2);
        let first_delay = calls[0].at.duration_since(started);
        assert!(
            first_delay < Duration::from_millis(150),
            "first execution never waits: {first_delay:?}"
        );
        let spacing = calls[1].at.duration_since(calls[0].at);
        assert!(
            spacing >= Duration::from_millis(170),
            "second execution waited out the spacing: {spacing:?}"
        );
        assert!(
            spacing < Duration::from_secs(2),
            "spacing wait is bounded: {spacing:?}"
        );
    }

    #[test]
    fn spawn_failure_releases_the_flight_lock() {
        let tmp = tempfile::tempdir().unwrap();
        let store = store_in(tmp.path());
        let tracer = Tracer::new();
        let (executor, state) = executor_with_recorder();
        let exe = tmp.path().join("hook.exe").to_string_lossy().into_owned();

        *lock_unpoisoned(&state.failure) = Some("boom-spawn".to_string());
        let error = executor
            .execute(&store, &tracer, &exe, "each", None, &sample_files())
            .expect_err("spawn failure surfaces as Err");
        assert!(
            error.contains("boom-spawn"),
            "error carries spawner message: {error}"
        );

        *lock_unpoisoned(&state.failure) = None;
        executor
            .execute(&store, &tracer, &exe, "each", None, &sample_files())
            .expect("next execution proceeds after a spawn failure");
        assert_eq!(lock_unpoisoned(&state.calls).len(), 2);
    }

    #[test]
    fn write_failure_releases_the_flight_lock() {
        let tmp = tempfile::tempdir().unwrap();
        let store = store_in(tmp.path());
        let tracer = Tracer::new();
        let (executor, state) = executor_with_recorder();
        let exe = tmp.path().join("hook.exe").to_string_lossy().into_owned();

        // A mid_text carrying a separator makes the payload file name
        // invalid for write_upload_result's single-component check.
        let error = executor
            .execute(&store, &tracer, &exe, "bad/mid", None, &sample_files())
            .expect_err("payload write failure surfaces as Err");
        assert!(!error.is_empty(), "write error is described: {error}");
        assert!(
            lock_unpoisoned(&state.calls).is_empty(),
            "nothing spawns when the payload cannot be written"
        );

        executor
            .execute(&store, &tracer, &exe, "each", None, &sample_files())
            .expect("next execution proceeds after a write failure");
        assert_eq!(lock_unpoisoned(&state.calls).len(), 1);
    }

    #[test]
    fn fire_and_forget_runs_execute_on_a_thread() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Arc::new(store_in(tmp.path()));
        let tracer = Arc::new(Tracer::new());
        let (executor, state) = executor_with_recorder();
        let executor = Arc::new(executor);
        let exe = tmp.path().join("hook.exe").to_string_lossy().into_owned();

        executor.fire_and_forget(store, tracer, exe, "each".to_string(), None, sample_files());

        let deadline = Instant::now() + Duration::from_secs(2);
        while lock_unpoisoned(&state.calls).is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        let calls = lock_unpoisoned(&state.calls);
        assert_eq!(calls.len(), 1, "fire_and_forget thread spawned once");
        assert!(calls[0].arg.exists(), "payload written: {:?}", calls[0].arg);
    }

    #[test]
    fn delete_automation_info_files_removes_only_the_matching_pattern() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let matching = [
            "automationinfo_uploadfinished_each_2026-01-01_00-00-00-000_abcd1234.json",
            "automationinfo_uploadfinished_template_x.json",
            "automationinfo_uploadfinished_.json",
            // C# Directory.GetFiles pattern matching on Windows is
            // case-insensitive, so mixed/upper-case leftovers go too.
            "AUTOMATIONINFO_UPLOADFINISHED_EACH_2026.JSON",
            "AutomationInfo_UploadFinished_Template_X.Json",
        ];
        let kept = [
            "automationinfo_uploadfinished_each_x.txt",
            "automationinfo_other_2026.json",
            "AUTOMATIONINFO_OTHER_2026.JSON",
            "uploads.json",
            "xautomationinfo_uploadfinished_each_x.json",
        ];
        for name in matching.iter().chain(kept.iter()) {
            std::fs::write(dir.join(name), "x").unwrap();
        }
        let nested = dir.join("sub");
        std::fs::create_dir(&nested).unwrap();
        let nested_file = nested.join("automationinfo_uploadfinished_each_nested.json");
        std::fs::write(&nested_file, "x").unwrap();

        delete_automation_info_files(dir);

        for name in matching {
            assert!(!dir.join(name).exists(), "matching file removed: {name}");
        }
        for name in kept {
            assert!(dir.join(name).exists(), "non-matching file kept: {name}");
        }
        assert!(nested_file.exists(), "cleanup is non-recursive");

        // A missing directory is skipped silently.
        delete_automation_info_files(&dir.join("does-not-exist"));
    }

    #[test]
    fn execute_absolutizes_relative_exe_path_against_cwd() {
        let tmp = tempfile::tempdir().unwrap();
        let store = store_in(tmp.path());
        let tracer = Tracer::new();
        let (executor, state) = executor_with_recorder();
        let cwd = std::env::current_dir().unwrap();

        executor
            .execute(
                &store,
                &tracer,
                "tools/hook.exe",
                "each",
                None,
                &sample_files(),
            )
            .unwrap();

        let calls = lock_unpoisoned(&state.calls);
        assert_eq!(calls.len(), 1);
        // C# `new FileInfo(executeFile).FullName` parity: a relative
        // exe path resolves against the process cwd before spawn and
        // before the parent-folder cwd derivation.
        assert_eq!(calls[0].exe, cwd.join("tools").join("hook.exe"));
        assert_eq!(calls[0].cwd, cwd.join("tools"));
    }
}
