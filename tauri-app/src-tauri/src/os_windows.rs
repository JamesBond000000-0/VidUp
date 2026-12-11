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

/// OS operations behind the post-upload actions, isolated behind a
/// seam so callers (and tests) inject an implementation instead of
/// firing real power actions directly. The production
/// implementation is [`OsPostUploadExecutor`] below; tests use a
/// recording fake and never invoke the real suspend/shutdown.
pub trait PostUploadOsExecutor: Send + Sync {
    /// Sleep (`hibernate == false`) or hibernate (`true`) via
    /// Powrprof `SetSuspendState`. `Err` carries the last-error
    /// detail on failure.
    fn suspend(&self, hibernate: bool) -> Result<(), String>;
    /// Shut the system down via `SeShutdownPrivilege` +
    /// `ExitWindowsEx(EWX_SHUTDOWN, 0)` (C# `ShutDownHelper`
    /// parity; no `EWX_FORCE`). Any step failure is an `Err` with
    /// detail; the token handle is closed on every path.
    fn shutdown(&self) -> Result<(), String>;
    /// Whether a process whose (extension-stripped) name matches
    /// `process_name` is running. See the production impl for the
    /// snapshot-failure ruling.
    fn process_exists(&self, process_name: &str) -> bool;
}

/// Production [`PostUploadOsExecutor`] backed by Win32.
///
/// SAFETY: `suspend`/`shutdown` on this type suspend/hibernate or
/// shut down the machine when called — never invoke them from
/// tests or manual checks.
pub struct OsPostUploadExecutor;

/// Strips ONE trailing extension from a file name (the part after
/// the last `.`), mirroring .NET `Path.GetFileNameWithoutExtension`
/// for a plain file name WITH ONE deliberate deviation: a
/// leading-dot-only name such as `.exe` is kept intact here,
/// whereas .NET returns `""` for it (behavior unchanged;
/// dotfile-shaped names are not expected in postpone settings).
fn strip_one_extension(name: &str) -> &str {
    match name.rfind('.') {
        Some(0) | None => name,
        Some(idx) => &name[..idx],
    }
}

/// The process name for a postpone setting string: basename (over
/// both `\` and `/`) with ONE trailing extension removed — the
/// equivalent of C# `Path.GetFileNameWithoutExtension` at
/// `MainWindowViewModel.cs:824`. No trimming is performed (.NET
/// parity): whitespace is part of the name.
pub fn strip_process_name(setting: &str) -> String {
    let base = setting.rsplit(['\\', '/']).next().unwrap_or(setting);
    strip_one_extension(base).to_string()
}

/// Compares a ToolHelp `szExeFile` (basename + extension) against
/// an already-stripped target process name: strip ONE extension
/// from the exe file name, then compare ASCII-case-insensitively
/// (the .NET `GetProcessesByName` comparison). The target is NOT
/// stripped again — callers pass [`strip_process_name`] output, so
/// a multi-dot target like `foo.bar` stays intact.
pub fn process_name_matches(exe_file_name: &str, target_name: &str) -> bool {
    strip_process_name(exe_file_name).eq_ignore_ascii_case(target_name)
}

