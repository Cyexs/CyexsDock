//! Brings over what CyexsDock 1.x kept: notes, tasks, coming calendar entries,
//! the weather's town, the CalDAV account, the dock's pins and folders,
//! starting with Windows and the settings that mean the same here. Once, at
//! the first start. The old file is only read, and nothing that is already here is written over.

use std::path::Path;

use chrono::{Local, NaiveDate, NaiveTime, TimeZone};
use serde::Serialize;
use serde_json::Value;

use crate::calendar::remind::Reminder;
use crate::notes::Note;
use crate::todo::Todo;
use crate::{kept, log};

/// Its presence says that it is done.
const DONE: &str = "from-1x.txt";
/// For what only has a day: a time to be told at.
const MORNING_H: u32 = 9;

#[derive(Debug, Default, PartialEq)]
struct Old {
    notes: Vec<Note>,
    todos: Vec<Todo>,
    reminders: Vec<Reminder>,
    place: Option<String>,
}

/// 1.x keeps some lists as JSON inside a string.
fn list(settings: &Value, key: &str) -> Vec<Value> {
    let v = settings.get(key).cloned().unwrap_or_default();
    let v = match v.as_str() {
        Some(s) => serde_json::from_str(s).unwrap_or_default(),
        None => v,
    };
    v.as_array().cloned().unwrap_or_default()
}

fn words(v: &Value, key: &str) -> Option<String> {
    v.get(key)?.as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from)
}

/// Local minutes since 1970, as reminders and tasks count.
fn minutes(d: NaiveDate, t: NaiveTime) -> i64 {
    d.and_time(t).and_utc().timestamp().div_euclid(60)
}

fn due(v: &Value) -> Option<i64> {
    let day = NaiveDate::parse_from_str(v.get("day")?.as_str()?, "%Y-%m-%d").ok()?;
    let time = v.get("time").and_then(Value::as_str).and_then(|t| NaiveTime::parse_from_str(t, "%H:%M").ok());
    Some(minutes(day, time.or(NaiveTime::from_hms_opt(MORNING_H, 0, 0))?))
}

/// A calendar entry as a reminder, when it still comes. Repeating ones have
/// nothing to become here.
fn reminder(e: &Value, now: i64) -> Option<Reminder> {
    if e.get("repeat").and_then(Value::as_str).is_some_and(|r| r != "none") {
        return None;
    }
    let start = Local.timestamp_millis_opt(e.get("start")?.as_f64()? as i64).single()?.naive_local();
    let time = if e.get("allDay").and_then(Value::as_bool) == Some(true) { NaiveTime::from_hms_opt(MORNING_H, 0, 0)? } else { start.time() };
    let at = minutes(start.date(), time);
    (at > now).then_some(Reminder { what: words(e, "title")?, at, said: false, seen: false })
}

fn read(settings: &Value, now: i64) -> Old {
    let notes = list(settings, "cyexs-notes");
    let notes = notes.iter().filter_map(|n| Some(Note { text: n.get("text")?.as_str().filter(|t| !t.trim().is_empty())?.into(), at_ms: n.get("updatedAt")?.as_f64()? as i64 }));
    let todos = list(settings, "cyexs-todos");
    let todos = todos.iter().filter_map(|t| {
        Some(Todo {
            text: words(t, "text")?,
            due: t.get("due").and_then(due),
            done: t.get("done").and_then(Value::as_bool).unwrap_or(false),
            added_ms: t.get("addedAt").and_then(Value::as_f64).unwrap_or(0.0) as u64,
        })
    });
    let mut reminders: Vec<Reminder> = list(settings, "cyexs-local-events").iter().filter_map(|e| reminder(e, now)).collect();
    reminders.sort_by_key(|r| r.at);
    Old {
        notes: notes.take(crate::notes::MOST).collect(),
        todos: todos.take(crate::todo::MOST).collect(),
        reminders: reminders.into_iter().take(crate::calendar::remind::MOST).collect(),
        place: words(settings, "nectar-weather-city"),
    }
}

