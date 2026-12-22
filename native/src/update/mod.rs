//! Updates from the project's releases on GitHub: looked for a few times a
//! day, fetched, and put in place when the user says so. Nothing is run that
//! isn't signed with the project's own key (minisign, as CyexsDock 1.x).

pub mod offer;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, w};

use crate::config::data_dir;
use crate::events::{AppEvent, EventSender};
use crate::i18n::tr;
use crate::log;
use crate::net::{self, Net};
use crate::window::tray::TrayCommand;
pub use offer::Offer;

/// The project most of this code comes from, and its licence (MIT).
pub const LICENCE: &str = "https://github.com/Rover1218/PixelPerch/blob/main/LICENSE";
pub const PAGE: &str = "https://github.com/Cyexs/CyexsDock";
/// Says what the newest release is. Set while building to try updates
/// without GitHub.
const FEED: &str = match option_env!("CYEXS_FEED") {
    Some(f) => f,
    None => "https://github.com/Cyexs/CyexsDock/releases/latest/download/latest.json",
};
const SETUP: &str = "CyexsDock-Setup.exe";
/// Written by the setup beside the program: for whom it was installed.
const SCOPE: &str = ".install-scope";
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// After a failure (no network yet), sooner.
const AGAIN: Duration = Duration::from_secs(20 * 60);
/// After signing in, the network takes a moment.
const FIRST: Duration = Duration::from_secs(20);

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Status {
    #[default]
    Unknown,
    Looking,
    Latest,
    /// Fetched; it can be put in place.
    Ready(Offer),
    Trouble,
}

thread_local! {
    /// The looking thread, and whether it looks by itself.
    static THREAD: RefCell<Option<(bool, Sender<()>)>> = const { RefCell::new(None) };
    static TO_APP: RefCell<Option<EventSender>> = const { RefCell::new(None) };
    static STATUS: RefCell<Status> = const { RefCell::new(Status::Unknown) };
}

fn folder() -> PathBuf {
    data_dir().join("update")
}

/// UI thread: starts looking, or only when asked to (`by_itself` off).
pub fn sync(by_itself: bool, tx: &EventSender) {
    TO_APP.set(Some(tx.clone()));
    THREAD.with_borrow_mut(|t| {
        if t.as_ref().is_some_and(|(b, _)| *b == by_itself) {
            return;
        }
        let (ask, asked) = channel();
        let tx = tx.clone();
        net::spawn("update", move || run(&tx, &asked, by_itself));
        // The one before ends as its sender goes.
        *t = Some((by_itself, ask));
    });
}

/// Where things stand, for the Settings window.
pub fn status() -> Status {
    STATUS.with_borrow(Clone::clone)
}

/// The user wants to know now.
pub fn check_now() {
    let sent = THREAD.with_borrow(|t| t.as_ref().is_some_and(|(_, ask)| ask.send(()).is_ok()));
    if sent && !matches!(status(), Status::Ready(_)) {
        STATUS.set(Status::Looking);
    }
}

/// From the Settings window: the app is to do it.
pub fn ask_install() {
    TO_APP.with_borrow(|t| {
        if let Some(tx) = t {
            tx.send(AppEvent::Run(TrayCommand::Update));
        }
    });
}

/// News from the thread. True: an update has just become ready.
pub fn note(now: Status) -> bool {
    let was = STATUS.replace(now.clone());
    matches!(now, Status::Ready(_)) && was != now
}

/// What to say after looking: a fetched update stays there without a network.
fn after(found: Option<Status>, ready: &Option<Offer>) -> Status {
    match (found, ready) {
        (Some(s @ Status::Ready(_)), _) => s,
        (_, Some(o)) => Status::Ready(o.clone()),
        (Some(s), None) => s,
        (None, None) => Status::Trouble,
    }
}

fn run(tx: &EventSender, asked: &Receiver<()>, by_itself: bool) {
    let mut ready: Option<Offer> = None;
    let mut wait = FIRST;
    loop {
        let next = if by_itself { asked.recv_timeout(wait) } else { asked.recv().map_err(|_| RecvTimeoutError::Disconnected) };
        if next == Err(RecvTimeoutError::Disconnected) {
            return;
        }
        let found = look(&ready).inspect_err(|e| log::debug(&format!("update: {e}"))).ok();
        wait = if found.is_some() { EVERY } else { AGAIN };
        let now = after(found, &ready);
        if let Status::Ready(o) = &now {
            ready = Some(o.clone());
        }
        tx.send(AppEvent::Update(now));
    }
}

/// The setup that lies there, if it is still the one of `offer`.
fn fetched(offer: &Offer) -> Option<Vec<u8>> {
    std::fs::read(folder().join(SETUP)).ok().filter(|f| offer.signed(f))
}