/// RAII token handle: closes the handle on drop, including every
/// early return in `shutdown` (the C# `finally` CloseHandle,
/// `ShutDownHelper.cs:82-88`). Wraps a zeroed/null sentinel before
/// `OpenProcessToken` succeeds, which is never closed.
#[cfg(windows)]
struct TokenHandle(windows::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Drop for TokenHandle {
    fn drop(&mut self) {
        use windows::Win32::Foundation::CloseHandle;
        if !self.0.is_invalid() && !self.0.0.is_null() {
            // SAFETY: the handle came from a successful
            // OpenProcessToken and is closed exactly once here.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(windows)]
impl PostUploadOsExecutor for OsPostUploadExecutor {
    fn suspend(&self, hibernate: bool) -> Result<(), String> {
        use windows::Win32::Foundation::GetLastError;
        use windows::Win32::System::Power::SetSuspendState;

        // C# parity (SuspendStateHelper / MainWindowViewModel Sleep
        // and Hibernate cases): SetSuspendState(hibernate, false,
        // false); a false return is failure, traced there with
        // GetLastWin32Error — surfaced here as the Err detail.
        // SAFETY: plain BOOL out-params; no pointers involved.
        if unsafe { SetSuspendState(hibernate, false, false) } {
            Ok(())
        } else {
            // Capture immediately before any other API call can
            // overwrite the thread's last-error value.
            let code = unsafe { GetLastError() }.0;
            Err(format!(
                "SetSuspendState(hibernate={hibernate}) failed (last error {code})"
            ))
        }
    }

    fn shutdown(&self) -> Result<(), String> {
        use windows::Win32::Foundation::{GetLastError, HANDLE, LUID};
        use windows::Win32::Security::{
            AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW,
            SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
        };
        use windows::Win32::System::Shutdown::{
            EWX_SHUTDOWN, ExitWindowsEx, SHTDN_REASON_MAJOR_OTHER, SHTDN_REASON_MINOR_OTHER,
        };
        use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
        use windows::core::{PCWSTR, w};

        // Mirrors ShutDownHelper.ExitWin (BUG-31 hardened): every
        // step is checked and any failure aborts with detail. The
        // TokenHandle RAII closes the token on every path,
        // including the early returns below.
        let mut token = TokenHandle(HANDLE::default());
        // SAFETY: GetCurrentProcess returns a pseudo-handle that
        // must not be closed; it is only passed to OpenProcessToken.
        let process = unsafe { GetCurrentProcess() };
        // SAFETY: token.0 is a valid out-param slot; on success it
        // holds an owned token handle closed by TokenHandle::drop.
        unsafe { OpenProcessToken(process, TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token.0) }
            .map_err(|e| format!("OpenProcessToken failed: {e}"))?;

        let mut luid = LUID::default();
        // SAFETY: null system name = local computer; w! literal is
        // a static NUL-terminated wide string; luid is a valid out slot.
        unsafe { LookupPrivilegeValueW(PCWSTR::null(), w!("SeShutdownPrivilege"), &mut luid) }
            .map_err(|e| format!("LookupPrivilegeValue(SeShutdownPrivilege) failed: {e}"))?;

        let privileges = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Luid: luid,
                Attributes: SE_PRIVILEGE_ENABLED,
            }],
        };
        // SAFETY: token is a live privileged token; privileges
        // points at the stack TOKEN_PRIVILEGES valid for the call;
        // no previous-state buffer is requested (C# passes len 0,
        // IntPtr.Zero previous/return-length).
        let adjust_result =
            unsafe { AdjustTokenPrivileges(token.0, false, Some(&privileges), 0, None, None) };
        // AdjustTokenPrivileges also returns success when the
        // privilege could not be assigned; only a zero last error
        // means full success (C# parity, ShutDownHelper.cs:69-75).
        // Capture immediately after the call.
        let last_error = unsafe { GetLastError() }.0;
        match adjust_result {
            Err(e) => {
                return Err(format!(
                    "AdjustTokenPrivileges failed: {e} (last error {last_error})"
                ));
            }
            Ok(()) if last_error != 0 => {
                return Err(format!(
                    "AdjustTokenPrivileges did not assign SeShutdownPrivilege (last error {last_error})"
                ));
            }
            Ok(()) => {}
        }

        // EWX_SHUTDOWN (0x1) only — no EWX_FORCE (C# parity);
        // reason MajorOther|MinorOther = 0|0.
        // SAFETY: plain value arguments; the privilege was enabled
        // above or we already returned Err.
        unsafe {
            ExitWindowsEx(
                EWX_SHUTDOWN,
                SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_MINOR_OTHER,
            )
        }
        .map_err(|e| format!("ExitWindowsEx failed: {e}"))?;
        Ok(())
        // `token` closes here via Drop on every path out.
    }

    fn process_exists(&self, process_name: &str) -> bool {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        };

        // SAFETY: flags/process 0 take a snapshot of all processes;
        // the returned handle is closed exactly once below.
        let snapshot = match unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) } {
            Ok(handle) => handle,
            Err(_) => {
                // Design ruling (§4.4): snapshot failure is NOT
                // "process gone" — reading it that way could fire a
                // postponed post-upload action on a transient
                // enumeration failure. Return true (keep waiting):
                // the safe side. The bool signature cannot
                // distinguish failure from found; that ambiguity is
                // accepted by design.
                return true;
            }
        };

        let mut found = false;
        // SAFETY: entry is a valid PROCESSENTRY32W buffer for the
        // snapshot handle; dwSize is set before the first call as
        // ToolHelp requires. The loop ends when Next reports no
        // more entries (Err), which is normal termination, not a
        // failure of the existence check.
        unsafe {
            let mut entry = PROCESSENTRY32W::default();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut result = Process32FirstW(snapshot, &mut entry);
            while result.is_ok() {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let exe_name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                if process_name_matches(&exe_name, process_name) {
                    found = true;
                    break;
                }
                result = Process32NextW(snapshot, &mut entry);
            }
            let _ = CloseHandle(snapshot);
        }
        found
    }
}

#[cfg(not(windows))]
impl PostUploadOsExecutor for OsPostUploadExecutor {
    fn suspend(&self, _hibernate: bool) -> Result<(), String> {
        Err("not supported on this platform".to_string())
    }

