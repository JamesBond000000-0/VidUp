use std::marker::PhantomData;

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
    _not_send: PhantomData<*mut ()>,
}

#[cfg(windows)]
impl ExecutionStateGuard {
    pub fn acquire() -> Self {
        use windows::Win32::System::Power::{
            ES_AWAYMODE_REQUIRED, ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
        };

        // Same flags as PowerSavingHelper.DisablePowerSaving:
        // ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_AWAYMODE_REQUIRED.
        let _ = unsafe {
            SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_AWAYMODE_REQUIRED)
        };
        Self {
            held: true,
            _not_send: PhantomData,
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
    pub fn acquire() -> Self {
        Self {
            held: true,
            _not_send: PhantomData,
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acquire_and_drop_do_not_panic_and_release_is_idempotent() {
        let mut guard = ExecutionStateGuard::acquire();
        guard.release();
        guard.release();
        drop(guard);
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
        let mut guard = ExecutionStateGuard::acquire();
        assert!(guard.held);
        guard.release();
        assert!(!guard.held);
        guard.release();
        assert!(!guard.held);
    }
}
