//! The Prayer tab: the sky with the sun on its way and the time left, and the
//! day's six times beside it. The town is the one the weather uses.

use std::path::PathBuf;
use std::time::Duration;

use chrono::{Local, NaiveDateTime, Timelike};
use windows::Foundation::Numerics::Vector2;

use super::{MAGHRIB, Next, SUNRISE, Times, name};
use crate::config::{Rgba, data_dir};
use crate::daylight::{arc_point, draw_arc, draw_light, way};
use crate::events::{AppEvent, EventSender};
use crate::i18n::{tr, trf};
use crate::kept;
use crate::layout::RectF;
use crate::log;
use crate::panels::{Ctx, Panel, PanelId};
use crate::popups::PopupKind;
use crate::settings::edit::{save_key, toml_string};
use crate::ui::field::Field;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::widgets::timer::now_ms;
use crate::widgets::weather::Trouble;

const RADIUS: f32 = 16.0;
const GAP: f32 = 10.0;
const CARD: u8 = 0x12;
/// The sky's share of the tab; the times have the rest.
const SKY_SHARE: f32 = 0.6;
const ROW_R: f32 = 9.0;
/// After a failure it is asked again on the next opening, but not sooner.
const RETRY_MS: u64 = 60_000;
/// From here on the closed island counts the minutes down.
const SOON_S: i64 = 45 * 60;
/// How often the waiting thread looks at the clock: the PC may have slept.
const LOOK: Duration = Duration::from_secs(20);
/// Later than this after a time, it isn't called any more.
const LATE_S: i64 = 120;

const GLYPH_PLACE: char = '\u{E81D}';

#[derive(Clone, Debug, PartialEq)]
pub enum PrayerAction {
    EditPlace,
}

#[derive(Default)]
pub struct PrayerPanel {
    times: Times,
    file: Option<PathBuf>,
    /// The place in the settings.
    place: String,
    field: Field,
    editing: bool,
    trouble: Option<Trouble>,
    asked: Option<u64>,
    waiting: bool,
    /// What the waiting thread waits for; an older thread's news is ignored.
    due: Option<(NaiveDateTime, usize)>,
    alert: bool,
    count: bool,
    popups: Vec<PopupKind>,
}

fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

fn clock(minute: u32) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

/// "1 h 24 min"; a started minute counts whole.
fn left_words(seconds: i64) -> String {
    let m = (seconds + 59) / 60;
    if m >= 60 { trf("{} h {} min", &[&(m / 60), &(m % 60)]) } else { trf("{} min", &[&m]) }
}

impl PrayerPanel {
    pub fn new(tx: &EventSender) -> Self {
        let file = data_dir().join("prayer.json");
        let times: Times = kept::load(&file);
        let mut p = Self { place: times.asked.clone(), times, file: Some(file), alert: true, count: true, ..Self::default() };
        p.ask(tx);
        p.wait(tx);
        p
    }

    fn follow(&mut self, ctx: &Ctx) {
        self.alert = ctx.cfg.prayer.alert;
        self.count = ctx.cfg.prayer.countdown;
        let place = ctx.cfg.widgets.place.trim();
        if self.place != place {
            self.move_to(place.to_string());
        }
    }

    fn move_to(&mut self, place: String) {
        self.place = place;
        self.times = Times::default();
        self.trouble = None;
        self.asked = None;
        self.due = None;
    }

    /// Fetches what is missing, if there is a place to ask for.
    fn ask(&mut self, tx: &EventSender) {
        let now = now_ms();
        if self.place.is_empty() || self.asked.is_some_and(|t| now.saturating_sub(t) < RETRY_MS) {
            return;
        }
        let Some(month) = self.times.missing(Local::now().date_naive()) else { return };
        self.asked = Some(now);
        self.waiting = true;
        super::fetch(self.place.clone(), month, tx.clone());
    }

    /// Has `PrayerDue` sent when the next time comes.
    fn wait(&mut self, tx: &EventSender) {
        let now = Local::now().naive_local();
        if let Some(d) = self.times.day(now.date()) {
            crate::daylight::set_sun(d.at[SUNRISE], d.at[MAGHRIB]);
        }
        let Some(next) = self.times.next(now) else { return };
        let at = now.with_nanosecond(0).unwrap_or(now) + chrono::Duration::seconds(next.left);
        if self.due == Some((at, next.which)) {
            return;
        }
        self.due = Some((at, next.which));
        let tx = tx.clone();
        crate::net::spawn("prayer-wait", move || {
            while let Ok(left) = (at - Local::now().naive_local()).to_std() {
                std::thread::sleep(left.min(LOOK) + Duration::from_millis(5));
            }
            tx.send(AppEvent::PrayerDue(at));
        });
    }

