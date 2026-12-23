//! Settings' "Your calendars": following a calendar by its secret link, with
//! the steps to find that link at Google Calendar, Outlook and Todoist, or a
//! CalDAV account by its login.

use crate::calendar::feeds::{self, Check, Feed};
use crate::config::Rgba;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use super::widgets::{self, Look, Pointer, faint};
use crate::ui::field::Field;
use crate::ui::painter::{Align, Painter, TextStyle};
use windows::Win32::Foundation::HWND;

/// Where the link is found: the name, the settings page, and the steps.
/// Without a page it is an account to log in to.
pub struct Provider {
    pub name: &'static str,
    pub page: &'static str,
    pub steps: &'static [&'static str],
}

pub const PROVIDERS: [Provider; 4] = [
    Provider {
        name: "Google",
        page: "https://calendar.google.com/calendar/r/settings",
        steps: &[
            k!("Open Google Calendar's settings with the button below."),
            k!("On the left, under \u{201C}Settings for my calendars\u{201D}, pick a calendar."),
            k!("Copy \u{201C}Secret address in iCal format\u{201D}, then press Paste link."),
        ],
    },
    Provider {
        name: "Outlook",
        page: "https://outlook.live.com/calendar/0/options/calendar/SharedCalendars",
        steps: &[
            k!("Open Outlook's shared calendar settings with the button below."),
            k!("Under \u{201C}Publish a calendar\u{201D}, pick a calendar and \u{201C}Can view all details\u{201D}, then Publish."),
            k!("Copy the ICS link, then press Paste link."),
        ],
    },
    Provider {
        name: "Todoist",
        page: "https://app.todoist.com/app/settings/integrations",
        steps: &[
            k!("Open Todoist's integration settings with the button below."),
            k!("Find \u{201C}Calendar Subscription URL\u{201D} (or a project's \u{201C}Project calendar feed\u{201D})."),
            k!("Copy the link, then press Paste link."),
        ],
    },
    Provider {
        name: "CalDAV",
        page: "",
        steps: &[
            k!("Works with Nextcloud, iCloud, Fastmail and other CalDAV servers."),
            k!("Make an app password in your account's security settings there."),
        ],
    },
];

/// The account being typed: server, username and password.
pub struct Account(pub [Field; 3]);

const HINTS: [&str; 3] = [k!("Server address"), k!("Username"), k!("App password")];

impl Default for Account {
    fn default() -> Self {
        Account([Field::with_room(500), Field::with_room(200), Field::secret(200)])
    }
}

impl Account {
    /// The field typed into.
    pub fn at(&self) -> Option<usize> {
        self.0.iter().position(Field::active)
    }

    pub fn focus(&mut self, i: usize, hwnd: HWND) {
        self.let_go();
        self.0[i].focus(hwnd);
    }

    pub fn let_go(&mut self) {
        self.0.iter_mut().for_each(Field::let_go);
    }
}

const GOOD: Rgba = Rgba(0x5E, 0xD6, 0x7E, 0xFF);
const TROUBLE: Rgba = Rgba(0xFF, 0xC4, 0x4D, 0xFF);
const LINE_H: f32 = 20.0;
const FEED_H: f32 = 30.0;
const FIELD_H: f32 = 30.0;
/// From the row's top to the provider choice.
const FIRST: f32 = 62.0;
/// The part above the list of calendars.
const ABOVE_LIST: f32 = 240.0;

/// What a press does here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CalHit {
    Provider(usize),
    Open(usize),
    Paste,
    /// Type into this field of the account.
    Field(usize),
    Connect,
    Remove(usize),
}

/// The row's height with `feeds` calendars followed.
pub fn height(feeds: usize) -> f32 {
    ABOVE_LIST + feeds as f32 * FEED_H + 12.0
}

