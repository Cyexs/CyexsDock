//! Two guards that keep a broken session from leaving the PC unusable.
//!
//! - Taskbar watchdog: a second copy of the exe (`--watchdog <pid>`) waits for the app to end and,
//!   if it died with Windows' taskbar hidden, gives the taskbar back at once instead of at the next start.
//! - Hang watch: a thread inside the app notices when the UI thread or the hit-test worker stops
//!   answering (the dock stays visible but ignores clicks), logs it and restarts the app.

use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, Instant};

use tauri::AppHandle;

const MUTEX_NAME: &str = "CyexsSingleInstance";
/// A restart starts the next copy right after this one ends; give it time to take the mutex.
const TAKEOVER_GRACE: Duration = Duration::from_secs(4);

/// The pid after `--watchdog`, when this run is a watchdog.
pub fn watchdog_pid(args: &[String]) -> Option<u32> {
    let i = args.iter().position(|a| a == "--watchdog")?;
    args.get(i + 1)?.parse().ok()
}

/// Whether to give Windows' taskbar back after the app ended. Not while Windows shuts down
/// (the next start takes over), and not when a new copy already runs (a restart).
pub fn should_restore(marker_exists: bool, shutting_down: bool, new_copy_running: bool) -> bool {
    marker_exists && !shutting_down && !new_copy_running
}

/// Starts the watchdog for this process; it ends by itself when the app ends.
pub fn spawn() {
    let Ok(exe) = std::env::current_exe() else { return };
    use std::os::windows::process::CommandExt;
    let started = std::process::Command::new(exe)
        .arg("--watchdog")
        .arg(std::process::id().to_string())
        .env_remove("NECTAR_RESTARTING")
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .spawn();
    if let Err(e) = started {
        crate::diagnostics::log(&format!("watchdog: could not start: {e}"));
    }
}

fn app_running() -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
    let name: Vec<u16> = MUTEX_NAME.encode_utf16().chain(std::iter::once(0)).collect();
    match unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, windows::core::PCWSTR(name.as_ptr())) } {
        Ok(h) => {
            unsafe { let _ = CloseHandle(h); }
            true
        }
        Err(_) => false,
    }
}

/// Watchdog mode: wait for `pid` to end, then restore Windows' taskbar if it was left hidden.
pub fn run(pid: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE};
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN};
    unsafe {
        match OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            Ok(h) => {
                WaitForSingleObject(h, INFINITE);
                let _ = CloseHandle(h);
            }
            Err(_) => return, // nothing to watch
        }
    }
    crate::utils::init_taskbar_marker_from_env();
    if !crate::utils::taskbar_marker_exists() {
        return; // clean exit, or the taskbar was never hidden
    }
    std::thread::sleep(TAKEOVER_GRACE);
    let shutting_down = unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) } != 0;
    if should_restore(crate::utils::taskbar_marker_exists(), shutting_down, app_running()) {
        crate::diagnostics::log(&format!("watchdog: CyexsDock (pid {pid}) ended with the taskbar hidden; restoring it"));
        crate::utils::restore_taskbar_after_crash();
    }
}

// ---- hang watch ----

const CHECK_EVERY: Duration = Duration::from_secs(2);
/// How long the UI thread or the hit-test worker may stay busy before it counts as stuck.
const STUCK_AFTER: Duration = Duration::from_secs(20);

static UI_PONG_MS: AtomicI64 = AtomicI64::new(0);

fn now_ms() -> i64 {
    crate::services::now_ms()
}

/// What is stuck, if anything. `slept` is true when the watch itself was paused (sleep, hibernate).
pub fn stuck_part(now: i64, ping_sent: i64, pong: i64, mouse_started: i64, ours_in_front: bool, slept: bool) -> Option<&'static str> {
    let limit = STUCK_AFTER.as_millis() as i64;
    // A dialog or menu of ours in front (file picker, tray menu) keeps the UI thread in a modal
    // loop on purpose, and the hit-test worker waits on it.
    if slept || ours_in_front {
        return None;
    }
    if ping_sent > 0 && pong < ping_sent && now - ping_sent >= limit {
        return Some("ui thread");
    }
    if mouse_started > 0 && now - mouse_started >= limit {
        return Some("hit-test worker");
    }
    None
}