    /// The time waited for has come. A PC that slept through it says nothing.
    fn say_due(&mut self, at: NaiveDateTime, now: NaiveDateTime) -> bool {
        let Some((_, which)) = self.due.filter(|d| d.0 == at) else { return false };
        self.due = None;
        if self.alert && which != SUNRISE && (now - at).num_seconds() < LATE_S {
            self.popups.push(PopupKind::Reminder { what: trf("Time for {}", &[&tr(name(which))]), when: at.format("%H:%M").to_string() });
        }
        true
    }

    fn stop_editing(&mut self) {
        self.editing = false;
        self.field.release();
    }

    fn save_place(&mut self, place: String, ctx: &Ctx) {
        match save_key("widgets", "place", &toml_string(&place)) {
            Ok(_) => {
                self.move_to(place);
                self.ask(ctx.tx);
            }
            Err(e) => log::debug(&e),
        }
    }

    fn draw_at(&mut self, p: &mut Painter, area: RectF, now: NaiveDateTime, hits: &mut Vec<HitRegion>) {
        let today = self.times.day(now.date()).map(|d| d.at);
        let (Some(at), Some(next), false) = (today, self.times.next(now), self.editing) else {
            return self.draw_ask(p, area, hits);
        };
        let w = ((area.w - GAP) * SKY_SHARE).round();
        self.draw_sky(p, RectF { w, ..area }, now, &at, next, hits);
        draw_times(p, RectF { x: area.x + w + GAP, w: area.w - w - GAP, ..area }, now, &at, next);
    }

    fn draw_sky(&self, p: &mut Painter, r: RectF, now: NaiveDateTime, at: &[u32; 6], next: Next, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let minute = now.hour() * 60 + now.minute();
        let sun = (at[SUNRISE], at[MAGHRIB]);
        let (t, day) = way(minute, sun);
        p.round_rect(r, RADIUS, faint(theme.text, CARD));
        let sky = RectF { x: r.x + 34.0, y: r.y + 48.0, w: r.w - 68.0, h: r.h - 48.0 - 34.0 };
        let here = arc_point(sky, t);
        p.push_clip(r.inset(1.0));
        p.glow(here.x, here.y, 90.0, faint(theme.accent, if day { 0x58 } else { 0x34 }));
        p.pop_clip();

        // The horizon, the whole way, and the part that is behind.
        let ground = sky.y + sky.h;
        let line = |x: f32| Vector2 { x, y: ground };
        p.stroke(&[line(r.x + 18.0), line(r.x + r.w - 18.0)], 1.0, faint(theme.text, 0x24));
        // The way stops short of the moon, which is open to one side.
        let clear = if day { 0.0 } else { 0.05 };
        if t + clear < 1.0 {
            draw_arc(p, sky, (t + clear, 1.0), 2.5, faint(theme.text, 0x2C));
        }
        if t > clear {
            draw_arc(p, sky, (0.0, t - clear), 2.5, theme.accent);
        }
        for (i, &m) in at.iter().enumerate() {
            let (s, on_this_way) = way(m, sun);
            if on_this_way == day && i != SUNRISE && i != MAGHRIB {
                let c = arc_point(sky, s);
                p.circle(c.x, c.y, 4.0, if s <= t { theme.accent } else { faint(theme.text, 0xB0) });
            }
        }
        draw_light(p, here, if day { 8.5 } else { 10.0 }, day, theme.accent);

        let mid = |size, weight, color| TextStyle { size, weight, color, align: Align::Center, ..TextStyle::default() };
        p.text(&left_words(next.left), RectF { y: ground - 52.0, h: 32.0, ..sky }, &mid(25.0, 600, theme.text));
        p.text(&trf("until {}", &[&tr(name(next.which))]), RectF { y: ground - 23.0, h: 17.0, ..sky }, &mid(12.0, 400, theme.subtext));
        let (a, b) = if day { sun } else { (sun.1, sun.0) };
        let small = TextStyle { mono: true, ..mid(11.0, 400, theme.subtext) };
        for (x, m) in [(sky.x, a), (sky.x + sky.w, b)] {
            p.text(&clock(m), RectF { x: x - 26.0, y: ground + 7.0, w: 52.0, h: 16.0 }, &small);
        }

        let head = TextStyle { size: 12.5, weight: 600, color: theme.text, ..TextStyle::default() };
        let place = RectF { x: r.x + 12.0, y: r.y + 10.0, w: (p.text_width(&self.times.place, &head).ceil() + 32.0).min(r.w - 24.0), h: 24.0 };
        p.icon(GLYPH_PLACE, RectF { w: 20.0, ..place }, 12.0, theme.accent);
        p.text(&self.times.place, RectF { x: place.x + 23.0, w: place.w - 25.0, ..place }, &head);
        hits.push(HitRegion { rect: place, action: Action::Prayer(PrayerAction::EditPlace), drag: false });
    }