/// What the last link added came to, and in what colour.
pub fn words(c: &Check) -> (String, Option<Rgba>) {
    match c {
        Check::Idle => (tr("Only read: CyexsDock never changes your calendar.").into(), None),
        Check::Checking => (tr("Checking the link\u{2026}").into(), None),
        Check::Found { name, events } => (if *events == 1 { trf("Found 1 event in {} \u{2713}", &[name]) } else { trf("Found {} events in {} \u{2713}", &[events, name]) }, Some(GOOD)),
        Check::NotALink => (tr("That isn't a calendar link: copy the link first, then press Paste link.").into(), Some(TROUBLE)),
        Check::NotCalendar => (tr("That link gives a web page, not a calendar: copy the secret (iCal) address.").into(), Some(TROUBLE)),
        Check::NoAnswer => (tr("The link didn't answer: check the internet connection, or copy it again.").into(), Some(TROUBLE)),
        Check::Already => (tr("That calendar is here already.").into(), None),
        Check::TooMany => (tr("Up to 8 calendars can be followed.").into(), Some(TROUBLE)),
        Check::NotAnAccount => (tr("Enter an https:// address, your username and the app password.").into(), Some(TROUBLE)),
        Check::BadLogin => (tr("The server refused the username or password. Many servers need an app password here.").into(), Some(TROUBLE)),
        Check::NoServer => (tr("The server didn't answer: check the address and the internet connection.").into(), Some(TROUBLE)),
        Check::NoneThere => (tr("No calendars were found at that address.").into(), Some(TROUBLE)),
    }
}

/// How a followed calendar is doing.
fn state_of(f: &Feed) -> String {
    match f.count {
        Some(1) => tr("1 event").into(),
        Some(n) => trf("{} events", &[&n]),
        None => tr("Not read yet").into(),
    }
}

/// The account's fields in two lines, and the button beside the last.
fn draw_account(p: &mut Painter, ptr: &Pointer, x: f32, y: f32, w: f32, account: &Account, hits: &mut Vec<(RectF, CalHit)>) {
    const GAP: f32 = 8.0;
    let label = tr("Connect");
    let button = widgets::button_width(p, label);
    let half = (w - button - 2.0 * GAP) / 2.0;
    let line2 = y + FIELD_H + 4.0;
    let boxes = [
        RectF { x, y, w, h: FIELD_H },
        RectF { x, y: line2, w: half, h: FIELD_H },
        RectF { x: x + half + GAP, y: line2, w: half, h: FIELD_H },
    ];
    for (i, (b, f)) in boxes.into_iter().zip(&account.0).enumerate() {
        p.round_rect(b, widgets::R_CONTROL, faint(if ptr.look(b) == Look::Idle { 0x0A } else { 0x10 }));
        let edge = if f.active() { p.theme.accent } else { faint(0x18) };
        p.round_rect_stroke(b, widgets::R_CONTROL, 1.0, edge);
        f.draw(p, RectF { x: b.x + 10.0, w: b.w - 20.0, ..b }, tr(HINTS[i]), 13.0);
        hits.push((b, CalHit::Field(i)));
    }
    let b = widgets::button(p, ptr, x + w - button, line2, label);
    hits.push((b, CalHit::Connect));
}

