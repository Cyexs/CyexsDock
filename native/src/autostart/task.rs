//! A task at sign-in. Windows starts the "Run" entries late and one after the
//! other, each waiting for the one before; a task starts at once.

use std::path::Path;

use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::TaskScheduler::{ITaskFolder, ITaskService, TASK_CREATE_OR_UPDATE, TASK_LOGON_INTERACTIVE_TOKEN, TaskScheduler};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{BSTR, Result};

/// Also in installer/setup.nsi, which takes it away. Not 1.x's "Cyexs".
const NAME: &str = "CyexsDock";

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn command(exe: &Path) -> String {
    format!("<Command>{}</Command>", escape(&exe.to_string_lossy()))
}

fn arguments() -> String {
    format!("<Arguments>{}</Arguments>", crate::launch::SIGN_IN)
}

fn user_id(user: &str) -> String {
    format!("<UserId>{}</UserId>", escape(user))
}

/// Priority 4 is that of an ordinary program; tasks get a lower one.
fn definition(exe: &Path, user: &str) -> String {
    let (user, command, arguments) = (user_id(user), command(exe), arguments());
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers><LogonTrigger><Enabled>true</Enabled>{user}</LogonTrigger></Triggers>
  <Principals><Principal id="A">{user}<LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="A"><Exec>{command}{arguments}</Exec></Actions>
</Task>"#
    )
}

/// Whether the task `there` starts `exe` for `user`.
fn fits(there: &str, exe: &Path, user: &str) -> bool {
    [command(exe), arguments(), user_id(user)].iter().all(|part| there.contains(part.as_str()))
}

fn folder() -> Result<ITaskFolder> {
    unsafe {
        let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let none = VARIANT::default();
        service.Connect(&none, &none, &none, &none)?;
        service.GetFolder(&BSTR::from("\\"))
    }
}

/// Makes the task, unless it is there and right.
pub fn put(exe: &Path) -> Result<()> {
    put_as(NAME, exe)
}

fn put_as(name: &str, exe: &Path) -> Result<()> {
    let var = |n: &str| std::env::var(n).unwrap_or_default();
    let user = format!("{}\\{}", var("USERDOMAIN"), var("USERNAME"));
    let folder = folder()?;
    unsafe {
        if folder.GetTask(&BSTR::from(name)).and_then(|t| t.Xml()).is_ok_and(|x| fits(&String::from_utf16_lossy(&x), exe, &user)) {
            return Ok(());
        }
        let none = VARIANT::default();
        folder.RegisterTask(&BSTR::from(name), &BSTR::from(definition(exe, &user)), TASK_CREATE_OR_UPDATE.0, &none, &none, TASK_LOGON_INTERACTIVE_TOKEN, &none)?;
    }
    Ok(())
}

/// Takes the task away, if it is there.
pub fn remove() -> Result<()> {
    remove_as(NAME)
}

fn remove_as(name: &str) -> Result<()> {
    let folder = folder()?;
    unsafe {
        if folder.GetTask(&BSTR::from(name)).is_err() {
            return Ok(());
        }
        folder.DeleteTask(&BSTR::from(name), 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_task_for_another_program_or_user_is_made_again() {
        let exe = Path::new(r"C:\Users\Ş & Co\cyexs.exe");
        let xml = definition(exe, r"PC\Ş");
        assert!(xml.contains(r"<Command>C:\Users\Ş &amp; Co\cyexs.exe</Command><Arguments>--startup</Arguments>"));
        assert!(fits(&xml, exe, r"PC\Ş"));
        assert!(!fits(&xml, Path::new(r"D:\cyexs.exe"), r"PC\Ş"));
        assert!(!fits(&xml, exe, r"PC\Other"));
    }

    /// Asks the real Task Scheduler, under a name of its own.
    #[test]
    #[ignore]
    fn live_windows_takes_the_task_and_gives_it_back() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let name = "CyexsDock test";
        let exe = Path::new(r"C:\Ş & Co\none.exe");
        put_as(name, exe).unwrap();
        let there = || unsafe { folder().unwrap().GetTask(&BSTR::from(name)).and_then(|t| t.Xml()).map(|x| String::from_utf16_lossy(&x)) };
        let xml = there();
        // The same one again changes nothing.
        put_as(name, exe).unwrap();
        let again = there();
        remove_as(name).unwrap();
        let xml = xml.unwrap();
        let user = format!("{}\\{}", std::env::var("USERDOMAIN").unwrap(), std::env::var("USERNAME").unwrap());
        assert!(fits(&xml, exe, &user), "{xml}");
        assert_eq!(xml, again.unwrap());
        assert!(there().is_err());
        remove_as(name).unwrap();
    }
}