    fn shutdown(&self) -> Result<(), String> {
        Err("not supported on this platform".to_string())
    }

    fn process_exists(&self, _process_name: &str) -> bool {
        // Pragmatic stub: there is no ToolHelp snapshot off
        // Windows (the product is Windows-only). Returning false
        // (instead of the Windows failure-side `true`) means a
        // hypothetical non-Windows build never stalls in the
        // postpone wait; the platform is unsupported anyway.
        false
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

    #[test]
    fn strip_process_name_takes_basename_and_strips_one_extension() {
        // Basename over both separators, one extension stripped
        // (.NET GetFileNameWithoutExtension parity).
        assert_eq!(strip_process_name(r"C:\Games\VidUp\ui.exe"), "ui");
        assert_eq!(strip_process_name("C:/Games/VidUp/ui.exe"), "ui");
        assert_eq!(strip_process_name(r"mix/ed\both/name.exe"), "name");
        // No extension: unchanged.
        assert_eq!(strip_process_name("nameonly"), "nameonly");
        // Multiple extensions: only the last one is stripped.
        assert_eq!(strip_process_name("foo.bar.exe"), "foo.bar");
        // Trailing dot: the empty extension is stripped.
        assert_eq!(strip_process_name("foo."), "foo");
        // Leading dot is not an extension separator (dotfile-style
        // name kept intact); a later dot still separates.
        assert_eq!(strip_process_name(".exe"), ".exe");
        assert_eq!(strip_process_name(".gitignore.exe"), ".gitignore");
        // Empty input and trailing-separator path yield empty.
        assert_eq!(strip_process_name(""), "");
        assert_eq!(strip_process_name(r"C:\dir\"), "");
        // No trimming (.NET parity): spaces are part of the name;
        // a trailing space rides along with the stripped extension.
        assert_eq!(strip_process_name("  spaced.exe"), "  spaced");
        assert_eq!(strip_process_name("trailing.exe "), "trailing");
        assert_eq!(strip_process_name("   "), "   ");
    }

    #[test]
    fn process_name_matches_strips_exe_extension_and_ignores_case() {
        // Exact after stripping the exe extension.
        assert!(process_name_matches("foo.exe", "foo"));
        // Case-insensitive on both sides.
        assert!(process_name_matches("FOO.EXE", "foo"));
        assert!(process_name_matches("Foo.Exe", "fOO"));
        // Multi-dot exe name keeps its inner dots; the target is the
        // already-stripped setting name and is NOT stripped again.
        assert!(process_name_matches("foo.bar.exe", "foo.bar"));
        // Extensionless exe name compares as-is.
        assert!(process_name_matches("noext", "noext"));
        // Partial/prefix matches do not count.
        assert!(!process_name_matches("foobar.exe", "foo"));
        assert!(!process_name_matches("foo.exe", "foobar"));
        // The target is assumed pre-stripped by the caller: an
        // extension on the target side is not removed here.
        assert!(!process_name_matches("foo.exe", "foo.exe"));
        // Empty target never matches a real exe name.
        assert!(!process_name_matches("foo.exe", ""));
        assert!(!process_name_matches("foo.exe", "bar"));
    }

    #[test]
    fn executor_trait_is_object_safe_and_methods_exist_without_calling_them() {
        // Compile-time presence only: naming the trait methods and
        // boxing the production executor. suspend()/shutdown() are
        // NEVER invoked from tests (they would sleep/hibernate or
        // shut down the machine).
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<OsPostUploadExecutor>();
        let boxed: Box<dyn PostUploadOsExecutor> = Box::new(OsPostUploadExecutor);
        let _suspend = <OsPostUploadExecutor as PostUploadOsExecutor>::suspend;
        let _shutdown = <OsPostUploadExecutor as PostUploadOsExecutor>::shutdown;
        let _exists = <OsPostUploadExecutor as PostUploadOsExecutor>::process_exists;
        drop(boxed);
    }

    #[cfg(windows)]
    #[test]
    fn process_exists_finds_current_test_exe_and_not_a_nonsense_name() {
        // Read-only live smoke via the ToolHelp snapshot: the
        // current test executable must be found by its file stem; a
        // nonsense name must not be found. No state is changed.
        let executor = OsPostUploadExecutor;
        let stem = std::env::current_exe()
            .expect("current exe path")
            .file_stem()
            .expect("current exe has a file stem")
            .to_string_lossy()
            .into_owned();
        assert!(
            executor.process_exists(&stem),
            "current test exe {stem:?} found in snapshot"
        );
        assert!(!executor.process_exists("vidup_no_such_process_zz9q7"));
    }
}
