#![windows_subsystem = "windows"]
// Modules are wired up task by task; remove this allow in Task 17.
#![allow(dead_code)]

#[macro_use]
mod i18n;
mod ai;
mod app;
mod autostart;
mod calendar;
mod cat;
mod clipboard;
mod controls;
mod notes;
mod notifications;
mod config;
mod daylight;
mod events;
mod kept;
mod launch;
mod layout;
mod log;
mod markets;
mod monitors;
mod moving;
mod music;
mod net;
mod panels;
mod settings;
mod shelf;
mod setup;
mod store;
mod support;
mod taskbar;
mod popups;
mod prayer;
mod presence;
mod preview;
mod render;
mod screentime;
mod search;
mod taskmgr;
mod todo;
mod tools;
mod ui;
mod update;
mod wallpaper;
mod widgets;
mod window;

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::System::WinRT::{CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions};
use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, FindWindowW, GetMessageW, MSG, PostMessageW, TranslateMessage};
use windows::System::DispatcherQueueController;
use windows::core::{Result, w};

fn main() {
    let res = run();
    if let Err(e) = &res {
        log::debug(&format!("fatal: {e}"));
    }
    // Everything has been put away. An ordinary exit ends all other threads
    // first and then lets go of what this one still holds, such as icons on the
    // graphics card: Intel's driver then waits for its own ended thread for
    // ever, and an update can't replace the program.
    unsafe {
        use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
        let _ = TerminateProcess(GetCurrentProcess(), res.is_err().into());
    }
}

/// What windows with glass need on their thread. Keep it while they are there.
pub fn ui_thread() -> Result<DispatcherQueueController> {
    unsafe {
        // The `windows` crate keeps class factories for good, but COM unloads them
        // with its last thread: a test after another one would call into nothing.
        #[cfg(test)]
        windows::Win32::System::Com::CoIncrementMTAUsage()?;
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        // Drag-out of clipboard items needs OLE on the UI thread.
        windows::Win32::System::Ole::OleInitialize(None)?;
        // The compositor needs a DispatcherQueue on this (UI) thread.
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })
    }
}

/// Asks the running copy to quit, as its menu does, and waits for that.
fn end_running() {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    unsafe {
        let Ok(there) = FindWindowW(window::overlay::CLASS_NAME, None) else { return };
        let mut pid = 0;
        GetWindowThreadProcessId(there, Some(&mut pid));
        let process = OpenProcess(PROCESS_SYNCHRONIZE, false, pid);
        let _ = PostMessageW(Some(there), events::WM_APP_QUIT, WPARAM(0), LPARAM(0));
        if let Ok(p) = process {
            WaitForSingleObject(p, 10_000);
            let _ = CloseHandle(p);
        }
    }
}

fn run() -> Result<()> {
    // `cyexs.exe --settings` opens the Settings window.
    let args: Vec<String> = std::env::args().collect();
    // `cyexs.exe --watchdog <pid>` restores Windows' taskbar if that
    // process dies while it is hidden. Not a second instance of the app.
    if let Some(pid) = taskbar::watchdog::watchdog_pid(&args) {
        taskbar::watchdog::run(pid);
        return Ok(());
    }
    // The setup needs the running copy out of the way.
    if args.iter().any(|a| a == "--quit") {
        end_running();
        return Ok(());
    }
    // The words' language.
    i18n::apply(&app::load_startup_config().0.general.language);
    let args = &args[1.min(args.len())..];
    unsafe {
        let mutex = CreateMutexW(None, true, w!("Local\\CyexsDock.Native.SingleInstance"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // Sign-in should not disturb the already-running copy, even if it is paused.
            if launch::opens_settings(args, true)
                && let Ok(existing) = FindWindowW(window::overlay::CLASS_NAME, None)
            {
                let _ = PostMessageW(Some(existing), events::WM_APP_SHOW, WPARAM(1), LPARAM(0));
            }
            return Ok(());
        }

        if args.iter().any(|a| a == launch::SIGN_IN) {
            taskbar::explorer::wait_for_it();
        }
        moving::from_1x();

        // A run that ended without restoring Windows' taskbar left a marker.
        // With the dock on, it takes over the taskbar as it is, still hidden.
        let (cfg, cfg_err) = app::load_startup_config();
        if !taskbar::takes_over(&cfg.taskbar) {
            taskbar::explorer::recover_at_startup();
        }
        store::come_back_after_updates();
        let _queue = ui_thread()?;

        let hwnd = window::overlay::create()?;
        let (tx, rx) = events::EventSender::new(hwnd);
        if let Some(e) = cfg_err {
            log::debug(&e.to_string());
        }
        let app = app::App::new(cfg, tx, rx, mutex)?;
        window::overlay::attach(hwnd, Box::new(app));
        if launch::opens_settings(args, false) {
            let _ = PostMessageW(Some(hwnd), events::WM_APP_SHOW, WPARAM(1), LPARAM(0));
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Ok(())
    }
}