fn ours_in_front() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
    pid == std::process::id()
}

/// Starts the in-app hang watch.
pub fn start_hang_watch(app: AppHandle) {
    let _ = std::thread::Builder::new().name("hang-watch".into()).spawn(move || {
        let mut ping_sent = 0i64;
        let mut last_tick = Instant::now();
        loop {
            std::thread::sleep(CHECK_EVERY);
            let slept = last_tick.elapsed() > CHECK_EVERY * 5;
            last_tick = Instant::now();
            if crate::state::SHUTTING_DOWN.load(Ordering::Relaxed) {
                continue;
            }
            let now = now_ms();
            if slept {
                ping_sent = 0; // the PC was asleep: start over
                crate::services::MOUSE_WORK_STARTED_MS.store(0, Ordering::Relaxed);
            }
            let pong = UI_PONG_MS.load(Ordering::Relaxed);
            let mouse = crate::services::MOUSE_WORK_STARTED_MS.load(Ordering::Relaxed);
            if let Some(part) = stuck_part(now, ping_sent, pong, mouse, ours_in_front(), slept) {
                crate::diagnostics::log(&format!("hang watch: {part} has not answered for {}s; restarting", STUCK_AFTER.as_secs()));
                restart_hard();
                return;
            }
            // A new ping only once the last one was answered, so its age keeps growing while stuck.
            if ping_sent == 0 || pong >= ping_sent {
                ping_sent = now;
                let _ = app.run_on_main_thread(|| UI_PONG_MS.store(now_ms(), Ordering::Relaxed));
            }
        }
    });
}

/// Restarts without the UI thread, which may be the stuck part: start a new copy, then end this one.
/// The new copy hides the taskbar again itself; Windows drops our appbars with our windows.
fn restart_hard() {
    crate::state::SHUTTING_DOWN.store(true, Ordering::Relaxed);
    crate::state::close_single_instance_handles();
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).env("NECTAR_RESTARTING", "1").spawn();
    }
    std::process::exit(3);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn watchdog_flag_needs_a_pid() {
        assert_eq!(watchdog_pid(&args(&["cyexs.exe", "--watchdog", "42"])), Some(42));
        assert_eq!(watchdog_pid(&args(&["cyexs.exe", "--watchdog"])), None);
        assert_eq!(watchdog_pid(&args(&["cyexs.exe"])), None);
    }

    #[test]
    fn taskbar_comes_back_only_after_a_dirty_exit_with_no_successor() {
        assert!(should_restore(true, false, false));
        assert!(!should_restore(false, false, false)); // clean quit removed the marker
        assert!(!should_restore(true, true, false)); // Windows is shutting down
        assert!(!should_restore(true, false, true)); // a restart: the new copy owns the taskbar
    }

    #[test]
    fn a_silent_ui_thread_counts_as_stuck_after_the_limit() {
        let l = STUCK_AFTER.as_millis() as i64;
        assert_eq!(stuck_part(1000 + l, 1000, 0, 0, false, false), Some("ui thread"));
        assert_eq!(stuck_part(1000 + l - 1, 1000, 0, 0, false, false), None);
        assert_eq!(stuck_part(1000 + l, 1000, 1500, 0, false, false), None); // answered
    }

    #[test]
    fn our_own_dialog_or_a_sleep_is_not_a_hang() {
        let l = STUCK_AFTER.as_millis() as i64;
        assert_eq!(stuck_part(1000 + l, 1000, 0, 0, true, false), None);
        assert_eq!(stuck_part(1000 + l, 1000, 0, 1000, false, true), None);
        assert_eq!(stuck_part(1000 + l, 0, 0, 1000, true, false), None); // worker waits on our dialog
    }

    #[test]
    fn a_hit_test_pass_that_never_ends_counts_as_stuck() {
        let l = STUCK_AFTER.as_millis() as i64;
        assert_eq!(stuck_part(5000 + l, 0, 0, 5000, false, false), Some("hit-test worker"));
        assert_eq!(stuck_part(5000 + l, 0, 0, 0, false, false), None); // idle
    }
}