/// False: it couldn't be written, so it is tried again at the next start.
fn put<T: Serialize>(dir: &Path, name: &str, items: &[T]) -> bool {
    let file = dir.join(name);
    if items.is_empty() || file.exists() {
        return true;
    }
    kept::save(&file, &items).inspect_err(|e| log::debug(&format!("bringing over {name} failed: {e}"))).is_ok()
}

/// Copies into `dir` what `old` holds. The town, if there is one, is
/// returned: it belongs in the config.
fn bring(old: &Path, dir: &Path, now: i64) -> Option<String> {
    let done = dir.join(DONE);
    if done.exists() {
        return None;
    }
    let settings: Value = std::fs::read(old).ok().and_then(|b| serde_json::from_slice(&b).ok())?;
    let o = read(&settings, now);
    let all = [put(dir, "notes.json", &o.notes), put(dir, "todos.json", &o.todos), put(dir, "reminders.json", &o.reminders)];
    if all.iter().all(|ok| *ok) {
        let _ = std::fs::write(done, "What CyexsDock 1.x kept has been copied here.\n");
    }
    o.place
}

/// What a 1.x file holds; nothing when it can't be read.
fn json(file: &Path) -> Value {
    std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// The dock's pins, as this version writes them: programs that are still
/// there, and apps by their id while they `open`. A web app is its browser started with
/// arguments, which only Windows' own pin (`windows`) of that name still holds.
fn pins(old: &Value, windows: &[String], opens: impl Fn(&str) -> bool) -> Vec<String> {
    let entry = |a: &Value| {
        let path = words(a, "path")?;
        let id = path.trim_start_matches("shell:AppsFolder\\");
        if id.contains('!') && !id.contains('\\') {
            return Some(format!("shell:AppsFolder\\{id}")).filter(|e| opens(e));
        }
        if let Some(name) = words(a, "args").filter(|args| args.contains("--app-id=")).and_then(|_| words(a, "name")) {
            let shortcut = windows.iter().find(|w| Path::new(w).file_stem().is_some_and(|s| s.eq_ignore_ascii_case(&name)));
            if let Some(w) = shortcut {
                return Some(w.clone());
            }
        }
        let p = Path::new(&path);
        (p.is_absolute() && p.exists()).then_some(path)
    };
    old.as_array().into_iter().flatten().filter_map(entry).collect()
}

/// The folders 1.x kept as stacks; here they are pins.
fn stacks(settings: &Value) -> Vec<String> {
    list(settings, "nectar-dock-stacks").iter().filter_map(|s| words(s, "path")).filter(|p| Path::new(p).is_dir()).collect()
}

/// The CalDAV account 1.x followed; its password is in Windows' Credential
/// Manager.
fn bring_account(settings: &Value) {
    if words(settings, "nectar-caldav-enabled").as_deref() != Some("true") {
        return;
    }
    let (Some(server), Some(user)) = (words(settings, "nectar-caldav-url"), words(settings, "nectar-caldav-username")) else { return };
    if let Some(password) = crate::ai::chat::keys::read_at(&format!("{user}.Cyexs CalDAV")) {
        crate::calendar::feeds::bring_account(&server, &user, &password);
    }
}

/// The settings with the same meaning here: table, key and TOML value. What
/// 1.x never wrote, or this version doesn't know, stays as it is here.
fn same_settings(old: &Value) -> Vec<(&'static str, &'static str, &'static str)> {
    let on = |v: &str| match v {
        "true" => Some("true"),
        "false" => Some("false"),
        _ => None,
    };
    let screens = |v: &str| match v {
        "all" => Some("\"all\""),
        "primary" => Some("\"primary\""),
        _ => None,
    };
    let get = |key: &str| words(old, key);
    let mut out = Vec::new();
    let mut put = |table, key, value: Option<&'static str>| out.extend(value.map(|v| (table, key, v)));
    put("general", "language", get("nectar-language").and_then(|l| ["en", "tr", "de", "es", "fr"].iter().position(|k| *k == l)).map(|i| ["\"en\"", "\"tr\"", "\"de\"", "\"es\"", "\"fr\""][i]));
    put("general", "follow", get("nectar-notch-monitor-mode").filter(|v| v == "primary").and_then(|v| screens(&v)));
    put("island", "cat", get("nectar-cat-visible").and_then(|v| on(&v)));
    put("island", "cat_colour", get("nectar-cat-color").and_then(|v| ["white", "black", "ginger", "tabby", "grey"].iter().position(|k| *k == v)).map(|i| ["\"white\"", "\"black\"", "\"ginger\"", "\"tabby\"", "\"grey\""][i]));
    put("island", "cat_hat", get("nectar-cat-outfit").and_then(|v| ["none", "witch", "santa", "bayram"].iter().position(|k| *k == v)).map(|i| ["\"none\"", "\"witch\"", "\"santa\"", "\"bayram\""][i]));
    put("widgets", "units", match get("nectar-temp-unit").as_deref() {
        Some("celsius") => Some("\"celsius\""),
        Some("fahrenheit") => Some("\"fahrenheit\""),
        _ => None,
    });
    let mode = get("nectar-dock-mode");
    put("taskbar", "autohide", mode.as_deref().and_then(|v| match v {
        "fixed" => Some("false"),
        "smart" | "peek" | "auto-hide" => Some("true"),
        _ => None,
    }));
    put("taskbar", "hide", mode.filter(|v| v == "peek").map(|_| "\"always\""));
    put("taskbar", "monitors", get("nectar-dock-monitor-mode").and_then(|v| screens(&v)));
    put("taskbar", "enabled", get("nectar-dock-enabled").and_then(|v| on(&v)));
    put("taskbar", "search", get("nectar-dock-search-enabled").and_then(|v| on(&v)));
    put("taskbar", "desktop", get("nectar-dock-show-desktop-corner").and_then(|v| on(&v)));
    out
}

fn bring_settings(old: &Value) {
    let all = same_settings(old);
    for table in ["general", "island", "widgets", "taskbar"] {
        let keys: Vec<(&str, &str)> = all.iter().filter(|(t, _, _)| *t == table).map(|(_, k, v)| (*k, *v)).collect();
        if !keys.is_empty() && let Err(e) = crate::settings::edit::save_keys(table, &keys) {
            log::debug(&e);
        }
    }
}

fn bring_pins(old: &Path, settings: &Value) {
    use crate::settings::edit::{save_keys, toml_array};
    // Windows' own pins count as seen: only new ones are added to these.
    let seen = crate::taskbar::pins::import_windows_pins();
    let mut list = pins(&json(old), &seen, crate::taskbar::icons::opens);
    let folders = stacks(settings);
    if list.is_empty() && folders.is_empty() {
        return;
    }
    if list.is_empty() {
        list.clone_from(&seen);
    }
    list.extend(folders);
    if let Err(e) = save_keys("taskbar", &[("pinned", &toml_array(&list)), ("windows_pins", &toml_array(&seen))]) {
        log::debug(&e);
    }
}

/// 1.x started by a task at sign-in. It names the same program, so with ours
/// CyexsDock would start twice.
fn take_over_start() {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let task = |what: &[&str]| std::process::Command::new("schtasks").args(what).args(["/tn", "Cyexs"]).creation_flags(NO_WINDOW).output().is_ok_and(|o| o.status.success());
    if !task(&["/query"]) {
        return;
    }
    // Where it can't be taken away, it goes on starting this version.
    let gone = task(&["/delete", "/f"]);
    if let Err(e) = crate::settings::edit::save_key("general", "start_with_windows", if gone { "true" } else { "false" }) {
        log::debug(&e);
    }
}

pub fn from_1x() {
    // Reading Windows' pins needs COM, which the UI thread gets only later.
    let work = std::thread::spawn(|| {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        move_all();
    });
    if work.join().is_err() {
        log::debug("bringing over what 1.x kept failed");
    }
}

fn move_all() {
    let dir = crate::config::data_dir();
    let Some(old) = dir.parent().map(|d| d.join("settings.json")) else { return };
    if !dir.join(DONE).exists() && old.exists() {
        let settings = json(&old);
        bring_settings(&settings);
        bring_account(&settings);
        bring_pins(&old.with_file_name("pinned_apps.json"), &settings);
        take_over_start();
    }
    let Some(place) = bring(&old, &dir, crate::calendar::remind::now()) else { return };
    let has_one = std::fs::read_to_string(crate::config::config_path()).is_ok_and(|t| t.lines().any(|l| l.trim_start().starts_with("place")));
    if !has_one && let Err(e) = crate::settings::edit::save_key("widgets", "place", &crate::settings::edit::toml_string(&place)) {
        log::debug(&e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Value {
        let at = |d: u32, h: u32| Local.with_ymd_and_hms(2026, 12, d, h, 30, 0).unwrap().timestamp_millis();
        serde_json::json!({
            "nectar-weather-city": "Ankara",
            "cyexs-notes": [{ "id": "a", "text": "süt", "updatedAt": 5 }, { "id": "b", "text": "  ", "updatedAt": 6 }],
            // As a string, as an older 1.x wrote it.
            "cyexs-todos": r#"[{"id":"t","text":" kira ","due":{"day":"2026-12-25","time":"18:00"},"done":false,"addedAt":7},{"id":"u","text":"ara","due":{"day":"2026-12-26"},"done":true,"addedAt":8}]"#,
            "cyexs-local-events": [
                { "id": "1", "title": "Toplantı", "start": at(24, 14), "end": at(24, 15), "allDay": false, "repeat": "none" },
                { "id": "2", "title": "Geçti", "start": at(2, 14), "end": at(2, 15), "allDay": false, "repeat": "none" },
                { "id": "3", "title": "Her hafta", "start": at(24, 14), "end": at(24, 15), "allDay": false, "repeat": "weekly" },
            ],
        })
    }

    fn minute(d: u32, h: u32, m: u32) -> i64 {
        minutes(NaiveDate::from_ymd_opt(2026, 12, d).unwrap(), NaiveTime::from_hms_opt(h, m, 0).unwrap())
    }

    #[test]
    fn what_1x_kept_is_understood() {
        let o = read(&settings(), minute(22, 12, 0));
        assert_eq!(o.notes, [Note { text: "süt".into(), at_ms: 5 }]);
        assert_eq!(o.todos[0], Todo { text: "kira".into(), due: Some(minute(25, 18, 0)), done: false, added_ms: 7 });
        assert_eq!((o.todos[1].due, o.todos[1].done), (Some(minute(26, 9, 0)), true));
        assert_eq!(o.reminders, [Reminder { what: "Toplantı".into(), at: minute(24, 14, 30), said: false, seen: false }]);
        assert_eq!(o.place.as_deref(), Some("Ankara"));
        assert_eq!(read(&Value::Null, 0), Old::default());
    }

    #[test]
    fn pins_that_mean_nothing_here_are_left_out() {
        let exe = std::env::current_exe().unwrap().to_string_lossy().into_owned();
        let old = serde_json::json!([
            { "name": "A", "path": exe }, { "name": "B", "path": "C:\\gone\\b.exe" }, { "name": "C", "path": "Pkg_abc!App" },
            { "name": "D", "path": "shell:AppsFolder\\Other_x!App" }, { "name": "E", "path": "nectar-settings" }, { "name": "G", "path": "Gone_x!App" }, { "name": "F" }
        ]);
        assert_eq!(pins(&old, &[], |e| !e.contains("Gone")), [exe.as_str(), "shell:AppsFolder\\Pkg_abc!App", "shell:AppsFolder\\Other_x!App"]);
        assert!(pins(&Value::Null, &[], |_| true).is_empty());
    }

    #[test]
    fn a_web_app_stays_itself_and_does_not_become_its_browser() {
        let exe = std::env::current_exe().unwrap().to_string_lossy().into_owned();
        let old = serde_json::json!([{ "name": "YouTube Music", "path": exe, "args": "--profile-directory=Default --app-id=abc" }, { "name": "Chrome", "path": exe, "args": "--source-shortcut-location=taskbar" }]);
        let windows = ["C:\\pins\\Chrome.lnk".to_string(), "C:\\pins\\YouTube Music.lnk".to_string()];
        assert_eq!(pins(&old, &windows, |_| true), [windows[1].as_str(), exe.as_str()]);
    }

    #[test]
    fn stacks_become_pins_while_their_folder_is_there() {
        let dir = std::env::temp_dir().to_string_lossy().into_owned();
        let kept = serde_json::json!([{ "path": dir, "sort": "date" }, { "path": "C:\\gone\\folder", "sort": "name" }]).to_string();
        assert_eq!(stacks(&serde_json::json!({ "nectar-dock-stacks": kept })), [dir]);
        assert!(stacks(&Value::Null).is_empty());
    }

    #[test]
    fn settings_that_mean_the_same_come_along() {
        let old = serde_json::json!({
            "nectar-language": "de", "nectar-cat-visible": "false", "nectar-cat-color": "tabby", "nectar-cat-outfit": "auto", "nectar-notch-monitor-mode": "primary", "nectar-temp-unit": "fahrenheit", "nectar-dock-mode": "peek",
            "nectar-dock-monitor-mode": "primary", "nectar-dock-enabled": "false", "nectar-dock-search-enabled": "false", "nectar-dock-show-desktop-corner": "true",
        });
        let text = same_settings(&old).iter().fold(String::new(), |t, (table, key, value)| crate::settings::edit::set_value(&t, table, key, value));
        let c = crate::config::parse(&text).unwrap();
        assert_eq!((c.general.language.as_str(), c.general.follow, c.widgets.units.name()), ("de", crate::config::FollowMode::Primary, "fahrenheit"));
        assert_eq!((c.taskbar.hiding(), c.taskbar.monitors), (crate::config::BarHide::Always, crate::config::BarMonitors::Primary));
        assert!(!c.taskbar.enabled && !c.taskbar.search && c.taskbar.desktop);
        assert_eq!((c.island.cat, c.island.cat_colour, c.island.cat_hat), (false, crate::cat::Colour::Tabby, crate::cat::Hat::Auto));
        let fixed = serde_json::json!({ "nectar-dock-mode": "fixed", "nectar-language": "ar", "nectar-dock-monitor-mode": "specific" });
        assert_eq!(same_settings(&fixed), [("taskbar", "autohide", "false")], "what isn't known here is left alone");
        assert!(same_settings(&Value::Null).is_empty());
    }

    #[test]
    fn it_happens_once_and_writes_over_nothing() {
        let dir = std::env::temp_dir().join(format!("cyexsdock-moving-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let old = dir.join("old.json");
        assert_eq!(bring(&old, &dir, 0), None, "nothing there yet");
        std::fs::write(&old, settings().to_string()).unwrap();
        std::fs::write(dir.join("notes.json"), "[]").unwrap();
        assert_eq!(bring(&old, &dir, minute(22, 12, 0)).as_deref(), Some("Ankara"));
        assert_eq!(std::fs::read_to_string(dir.join("notes.json")).unwrap(), "[]");
        assert_eq!(kept::load::<Vec<Todo>>(&dir.join("todos.json")).len(), 2);
        assert_eq!(bring(&old, &dir, 0), None, "done before");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