/// Draws the part below the row's label; `chosen` is the provider shown.
pub fn draw(p: &mut Painter, ptr: &Pointer, r: RectF, chosen: usize, account: &Account, hits: &mut Vec<(RectF, CalHit)>) {
    let x0 = r.x + widgets::INSET;
    let y = r.y + FIRST;
    let names = PROVIDERS.map(|pr| pr.name);
    let segs = widgets::segments(p, ptr, x0, y + 14.0, &names, Some(chosen));
    hits.extend(segs.into_iter().enumerate().map(|(i, s)| (s, CalHit::Provider(i))));
    let pr = &PROVIDERS[chosen.min(PROVIDERS.len() - 1)];
    let step = TextStyle { size: 12.0, color: faint(0xD8), ..TextStyle::default() };
    for (k, s) in pr.steps.iter().enumerate() {
        p.text(&format!("{}.  {}", k + 1, tr(s)), RectF { x: x0, y: y + 40.0 + k as f32 * LINE_H, w: r.w - 36.0, h: LINE_H }, &step);
    }
    let by = y + 40.0 + 3.0 * LINE_H + 8.0;
    if pr.page.is_empty() {
        // In the third step's place and the buttons'.
        draw_account(p, ptr, x0, by - 27.0, r.w - 36.0, account, hits);
    } else {
        let open = widgets::button(p, ptr, x0, by, &trf("Open {}", &[&pr.name]));
        hits.push((open, CalHit::Open(chosen)));
        let paste = widgets::button(p, ptr, open.x + open.w + 10.0, by, tr("Paste link"));
        hits.push((paste, CalHit::Paste));
    }
    let (said, colour) = words(&feeds::check());
    let st = TextStyle { size: 12.0, weight: if colour.is_some() { 600 } else { 400 }, color: colour.unwrap_or(faint(0x88)), ..TextStyle::default() };
    p.text(&said, RectF { x: x0, y: by + 40.0, w: r.w - 36.0, h: LINE_H }, &st);
    let mut fy = r.y + ABOVE_LIST;
    for (i, f) in feeds::feeds().iter().enumerate() {
        let line = RectF { x: x0, y: fy, w: r.w - 36.0, h: FEED_H };
        p.circle(line.x + 5.0, line.y + FEED_H / 2.0, 4.0, f.colour);
        let name = TextStyle { size: 12.5, weight: 600, color: faint(0xFF), ellipsis: true, ..TextStyle::default() };
        p.text(&f.name, RectF { x: line.x + 18.0, w: line.w * 0.5, ..line }, &name);
        let soft = TextStyle { size: 12.0, color: faint(0x88), align: Align::Right, ..TextStyle::default() };
        p.text(&state_of(f), RectF { x: line.x + line.w * 0.5, w: line.w * 0.5 - 36.0, ..line }, &soft);
        let x = RectF { x: line.x + line.w - 28.0, w: 28.0, ..line };
        widgets::cross(p, ptr, x, 10.0);
        hits.push((x, CalHit::Remove(i)));
        fy += FEED_H;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "pictures to look at"]
    fn look_calendars() {
        let ev = |start: i64| crate::calendar::ics::Event { title: "".into(), start, end: start, all_day: false };
        feeds::pretend(&["Work", "Todoist"], vec![(0, ev(0)), (0, ev(1)), (1, ev(2))]);
        let mut account = Account::default();
        for (name, chosen) in [("settings-calendars", 0), ("settings-caldav", 3), ("settings-caldav-typed", 3)] {
            if name.ends_with("typed") {
                account.0[0].text = "cloud.example.com".into();
                account.0[1] = Field::typed("alice");
                account.0[2].text = "secret".into();
            }
            crate::ui::painter::shot::take(name, 480, height(2) as u32, |p| {
                let mut hits = Vec::new();
                draw(p, &Pointer::default(), RectF { x: 0.0, y: 0.0, w: 480.0, h: height(2) }, chosen, &account, &mut hits);
            });
        }
    }

    #[test]
    fn each_provider_opens_its_own_settings_over_https() {
        for p in &PROVIDERS {
            assert!(p.page.starts_with("https://") || p.name == "CalDAV", "{}", p.name);
            assert!(p.steps.iter().all(|s| !s.is_empty()));
        }
        assert!(PROVIDERS[2].steps[1].contains("Calendar Subscription URL"));
    }

    #[test]
    fn what_a_link_came_to_is_said_plainly() {
        assert_eq!(words(&Check::Found { name: "Work".into(), events: 12 }), ("Found 12 events in Work \u{2713}".to_string(), Some(GOOD)));
        assert!(words(&Check::Found { name: "W".into(), events: 1 }).0.contains("1 event in"));
        assert_eq!(words(&Check::NotCalendar).1, Some(TROUBLE));
        assert_eq!(words(&Check::Idle).1, None);
        assert_eq!(height(0) + 2.0 * FEED_H, height(2));
    }
}
