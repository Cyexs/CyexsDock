//! The dock's calendar: what a click on the dock's clock opens. The picked
//! day and everything after it at the left, its month at the right, the whole
//! year behind the month's name. The dock's flyout shows it (`taskbar::daybar`)
//! and nothing of it exists while that is closed.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_DOWN, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RIGHT, VK_UP};

use super::dates::{CELLS, Day, Month, distance, week_start};
use super::ics::Event;
use super::panel::{Item, on_accent};
use super::remind::{self, Shared, when_text};
use super::words::{self, DAY_MIN, Why};
use super::{feeds, holidays};
use crate::config::{Rgba, data_dir};
use crate::events::EventSender;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::todo::Todo;
use crate::ui::field::Field;
use crate::ui::painter::{Align, Painter, TextStyle};

/// The flyout's size and corners (DIP).
pub const SIZE: (f32, f32) = (692.0, 436.0);
pub const RADIUS: f32 = 20.0;

const PAD: f32 = 20.0;
const DAY_W: f32 = 264.0;
const GAP: f32 = 24.0;
/// The picked day's own line, and the box to write in.
const DAY_H: f32 = 66.0;
const WRITE_H: f32 = 34.0;
const SAID_H: f32 = 20.0;
/// A day's name in the list, and the space before the next one.
const NAME_H: f32 = 24.0;
const BELOW: f32 = 6.0;
const REMOVE_W: f32 = 24.0;
/// The month: its name, the weekdays, the weeks' numbers.
const HEAD_H: f32 = 32.0;
const BUTTON: f32 = 30.0;
const NAMES_H: f32 = 24.0;
const WEEK_W: f32 = 26.0;
const MARK: f32 = 30.0;
const BAR_W: f32 = 9.0;
const BAR_GAP: f32 = 2.5;
const MOST_BARS: usize = 3;

/// So many days after the picked one are listed, and so many lines at most.
const AHEAD: i64 = 45;
const MOST_LINES: usize = 60;
const WHEEL_NOTCH: i32 = 120;
/// How far a notch moves the list (DIP), and how long a month slides (ms).
const LIST_STEP: f32 = 56.0;
const SLIDE_MS: u64 = 220;

const TODO: Rgba = Rgba(0x4C, 0xC3, 0x8A, 0xFF);

const GLYPH_ADD: char = '\u{E710}';
const GLYPH_BACK: char = '\u{E70E}';
const GLYPH_ON: char = '\u{E70D}';
const GLYPH_REMOVE: char = '\u{E711}';
const GLYPH_BELL: char = '\u{EA8F}';

/// What a click does.
#[derive(Clone, Debug, PartialEq)]
enum Do {
    Pick(Day),
    /// Months (or years, in the year's view) forward.
    Move(i32),
    Today,
    Year,
    Month(Month),
    Write,
    Remove(i64, String),
    Notifications,
}

/// What the dock does after a click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum After {
    Nothing,
    Draw,
    /// Windows' notifications instead of it.
    Notifications,
}

struct Spot {
    rect: RectF,
    radius: f32,
    does: Do,
}

/// The month before slides out while the new one comes in.
#[derive(Clone, Copy)]
struct Slide {
    from: Month,
    since: u64,
}

pub struct DockCalendar {
    month: Month,
    picked: Day,
    /// The twelve months instead of the days.
    year: bool,
    week_starts: u8,
    reminders: Shared,
    todos: Vec<Todo>,
    field: Field,
    /// The list's offset, and how far it can go.
    scroll: f32,
    most: f32,
    wheel: i32,
    slide: Option<Slide>,
    spots: Vec<Spot>,
}

fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

fn style(size: f32, weight: u16, color: Rgba) -> TextStyle {
    TextStyle { size, weight, color, ..TextStyle::default() }
}

fn now_ms() -> u64 {
    crate::widgets::timer::now_ms()
}

/// How far along a slide is (0 to 1), fast at first.
fn eased(gone: u64) -> f32 {
    let left = 1.0 - (gone as f32 / SLIDE_MS as f32).min(1.0);
    1.0 - left * left * left
}