    /// No times yet: ask for a place, or say what is going on.
    fn draw_ask(&self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        p.round_rect(area, RADIUS, faint(theme.text, CARD));
        let mid = |size, weight, color| TextStyle { size, weight, color, align: Align::Center, ..TextStyle::default() };
        let top = area.y + (area.h - 176.0).max(0.0) / 2.0;
        let sky = RectF { x: area.x + area.w / 2.0 - 52.0, y: top + 12.0, w: 104.0, h: 42.0 };
        draw_arc(p, sky, (0.0, 1.0), 2.5, faint(theme.text, 0x30));
        draw_arc(p, sky, (0.0, 0.62), 2.5, theme.accent);
        let sun = arc_point(sky, 0.62);
        p.glow(sun.x, sun.y, 30.0, faint(theme.accent, 0x60));
        p.circle(sun.x, sun.y, 7.0, theme.accent);
        p.text(tr("Prayer times"), RectF { y: top + 68.0, h: 20.0, ..area }, &mid(14.0, 600, theme.text));
        let loading = self.waiting && !self.editing;
        let note = match self.trouble {
            _ if loading => tr("Looking…"),
            _ if self.editing => tr("Press Enter to save"),
            Some(Trouble::NoSuchPlace) => tr("No place by that name"),
            Some(Trouble::Offline) => tr("The prayer times couldn't be fetched"),
            None => tr("Type your town to see its prayer times"),
        };
        p.text(note, RectF { y: top + 90.0, h: 18.0, ..area }, &mid(11.5, 400, theme.subtext));
        if loading {
            return;
        }
        let f = RectF { x: area.x + area.w / 2.0 - 120.0, y: top + 124.0, w: 240.0, h: 32.0 };
        p.round_rect(f, f.h / 2.0, faint(theme.text, if self.field.active() { 0x2C } else { 0x1C }));
        let hint = if self.place.is_empty() { tr("Town or city") } else { self.place.as_str() };
        self.field.draw(p, RectF { x: f.x + 16.0, w: f.w - 32.0, ..f }, hint, 12.5);
        hits.push(HitRegion { rect: f, action: Action::Prayer(PrayerAction::EditPlace), drag: false });
    }
}

/// The six times, the next one lit and those that are over dimmed.
fn draw_times(p: &mut Painter, r: RectF, now: NaiveDateTime, at: &[u32; 6], next: Next) {
    let theme = p.theme.clone();
    p.round_rect(r, RADIUS, faint(theme.text, CARD));
    let inner = r.inset(8.0);
    let h = inner.h / 6.0;
    let minute = now.hour() * 60 + now.minute();
    for (i, &m) in at.iter().enumerate() {
        let row = RectF { y: inner.y + i as f32 * h + 1.0, h: h - 2.0, ..inner };
        let is_next = i == next.which && m > minute;
        if is_next {
            p.round_rect(row, ROW_R, faint(theme.accent, 0x30));
        }
        let color = if is_next {
            theme.accent
        } else if m <= minute {
            theme.subtext
        } else {
            theme.text
        };
        let st = TextStyle { size: 13.0, weight: if is_next { 600 } else { 400 }, color, ..TextStyle::default() };
        let line = RectF { x: row.x + 12.0, w: row.w - 24.0, ..row };
        p.text(tr(name(i)), RectF { w: line.w - 50.0, ..line }, &st);
        p.text(&clock(m), line, &TextStyle { align: Align::Right, mono: true, ..st });
    }
}

