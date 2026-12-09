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