/// The part of `r` within `view`, if any.
fn seen_in(r: RectF, view: RectF) -> Option<RectF> {
    let (top, bottom) = (r.y.max(view.y), (r.y + r.h).min(view.y + view.h));
    (bottom - top > 1.0).then_some(RectF { y: top, h: bottom - top, ..r })
}

/// A line of the list.
enum Line<'a> {
    Name(Day),
    Nothing,
    Item(Item<'a>, Day),
}

impl DockCalendar {
    pub fn open(tx: &EventSender) -> Self {
        feeds::start(tx.clone());
        let todos: Vec<Todo> = crate::kept::load(&data_dir().join("todos.json"));
        Self::with(remind::shared(tx), todos)
    }

    fn with(reminders: Shared, mut todos: Vec<Todo>) -> Self {
        todos.retain(|t| !t.done && t.due.is_some());
        let today = Day::today();
        reminders.borrow_mut().see();
        DockCalendar {
            month: Month::of(today),
            picked: today,
            year: false,
            week_starts: week_start(),
            reminders,
            todos,
            field: Field::with_room(120),
            scroll: 0.0,
            most: 0.0,
            wheel: 0,
            slide: None,
            spots: Vec::new(),
        }
    }

    /// Still sliding: it wants to be drawn again soon.
    pub fn moving(&self) -> bool {
        self.slide.is_some()
    }

    /// The part under a point, for the light under the pointer.
    pub fn over(&self, x: f32, y: f32) -> Option<(RectF, f32)> {
        self.spots.iter().rev().find(|s| s.rect.contains(x, y)).map(|s| (s.rect, s.radius))
    }

    pub fn click(&mut self, x: f32, y: f32, hwnd: HWND) -> After {
        let Some(does) = self.spots.iter().rev().find(|s| s.rect.contains(x, y)).map(|s| s.does.clone()) else { return After::Nothing };
        match does {
            Do::Pick(d) => self.go_to(d),
            Do::Move(by) => self.turn(by),
            Do::Today => {
                self.year = false;
                self.go_to(Day::today());
            }
            Do::Year => self.year = !self.year,
            Do::Month(m) => {
                self.year = false;
                self.month = m;
            }
            Do::Write => self.field.focus(hwnd),
            Do::Remove(at, what) => self.reminders.borrow_mut().remove(at, &what),
            Do::Notifications => return After::Notifications,
        }
        After::Draw
    }

    /// The wheel at a point: the list moves, or the months.
    pub fn wheel(&mut self, delta: i32, x: f32) -> bool {
        if x < PAD + DAY_W {
            let to = (self.scroll - delta as f32 / WHEEL_NOTCH as f32 * LIST_STEP).clamp(0.0, self.most);
            let moved = to != self.scroll;
            self.scroll = to;
            return moved;
        }
        self.wheel += delta;
        let notches = self.wheel / WHEEL_NOTCH;
        self.wheel -= notches * WHEEL_NOTCH;
        if notches != 0 {
            self.turn(-notches);
        }
        notches != 0
    }

    /// Arrows go from day to day while nothing is being written.
    pub fn key(&mut self, key: VIRTUAL_KEY) -> bool {
        let by = match key {
            VK_LEFT => -1,
            VK_RIGHT => 1,
            VK_UP => -7,
            VK_DOWN => 7,
            VK_HOME => {
                self.go_to(Day::today());
                return true;
            }
            VK_PRIOR | VK_NEXT => {
                self.turn(if key == VK_PRIOR { -1 } else { 1 });
                return true;
            }
            _ => return false,
        };
        self.year = false;
        self.go_to(Day::from_number(self.picked.number() + by));
        true
    }

    /// Whatever is typed goes into the box; no click is needed first.
    pub fn typed(&mut self, c: char, hwnd: HWND) -> bool {
        if c == '\r' {
            return self.set(remind::now());
        }
        if !self.field.active() && (c.is_control() || c == ' ') {
            return false;
        }
        self.field.focus(hwnd);
        self.field.type_char(c);
        true
    }

    /// Enter: the reminder is set and its day shown, or the words stay.
    fn set(&mut self, now: i64) -> bool {
        let Ok((what, at)) = words::read(&self.field.text, self.picked, now) else { return false };
        if !self.reminders.borrow_mut().add(&what, at) {
            return false;
        }
        self.field.text.clear();
        self.go_to(Day::from_number(at.div_euclid(DAY_MIN)));
        true
    }