impl Panel for PrayerPanel {
    fn id(&self) -> PanelId {
        PanelId::Prayer
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        self.follow(ctx);
        self.ask(ctx.tx);
        self.wait(ctx.tx);
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.stop_editing();
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        self.draw_at(p, area, Local::now().naive_local(), hits);
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Prayer(PrayerAction::EditPlace) = a else { return false };
        if !self.editing {
            self.editing = true;
            self.field.text.clear();
        }
        self.field.focus(ctx.hwnd);
        true
    }

    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::Prayer { asked, answer } if *asked == self.place => {
                self.waiting = false;
                match answer {
                    Ok(t) => {
                        self.trouble = None;
                        self.asked = None;
                        self.times.add(t.clone(), Local::now().date_naive());
                        if let Some(Err(e)) = self.file.as_ref().map(|f| kept::save(f, &self.times)) {
                            log::debug(&format!("keeping the prayer times failed: {e}"));
                        }
                        self.wait(ctx.tx);
                    }
                    Err(t) => self.trouble = Some(*t),
                }
                true
            }
            AppEvent::PrayerDue(at) => {
                self.follow(ctx);
                if !self.say_due(*at, Local::now().naive_local()) {
                    return false;
                }
                self.ask(ctx.tx);
                self.wait(ctx.tx);
                true
            }
            _ => false,
        }
    }

    /// The minutes left change slowly.
    fn tick_ms(&self) -> Option<u32> {
        Some(5_000)
    }

    fn on_char(&mut self, c: char, ctx: &mut Ctx) -> bool {
        if !self.field.active() {
            return false;
        }
        match c {
            '\r' => {
                let text = self.field.text.trim().to_string();
                self.stop_editing();
                if !text.is_empty() {
                    self.save_place(text, ctx);
                }
            }
            '\u{1b}' => self.stop_editing(),
            c => self.field.type_char(c),
        }
        true
    }

    fn take_popups(&mut self) -> Vec<PopupKind> {
        std::mem::take(&mut self.popups)
    }

    fn soon(&self) -> Option<String> {
        let next = self.times.next(Local::now().naive_local()).filter(|n| self.count && n.left <= SOON_S && n.which != SUNRISE)?;
        Some(format!("{} {}", tr(name(next.which)), left_words(next.left)))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Day, date_text};
    use super::*;
    use chrono::NaiveDate;

    fn at(h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 22).unwrap().and_hms_opt(h, m, 0).unwrap()
    }

    fn panel() -> PrayerPanel {
        let day = |d| Day { date: date_text(NaiveDate::from_ymd_opt(2026, 12, d).unwrap()), at: [408, 501, 785, 923, 1061, 1149] };
        let times = Times { asked: "istanbul".into(), place: "İstanbul".into(), days: vec![day(22), day(23)] };
        PrayerPanel { times, place: "istanbul".into(), alert: true, count: true, ..Default::default() }
    }

    #[test]
    fn a_time_is_called_once_and_not_after_sleeping_through_it() {
        let mut p = panel();
        p.due = Some((at(17, 41), MAGHRIB));
        assert!(!p.say_due(at(15, 23), at(15, 23)), "an older wait");
        assert!(p.say_due(at(17, 41), at(17, 41)));
        assert_eq!(p.take_popups().len(), 1);
        assert!(!p.say_due(at(17, 41), at(17, 41)));
        p.due = Some((at(17, 41), MAGHRIB));
        assert!(p.say_due(at(17, 41), at(19, 0)) && p.take_popups().is_empty());
        p.due = Some((at(8, 21), SUNRISE));
        assert!(p.say_due(at(8, 21), at(8, 21)) && p.take_popups().is_empty());
    }

    #[test]
    fn another_town_forgets_the_old_ones_times() {
        let mut p = panel();
        p.move_to("ankara".into());
        assert!(p.times.days.is_empty() && p.times.next(at(12, 0)).is_none());
    }

    #[test]
    #[ignore = "a picture for the README"]
    fn picture_prayer() {
        use crate::ui::painter::shot;
        let mut p = panel();
        shot::tab(PanelId::Prayer, |c, area, hits| p.draw_at(c, area, at(16, 17), hits));
        shot::tab_as("tab-prayer-night", PanelId::Prayer, |c, area, hits| p.draw_at(c, area, at(21, 40), hits));
        shot::tab_as("tab-prayer-ask", PanelId::Prayer, |c, area, hits| PrayerPanel::default().draw_at(c, area, at(12, 0), hits));
    }
}
