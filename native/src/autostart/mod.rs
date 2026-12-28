//! Start with Windows: a task at sign-in, or a per-user "Run" entry pointing
//! at this exe where Windows doesn't take the task.

mod task;

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegCloseKey, RegDeleteValueW,
    RegGetValueW, RegOpenKeyExW, RegSetValueExW,
};
use windows::core::{PCWSTR, w};

const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// What the user switched off in Task Manager's list of startup apps.
const APPROVED_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const VALUE: PCWSTR = w!("CyexsDock");

/// The Run value for `exe`: the quoted path and a flag to distinguish sign-in from a click.
pub fn run_command(exe: &Path) -> String {
    format!("\"{}\" {}", exe.display(), crate::launch::SIGN_IN)
}

/// Whether the Run entry must change to match `want` (None = no entry).
pub fn needs_update(current: &Option<String>, want: &Option<String>) -> bool {
    current != want
}

/// Makes Windows start this exe at sign-in, or no longer. On a thread of its
/// own, as Task Scheduler may take its time.
pub fn apply(enabled: bool) {
    static WANTED: AtomicBool = AtomicBool::new(false);
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    if crate::store::STORE {
        crate::store::start_with_windows(enabled);
        return;
    }
    WANTED.store(enabled, Ordering::SeqCst);
    crate::net::spawn("startup", || {
        let _one = ONE_AT_A_TIME.lock();
        // The last wish counts, whichever thread comes last.
        if let Err(e) = set(WANTED.load(Ordering::SeqCst)) {
            crate::log::debug(&format!("start with windows failed: {e}"));
        }
    });
}

/// Writes only what differs, so moving the exe re-points it.
fn set(enabled: bool) -> windows::core::Result<()> {
    let exe = std::env::current_exe().map_err(|e| windows::core::Error::new(windows::core::HRESULT(-1), e.to_string()))?;
    // A copy just built starts only by hand.
    if exe.components().any(|c| c.as_os_str() == "target") {
        return Ok(());
    }
    let by_task = if enabled && !switched_off() {
        task::put(&exe).inspect_err(|e| crate::log::debug(&format!("no task at sign-in: {e}"))).is_ok()
    } else {
        if let Err(e) = task::remove() {
            crate::log::debug(&format!("the task at sign-in stays: {e}"));
        }
        false
    };
    let want = (enabled && !by_task).then(|| run_command(&exe));
    let current = read();
    if !needs_update(&current, &want) {
        return Ok(());
    }
    unsafe {
        let mut key = HKEY::default();
        RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, None, KEY_SET_VALUE | KEY_QUERY_VALUE, &mut key).ok()?;
        let res = match &want {
            Some(cmd) => {
                let wide: Vec<u8> = cmd.encode_utf16().chain([0]).flat_map(|u| u.to_le_bytes()).collect();
                RegSetValueExW(key, VALUE, None, REG_SZ, Some(&wide)).ok()
            }
            None => RegDeleteValueW(key, VALUE).ok(),
        };
        let _ = RegCloseKey(key);
        res
    }
}

/// Whether the user switched the "Run" entry off in Task Manager, which knows
/// nothing of the task.
fn switched_off() -> bool {
    let mut buf = [0u8; 12];
    let mut len = buf.len() as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, APPROVED_KEY, VALUE, RRF_RT_REG_BINARY, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) };
    r.is_ok() && is_off(&buf[..len as usize])
}

/// Windows marks an entry that is off with an odd first byte.
fn is_off(approved: &[u8]) -> bool {
    approved.first().is_some_and(|b| b & 1 == 1)
}

fn read() -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, VALUE, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len))
    };
    if r.is_err() {
        return None;
    }
    let n = (len as usize / 2).saturating_sub(1);
    Some(String::from_utf16_lossy(&buf[..n]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_command_quotes_the_path_and_marks_the_launch_as_sign_in() {
        assert_eq!(run_command(Path::new(r"E:\My Apps\cyexsdock.exe")), r#""E:\My Apps\cyexsdock.exe" --startup"#);
    }

    #[test]
    fn an_enabled_entry_written_by_the_older_version_is_updated() {
        let path = Path::new(r"E:\My Apps\cyexsdock.exe");
        let old = Some(format!("\"{}\"", path.display()));
        let new = Some(run_command(path));
        assert!(needs_update(&old, &new));
        assert!(!needs_update(&new, &new));
    }

    #[test]
    fn what_task_manager_switched_off_is_seen() {
        assert!(is_off(&[3, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]));
        assert!(!is_off(&[2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(!is_off(&[]));
    }

    #[test]
    fn needs_update_only_when_entry_differs() {
        let want = Some("\"a\"".to_string());
        assert!(!needs_update(&want, &want));
        assert!(needs_update(&None, &want));
        assert!(needs_update(&Some("\"old\"".into()), &want));
        assert!(needs_update(&want, &None));
        assert!(!needs_update(&None, &None));
    }
}