    fn go_to(&mut self, d: Day) {
        self.picked = d;
        self.scroll = 0.0;
        self.show(Month::of(d));
    }

    fn turn(&mut self, by: i32) {
        if self.year {
            self.month = self.month.moved(by * 12);
        } else {
            self.show(self.month.moved(by));
        }
    }

    fn show(&mut self, m: Month) {
        if m != self.month && !self.year && crate::ui::hover::animations_on() {
            self.slide = Some(Slide { from: self.month, since: now_ms() });
        }
        self.month = m;
    }

    pub fn draw(&mut self, p: &mut Painter) {
        self.spots.clear();
        let today = Day::today();
        let h = SIZE.1 - 2.0 * PAD;
        let left = RectF { x: PAD, y: PAD, w: DAY_W, h };
        let right = RectF { x: PAD + DAY_W + GAP, y: PAD - 4.0, w: SIZE.0 - 2.0 * PAD - DAY_W - GAP, h: h + 4.0 };
        let text = p.theme.text;
        p.round_rect(RectF { x: left.x + left.w + GAP / 2.0, y: PAD, w: 1.0, h }, 0.0, faint(text, 0x16));
        self.draw_day(p, RectF { h: DAY_H, ..left }, today);
        let write = RectF { y: left.y + left.h - WRITE_H, h: WRITE_H, ..left };
        let said = self.understood(remind::now());
        let foot = WRITE_H + if said.is_some() { SAID_H } else { 0.0 } + 8.0;
        self.draw_list(p, RectF { y: left.y + DAY_H, h: left.h - DAY_H - foot, ..left }, today);
        if let Some((words, good)) = said {
            let color = if good { p.theme.accent } else { p.theme.subtext };
            p.text(&words, RectF { x: write.x + 4.0, y: write.y - SAID_H - 2.0, w: write.w - 8.0, h: SAID_H }, &style(12.0, 600, color));
        }
        self.draw_write(p, write);
        self.draw_head(p, RectF { h: HEAD_H, ..right }, today);
        let body = RectF { y: right.y + HEAD_H + 6.0, h: right.h - HEAD_H - 6.0, ..right };
        if self.year { self.draw_year(p, body, today) } else { self.draw_month(p, body, today) }
    }

    fn spot(&mut self, rect: RectF, radius: f32, does: Do) {
        self.spots.push(Spot { rect, radius, does });
    }

    fn draw_day(&self, p: &mut Painter, r: RectF, today: Day) {
        let (text, sub, accent) = (p.theme.text, p.theme.subtext, p.theme.accent);
        let d = self.picked;
        let number = style(52.0, 600, text);
        let n = d.day.to_string();
        let w = p.text_width(&n, &number).ceil() + 2.0;
        p.text(&n, RectF { y: r.y - 8.0, w, h: 60.0, ..r }, &number);
        let side = RectF { x: r.x + w + 12.0, w: r.w - w - 12.0, ..r };
        p.text(&d.text("dddd"), RectF { h: 22.0, ..side }, &style(16.0, 600, accent));
        p.text(&format!("{}  ·  {}", distance(d, today), trf("W{}", &[&d.week()])), RectF { y: r.y + 23.0, h: 18.0, ..side }, &style(12.5, 400, sub));
    }

