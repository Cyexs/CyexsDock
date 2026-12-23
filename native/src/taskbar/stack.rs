//! A folder pinned to the dock: a click lists its newest files.

use std::os::windows::fs::MetadataExt;
use std::path::Path;
use std::time::SystemTime;

use super::flyout::{MENU_HEADER_H, MENU_ROW_H, MENU_SEP_H, PAD};
use super::jumplist::on_this_pc;

/// The most files a stack lists.
const MOST: usize = 15;
const HIDDEN: u32 = 0x2;
const SYSTEM: u32 = 0x4;

#[derive(Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub folder: bool,
}

/// What is in `folder`, newest first, without what Explorer hides. `None`
/// when it is no folder, can't be read, or isn't on this PC: a network
/// folder that doesn't answer would hold the dock up.
pub fn newest(folder: &str) -> Option<Vec<Entry>> {
    if !on_this_pc(folder) || !Path::new(folder).is_dir() {
        return None;
    }
    let mut found: Vec<(SystemTime, Entry)> = std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok().filter(|m| m.file_attributes() & (HIDDEN | SYSTEM) == 0)?;
            let entry = Entry { name: e.file_name().to_string_lossy().into_owned(), path: e.path().to_string_lossy().into_owned(), folder: m.is_dir() };
            Some((m.modified().ok()?, entry))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    found.truncate(MOST);
    Some(found.into_iter().map(|(_, e)| e).collect())
}

/// How many files fit a menu `max_h` high (DIP), beside its title and the
/// line that opens the folder.
pub fn room(max_h: f32) -> usize {
    ((max_h - 2.0 * PAD - MENU_HEADER_H - MENU_SEP_H - MENU_ROW_H) / MENU_ROW_H).max(0.0) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stack_lists_its_newest_files_first() {
        let dir = std::env::temp_dir().join(format!("cyexs-stack-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("folder")).unwrap();
        let at = |secs| SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs);
        for (name, secs) in [("old.txt", 1_000_000_000), ("new.txt", 4_000_000_000), ("mid.txt", 1_500_000_000)] {
            std::fs::File::create(dir.join(name)).unwrap().set_modified(at(secs)).unwrap();
        }
        let names: Vec<String> = newest(&dir.to_string_lossy()).unwrap().into_iter().map(|e| e.name).collect();
        let file = newest(&dir.join("old.txt").to_string_lossy());
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(names, ["new.txt", "folder", "mid.txt", "old.txt"]);
        assert_eq!(file, None, "a file is no stack");
        assert_eq!(newest(r"\\server\share"), None, "a network folder isn't waited for");
    }

    #[test]
    fn a_stack_fits_its_screen() {
        let all = |n: usize| 2.0 * PAD + MENU_HEADER_H + MENU_SEP_H + (n + 1) as f32 * MENU_ROW_H;
        assert_eq!((room(all(4)), room(all(4) - 1.0), room(0.0)), (4, 3, 0));
    }
}
