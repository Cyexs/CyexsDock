//! Focus: while a timer runs with it on, notifications don't pop up on the
//! island. They are still in their tab, and the end says how many came and
//! from whom.

use std::cell::RefCell;

/// The most apps the end names.
const NAMED: usize = 3;

#[derive(Default)]
struct Held {
    on: bool,
    count: u32,
    /// Who sent them, each once, the first one first.
    apps: Vec<String>,
}

impl Held {
    fn take(&mut self, app: &str) -> bool {
        if self.on {
            self.count += 1;
            if !self.apps.iter().any(|a| a == app) {
                self.apps.push(app.into());
            }
        }
        self.on
    }
}

thread_local! {
    static HELD: RefCell<Held> = RefCell::default();
}

/// Turns it on, or off: then what it held back meanwhile comes out.
pub fn set(on: bool) -> (u32, Vec<String>) {
    HELD.with_borrow_mut(|h| {
        if h.on == on {
            return (0, Vec::new());
        }
        let was = std::mem::replace(h, Held { on, ..Held::default() });
        (was.count, was.apps)
    })
}

/// Whether a notification of `app` is held back; it is then counted.
pub fn holds(app: &str) -> bool {
    HELD.with_borrow_mut(|h| h.take(app))
}

/// How many wait, while it is on.
pub fn waiting() -> Option<u32> {
    HELD.with_borrow(|h| h.on.then_some(h.count))
}

/// "WhatsApp, Discord", and "+2" for those there is no room for.
pub fn names(apps: &[String]) -> String {
    let shown = apps.iter().take(NAMED).cloned().collect::<Vec<_>>().join(", ");
    match apps.len().saturating_sub(NAMED) {
        0 => shown,
        more => format!("{shown} +{more}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_counts_only_while_on_and_hands_over_once() {
        assert!(!holds("Mail"));
        set(true);
        assert!(holds("Mail") && holds("Discord") && holds("Mail"));
        assert_eq!(waiting(), Some(3));
        assert_eq!(set(true), (0, vec![]), "on already: nothing is lost");
        assert_eq!(set(false), (3, vec!["Mail".to_string(), "Discord".into()]));
        assert_eq!((set(false).0, waiting(), holds("Mail")), (0, None, false));
    }

    #[test]
    fn many_apps_are_cut_short() {
        let apps = ["a", "b", "c", "d", "e"].map(String::from);
        assert_eq!((names(&apps[..2]), names(&apps)), ("a, b".into(), "a, b, c +2".into()));
    }
}