    /// The picked day's own things, then what comes after it, day by day.
    fn draw_list(&mut self, p: &mut Painter, r: RectF, today: Day) {
        let (sub, accent) = (p.theme.subtext, p.theme.accent);
        let kept = self.reminders.clone();
        let kept = kept.borrow();
        let mut lines: Vec<Line> = Vec::new();
        for n in 0..=AHEAD {
            let d = Day::from_number(self.picked.number() + n);
            let todos = self.todos.iter().filter_map(|t| t.due.map(|at| (at, t))).filter(|(at, _)| at.div_euclid(DAY_MIN) == d.number());
            let mut items: Vec<Item> = feeds::on(d)
                .into_iter()
                .map(|(c, e)| Item::Event(c, e))
                .chain(todos.map(|(at, t)| Item::Event(TODO, Event { title: t.text.as_str().into(), start: at, end: at, all_day: false })))
                .chain(kept.on(d).into_iter().map(Item::Mine))
                .collect();
            items.sort_by_key(Item::order);
            if items.is_empty() {
                if n == 0 {
                    lines.push(Line::Nothing);
                }
                continue;
            }
            // The first day's name is above the list already.
            if n > 0 {
                lines.push(Line::Name(d));
            }
            lines.extend(items.into_iter().map(|i| Line::Item(i, d)));
            if lines.len() >= MOST_LINES {
                break;
            }
        }
        let heights: Vec<f32> = lines
            .iter()
            .map(|l| match l {
                Line::Name(_) => NAME_H + BELOW,
                Line::Nothing => NAME_H,
                Line::Item(i, d) => i.row(p, r.w, *d).h,
            })
            .collect();
        self.most = (heights.iter().sum::<f32>() - r.h).max(0.0);
        self.scroll = self.scroll.min(self.most);
        let mut y = r.y - self.scroll;
        p.push_clip(r);
        for (line, h) in lines.iter().zip(&heights) {
            let at = RectF { y, h: *h, ..r };
            y += h;
            let Some(seen) = seen_in(at, r) else { continue };
            match line {
                Line::Nothing => p.text(tr("Nothing on this day"), at, &style(12.5, 400, sub)),
                Line::Name(d) => {
                    let near = d.number() - today.number();
                    let name = if (0..=1).contains(&near) { format!("{}  ·  {}", distance(*d, today), d.text("d MMM")) } else { d.text("dddd  ·  d MMM") };
                    let color = if near == 0 { accent } else { sub };
                    p.text(&name, RectF { y: at.y + BELOW, h: NAME_H, ..at }, &style(11.5, 600, color));
                }
                Line::Item(item, d) => {
                    item.draw(p, at, *d);
                    if let Item::Mine(one) = item {
                        let x = RectF { x: r.x + r.w - REMOVE_W, w: REMOVE_W, h: REMOVE_W, ..at };
                        p.icon(GLYPH_REMOVE, x, 9.0, sub);
                        if let Some(x) = seen_in(x, seen) {
                            self.spot(x, 8.0, Do::Remove(one.at, one.what.clone()));
                        }
                    }
                }
            }
        }
        p.pop_clip();
        if self.most > 0.0 {
            // How much more there is, and where the list is in it.
            let h = (r.h * r.h / (r.h + self.most)).max(24.0);
            let bar = RectF { x: r.x + r.w + 5.0, y: r.y + (r.h - h) * self.scroll / self.most, w: 3.0, h };
            p.round_rect(bar, 1.5, faint(p.theme.text, 0x38));
        }
    }

    fn understood(&self, now: i64) -> Option<(String, bool)> {
        if self.field.text.trim().is_empty() {
            return None;
        }
        Some(match words::read(&self.field.text, self.picked, now) {
            Ok((_, at)) => (format!("{}  ·  Enter", when_text(at, now)), true),
            Err(Why::NoTime) => (tr("Add a time, like 6pm or tomorrow").into(), false),
            Err(Why::Past) => (tr("That time is over").into(), false),
        })
    }

    fn draw_write(&mut self, p: &mut Painter, r: RectF) {
        let (text, accent) = (p.theme.text, p.theme.accent);
        p.round_rect(r, r.h / 2.0, faint(text, if self.field.active() { 0x2A } else { 0x17 }));
        p.icon(GLYPH_ADD, RectF { x: r.x + 12.0, w: 14.0, ..r }, 11.0, accent);
        self.field.draw(p, RectF { x: r.x + 34.0, w: r.w - 44.0, ..r }, tr("Add a reminder, e.g. Meeting 15:30"), 12.5);
        self.spot(r, r.h / 2.0, Do::Write);
    }

