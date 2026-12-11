//! Spike-only manual check for `ExecutionStateGuard` (Task 7).
//!
//! Acquires the guard on the main thread, holds it for a bounded time so
//! that `powercfg /requests` (run from another shell) can observe this
//! process, then releases it on drop. Not part of the app bundle.

use std::io::Write;
use std::time::Duration;

use tauri_app_lib::os_windows::ExecutionStateGuard;

fn main() {
    let pid = std::process::id();
    println!("power_check: pid={pid} acquiring ExecutionStateGuard on main thread");
    let mut _guard = ExecutionStateGuard::new();
    let acquired = _guard.acquire();
    println!("power_check: pid={pid} guard acquired={acquired}, holding for 120s");
    let _ = std::io::stdout().flush();

    std::thread::sleep(Duration::from_secs(120));

    println!("power_check: pid={pid} releasing guard (drop)");
    let _ = std::io::stdout().flush();
    drop(_guard);
    println!("power_check: pid={pid} done");
    let _ = std::io::stdout().flush();
}