/// Looks at the newest release, and fetches its setup if it is newer.
fn look(ready: &Option<Offer>) -> Result<Status, String> {
    let net = Net::new().map_err(|e| e.to_string())?;
    let json = net.json(FEED).map_err(|e| e.to_string())?.ok_or("no release to be found")?;
    let offer = offer::read(&json).ok_or("the release can't be read")?;
    if !offer.newer_than(env!("CARGO_PKG_VERSION")) {
        return Ok(Status::Latest);
    }
    if ready.as_ref() == Some(&offer) && fetched(&offer).is_some() {
        return Ok(Status::Ready(offer));
    }
    let file = net.bytes(&offer.url).map_err(|e| e.to_string())?.ok_or("the release has no setup")?;
    if !offer.signed(&file) {
        return Err("the setup isn't signed by the project".into());
    }
    std::fs::create_dir_all(folder()).and_then(|_| std::fs::write(folder().join(SETUP), file)).map_err(|e| e.to_string())?;
    Ok(Status::Ready(offer))
}

/// For everybody on this PC (true) or this user; `None`: the setup didn't put
/// it there (the portable copy).
fn scope(dir: &Path) -> Option<bool> {
    let text = std::fs::read_to_string(dir.join(SCOPE)).ok()?;
    Some(text.trim() == "all-users")
}

/// Starts the fetched setup; it has this program end, takes its place and
/// starts it again.
pub fn install() -> Result<(), String> {
    let Status::Ready(offer) = status() else { return Err(tr("There is no update").into()) };
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let Some(everybody) = exe.parent().and_then(scope) else {
        // A copy that was only unpacked: the user puts the new one in place.
        crate::controls::system::open(&format!("{PAGE}/releases/latest"));
        return Err(tr("Download the new version from the page that opened").into());
    };
    // Once more: it has been lying there.
    let Some(file) = fetched(&offer) else {
        check_now();
        return Err(tr("The update is being fetched again").into());
    };
    let setup = folder().join(SETUP);
    let from = folder().join("from.txt");
    let _ = std::fs::write(&from, env!("CARGO_PKG_VERSION"));
    // Held open for reading, nobody can put another file there meanwhile.
    let held = std::fs::OpenOptions::new().read(true).open(&setup).ok();
    if std::fs::read(&setup).ok().as_ref() != Some(&file) {
        return Err(tr("The update is being fetched again").into());
    }
    let (verb, args) = if everybody { (w!("runas"), w!("/S /R /ALLUSERS")) } else { (w!("open"), w!("/S /R /CURRENTUSER")) };
    let started = unsafe { ShellExecuteW(None, verb, &HSTRING::from(setup.as_path()), args, PCWSTR::null(), SW_SHOWNORMAL) };
    drop(held);
    if started.0 as usize > 32 {
        return Ok(());
    }
    // Nothing was tried, so the next start has nothing to report.
    let _ = std::fs::remove_file(&from);
    Err(tr("The update wasn't started").into())
}

#[derive(Debug, PartialEq)]
pub enum Finished {
    /// This is the new version.
    New,
    /// The old one had to be started again.
    Not,
}

fn how_it_went(from: &str) -> Finished {
    if from.trim() == env!("CARGO_PKG_VERSION") { Finished::Not } else { Finished::New }
}

/// At the start: tidies up after an update; None: there was none.
pub fn finish() -> Option<Finished> {
    let dir = folder();
    let from = std::fs::read_to_string(dir.join("from.txt")).ok()?;
    let _ = std::fs::remove_file(dir.join("from.txt"));
    net::spawn("update-tidy", move || {
        // The setup that started us is about to end.
        for _ in 0..20 {
            if std::fs::remove_dir_all(&dir).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        log::debug("update: its folder is still in use");
    });
    Some(how_it_went(&from))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer() -> Offer {
        Offer { version: "9.0.0".into(), url: "https://example.com/s.exe".into(), signature: String::new() }
    }

    #[test]
    fn a_fetched_update_stays_without_a_network() {
        let o = offer();
        assert_eq!(after(None, &None), Status::Trouble);
        assert_eq!(after(None, &Some(o.clone())), Status::Ready(o.clone()));
        assert_eq!(after(Some(Status::Latest), &None), Status::Latest);
        assert_eq!(after(Some(Status::Ready(o.clone())), &None), Status::Ready(o));
    }

    #[test]
    fn the_same_version_again_means_it_didnt_work() {
        assert_eq!(how_it_went(concat!(env!("CARGO_PKG_VERSION"), "\r\n")), Finished::Not);
        assert_eq!(how_it_went("0.0.1"), Finished::New);
    }

    #[test]
    fn an_update_is_news_once() {
        assert!(!note(Status::Latest));
        assert!(note(Status::Ready(offer())));
        assert!(!note(Status::Ready(offer())));
    }

    #[test]
    #[ignore = "asks GitHub for the newest release and fetches its setup"]
    fn live_the_newest_release_is_signed_by_us() {
        let net = Net::new().unwrap();
        let o = offer::read(&net.json(FEED).unwrap().unwrap()).unwrap();
        let mut file = net.bytes(&o.url).unwrap().unwrap();
        assert!(o.signed(&file));
        file[1000] ^= 1;
        assert!(!o.signed(&file), "one bit is enough");
    }
}