    fn draw_head(&mut self, p: &mut Painter, r: RectF, today: Day) {
        let text = p.theme.text;
        let title = style(17.0, 600, text);
        let name = self.month.first().text(if self.year { "yyyy" } else { "MMMM yyyy" });
        let w = p.text_width(&name, &title).ceil() + 1.0;
        let whole = RectF { x: r.x + WEEK_W - 8.0, w: w + 34.0, ..r };
        p.text(&name, RectF { x: whole.x + 8.0, w, ..r }, &title);
        p.icon(if self.year { GLYPH_BACK } else { GLYPH_ON }, RectF { x: whole.x + 8.0 + w + 4.0, w: 14.0, ..r }, 9.0, p.theme.subtext);
        self.spot(whole, 10.0, Do::Year);

        let mut x = r.x + r.w;
        for (glyph, does) in [(GLYPH_BELL, Do::Notifications), (GLYPH_ON, Do::Move(1)), (GLYPH_BACK, Do::Move(-1))] {
            x -= BUTTON;
            let b = RectF { x, y: r.y + (r.h - BUTTON) / 2.0, w: BUTTON, h: BUTTON };
            p.icon(glyph, b, 12.0, text);
            self.spot(b, BUTTON / 2.0, does);
        }
        if self.month != Month::of(today) || self.picked != today || self.year {
            let st = TextStyle { align: Align::Center, ..style(12.0, 600, text) };
            let w = p.text_width(tr("Today"), &st).ceil() + 24.0;
            let b = RectF { x: x - 6.0 - w, y: r.y + 3.0, w, h: r.h - 6.0 };
            p.round_rect(b, b.h / 2.0, faint(text, 0x1F));
            p.text(tr("Today"), b, &st);
            self.spot(b, b.h / 2.0, Do::Today);
        }
    }

    fn draw_month(&mut self, p: &mut Painter, r: RectF, today: Day) {
        let sub = p.theme.subtext;
        let cw = (r.w - WEEK_W) / 7.0;
        let name = TextStyle { align: Align::Center, ..style(11.5, 600, sub) };
        for (i, d) in self.month.grid(self.week_starts)[..7].iter().enumerate() {
            p.text(&d.text("ddd"), RectF { x: r.x + WEEK_W + i as f32 * cw, w: cw, h: NAMES_H, ..r }, &name);
        }
        let grid = RectF { y: r.y + NAMES_H, h: r.h - NAMES_H, ..r };
        let gone = self.slide.map(|s| now_ms().saturating_sub(s.since));
        if gone.is_some_and(|g| g >= SLIDE_MS) {
            self.slide = None;
        }
        p.push_clip(grid);
        match self.slide {
            Some(s) => {
                let later = (self.month.year, self.month.month) > (s.from.year, s.from.month);
                let dir = if later { 1.0 } else { -1.0 };
                let to = eased(gone.unwrap_or(0));
                self.draw_grid(p, RectF { y: grid.y - dir * to * grid.h, ..grid }, s.from, today, false);
                self.draw_grid(p, RectF { y: grid.y + dir * (1.0 - to) * grid.h, ..grid }, self.month, today, false);
            }
            None => self.draw_grid(p, grid, self.month, today, true),
        }
        p.pop_clip();
    }

    fn draw_grid(&mut self, p: &mut Painter, r: RectF, month: Month, today: Day, clicks: bool) {
        let (text, sub, accent) = (p.theme.text, p.theme.subtext, p.theme.accent);
        let days = month.grid(self.week_starts);
        let rows = CELLS / 7;
        let (cw, ch) = ((r.w - WEEK_W) / 7.0, r.h / rows as f32);
        let week = TextStyle { align: Align::Center, ..style(10.5, 400, faint(sub, sub.3 / 2)) };
        for row in 0..rows {
            // A week is numbered by its Thursday, whatever day it starts with.
            let thursday = days[row * 7..row * 7 + 7].iter().find(|d| d.weekday() == 3).copied().unwrap_or(days[row * 7]);
            p.text(&thursday.week().to_string(), RectF { x: r.x, y: r.y + row as f32 * ch, w: WEEK_W - 6.0, h: MARK + 4.0 }, &week);
        }
        for (i, d) in days.iter().enumerate() {
            let cell = RectF { x: r.x + WEEK_W + (i % 7) as f32 * cw, y: r.y + (i / 7) as f32 * ch, w: cw, h: ch };
            let mark = RectF { x: cell.x + (cw - MARK) / 2.0, y: cell.y + 2.0, w: MARK, h: MARK };
            let ours = Month::of(*d) == month;
            let color = if *d == today {
                p.glow(cell.x + cw / 2.0, mark.y + MARK / 2.0, MARK * 0.95, faint(accent, 0x50));
                p.round_rect(mark, MARK / 2.0, accent);
                on_accent(accent)
            } else if !ours {
                faint(sub, sub.3 / 2)
            } else if holidays::on(*d).is_some() {
                holidays::COLOUR
            } else if d.weekday() >= 5 {
                sub
            } else {
                text
            };
            if *d == self.picked && *d != today {
                p.round_rect(mark, MARK / 2.0, faint(text, 0x26));
                p.round_rect_stroke(mark, MARK / 2.0, 1.2, faint(accent, 0xC0));
            }
            let weight = if *d == today || *d == self.picked { 700 } else { 500 };
            p.text(&d.day.to_string(), mark, &TextStyle { align: Align::Center, ..style(13.5, weight, color) });
            self.draw_bars(p, cell, mark.y + MARK + 3.0, *d, ours);
            if clicks {
                self.spot(RectF { x: cell.x + 2.0, w: cw - 4.0, h: ch - 2.0, ..cell }, 10.0, Do::Pick(*d));
            }
        }
    }

    /// What a day has, as short bars in their calendars' colours.
    fn draw_bars(&self, p: &mut Painter, cell: RectF, y: f32, d: Day, ours: bool) {
        let mine = self.reminders.borrow().on(d).iter().any(|r| !r.said).then_some(p.theme.accent);
        let todo = self.todos.iter().any(|t| t.due.is_some_and(|at| at.div_euclid(DAY_MIN) == d.number())).then_some(TODO);
        let feast = holidays::on(d).map(|_| holidays::COLOUR);
        let bars: Vec<Rgba> = mine.into_iter().chain(todo).chain(feast).chain(feeds::colours_on(d)).take(MOST_BARS).collect();
        let w = bars.len() as f32 * (BAR_W + BAR_GAP) - BAR_GAP;
        for (k, c) in bars.iter().enumerate() {
            let x = cell.x + (cell.w - w) / 2.0 + k as f32 * (BAR_W + BAR_GAP);
            p.round_rect(RectF { x, y, w: BAR_W, h: 3.0 }, 1.5, faint(*c, if ours { 0xFF } else { 0x66 }));
        }
    }

    /// Twelve small months; a click goes there.
    fn draw_year(&mut self, p: &mut Painter, r: RectF, today: Day) {
        let (text, sub, accent) = (p.theme.text, p.theme.subtext, p.theme.accent);
        let (cw, ch) = (r.w / 4.0, r.h / 3.0);
        for n in 0..12u8 {
            let m = Month { year: self.month.year, month: n + 1 };
            let cell = RectF { x: r.x + f32::from(n % 4) * cw + 4.0, y: r.y + f32::from(n / 4) * ch + 3.0, w: cw - 8.0, h: ch - 6.0 };
            let now = m == Month::of(today);
            if now {
                p.round_rect(cell, 12.0, faint(accent, 0x24));
            }
            p.text(&m.first().text("MMMM"), RectF { x: cell.x + 7.0, y: cell.y + 4.0, w: cell.w - 14.0, h: 17.0 }, &style(11.5, 600, if now { accent } else { text }));
            let (dw, dh) = ((cell.w - 10.0) / 7.0, (cell.h - 28.0) / 6.0);
            for (i, d) in m.grid(self.week_starts).iter().enumerate().filter(|(_, d)| Month::of(**d) == m) {
                let at = RectF { x: cell.x + 5.0 + (i % 7) as f32 * dw, y: cell.y + 24.0 + (i / 7) as f32 * dh, w: dw, h: dh };
                let c = if *d == today {
                    p.circle(at.x + dw / 2.0, at.y + dh / 2.0, dw.min(dh) / 2.0 + 0.5, accent);
                    on_accent(accent)
                } else if holidays::on(*d).is_some() {
                    holidays::COLOUR
                } else {
                    sub
                };
                p.text(&d.day.to_string(), at, &TextStyle { align: Align::Center, ellipsis: false, ..style(8.0, 500, c) });
            }
            self.spot(cell, 12.0, Do::Month(m));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::painter::shot;

    const NOW: i64 = 20_794 * DAY_MIN + 14 * 60;

    fn some() -> DockCalendar {
        DockCalendar::with(Shared::default(), Vec::new())
    }

    fn drawn(c: &mut DockCalendar, name: &str) {
        shot::take(name, SIZE.0 as u32, SIZE.1 as u32, |p| c.draw(p));
    }

    fn middle(c: &DockCalendar, does: &Do) -> (f32, f32) {
        let r = c.spots.iter().find(|s| s.does == *does).expect("is there").rect;
        (r.x + r.w / 2.0, r.y + r.h / 2.0)
    }

    #[test]
    fn a_click_on_a_day_picks_it_and_one_on_a_reminders_cross_removes_it() {
        let mut c = some();
        let tomorrow = Day::from_number(Day::today().number() + 1);
        c.reminders.borrow_mut().add("call mum", tomorrow.number() * DAY_MIN + 600);
        drawn(&mut c, "dock-calendar-click");
        let (x, y) = middle(&c, &Do::Pick(tomorrow));
        assert_eq!(c.click(x, y, HWND::default()), After::Draw);
        assert_eq!(c.picked, tomorrow);
        drawn(&mut c, "dock-calendar-click");
        let (x, y) = middle(&c, &Do::Remove(tomorrow.number() * DAY_MIN + 600, "call mum".into()));
        c.click(x, y, HWND::default());
        assert!(c.reminders.borrow().on(tomorrow).is_empty());
        assert_eq!(c.click(1.0, 1.0, HWND::default()), After::Nothing);
    }

    #[test]
    fn arrows_go_over_the_months_end_and_pages_turn_months() {
        let mut c = some();
        c.go_to(Day { year: 2026, month: 12, day: 31 });
        assert!(c.key(VK_RIGHT));
        assert_eq!((c.picked, c.month), (Day { year: 2027, month: 1, day: 1 }, Month { year: 2027, month: 1 }));
        c.key(VK_UP);
        assert_eq!(c.picked, Day { year: 2026, month: 12, day: 25 });
        c.key(VK_NEXT);
        assert_eq!((c.picked.day, c.month), (25, Month { year: 2027, month: 1 }));
    }

    #[test]
    fn in_the_years_view_the_arrows_turn_years() {
        let mut c = some();
        c.month = Month { year: 2026, month: 5 };
        c.year = true;
        c.turn(1);
        assert_eq!(c.month, Month { year: 2027, month: 5 });
    }

    #[test]
    fn enter_sets_what_was_written_only_with_a_time() {
        let mut c = some();
        c.picked = Day::from_number(20_794);
        c.field.text = "call mum".into();
        assert!(!c.set(NOW));
        c.field.text = "call mum tomorrow 6pm".into();
        assert!(c.set(NOW));
        assert_eq!((c.field.text.as_str(), c.picked.number()), ("", 20_795));
    }

    #[test]
    fn the_wheel_scrolls_the_list_at_the_left_and_the_months_at_the_right() {
        let mut c = some();
        c.most = 100.0;
        let m = c.month;
        assert!(c.wheel(-120, 50.0));
        assert_eq!((c.scroll, c.month), (LIST_STEP, m));
        assert!(!c.wheel(-60, 500.0));
        assert!(c.wheel(-60, 500.0));
        assert_eq!(c.month, m.moved(1));
    }

    #[test]
    #[ignore = "a picture for the README"]
    fn picture_dock_calendar() {
        let mut c = some();
        let today = Day::today().number() * DAY_MIN;
        for (what, day, hour) in [("Çiçekleri sula", 0, 19), ("Annemi ara", 0, 21), ("Dişçi", 3, 10), ("Raporu teslim et", 8, 9), ("Film gecesi", 12, 20)] {
            c.reminders.borrow_mut().add(what, today + day * DAY_MIN + hour * 60);
        }
        c.todos = vec![Todo { text: "Faturayı öde".into(), due: Some(today + DAY_MIN + 720), done: false, added_ms: 0 }];
        drawn(&mut c, "dock-calendar");
        c.year = true;
        drawn(&mut c, "dock-calendar-year");
        c.year = false;
        c.go_to(Day::from_number(Day::today().number() + 3));
        c.slide = None;
        c.field = Field::typed("Sunum yarın 14:30");
        drawn(&mut c, "dock-calendar-write");
    }
}
