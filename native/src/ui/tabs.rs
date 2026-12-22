//! The row of panel tabs at the top of the expanded island.

use crate::i18n::tr;
use crate::layout::RectF;
use crate::panels::PanelId;
use crate::ui::hit::{Action, HitRegion};
use crate::config::Rgba;
use crate::ui::painter::{Align, Painter, TextStyle};

pub const TAB_ROW_HEIGHT: f32 = 40.0;
const TAB_SIZE: f32 = 32.0;
/// The room between a tab's content and the island's sides and bottom.
const PANEL_INSET: f32 = 16.0;
const TAB_GAP: f32 = 4.0;
/// The corners of the light around a tab's icon.
const TAB_LIGHT_R: f32 = 9.0;
/// The open tab is a pill with its name in it.
const PILL_H: f32 = 28.0;
const PILL_FILL: u8 = 0x30;
const NAME_SIZE: f32 = 12.5;
/// The most a name may take, with the space after it.
const NAME_ROOM: f32 = 104.0;
const NAME_PAD: f32 = 12.0;
/// Closer together than this, the name is left out.
const STEP_MIN: f32 = 23.0;

/// Kept free on both sides of the tabs: an arrow to update with fits there.
const SIDE: f32 = 44.0;

const UPDATE_W: f32 = 64.0;
const ARROW_W: f32 = 24.0;
const INK: Rgba = Rgba(0x10, 0x10, 0x12, 0xFF);

/// Where `tabs` tabs go: the first one's left edge (with the longest name),
/// how far it is from one to the next, and the room for the open one's name.
/// Many move closer together.
fn row(full: RectF, tabs: usize) -> (f32, f32, f32) {
    let n = tabs.max(1) as f32;
    let free = full.w - 2.0 * SIDE;
    let named = (free - NAME_ROOM) / n;
    let (step, room) = if named >= STEP_MIN { (named, NAME_ROOM) } else { (free / n, 0.0) };
    let step = step.min(TAB_SIZE + TAB_GAP);
    (full.x + (full.w - n * step - room) / 2.0, step, room)
}

/// Each tab's left edge from the row's own, and its width. A tab is as much
/// wider for its name as the marker is on it, so names unfold as it passes.
fn cells(step: f32, names: &[f32], slot: f32) -> Vec<(f32, f32)> {
    let mut x = 0.0;
    let cell = |(i, name): (usize, &f32)| {
        let w = step + name * (1.0 - (slot - i as f32).abs()).max(0.0);
        x += w;
        (x - w, w)
    };
    names.iter().enumerate().map(cell).collect()
}

/// The marker's left edge and width at `slot`, between the two tabs it is on.
fn pill(cells: &[(f32, f32)], step: f32, slot: f32) -> (f32, f32) {
    let i = (slot.max(0.0) as usize).min(cells.len() - 1);
    let next = cells.get(i + 1).unwrap_or(&cells[i]);
    let f = slot - i as f32;
    (cells[i].0 + (next.0 - cells[i].0) * f, cells[i].1 + if f > 0.0 { next.1 - step } else { 0.0 })
}

/// The update button's place right of `tabs` tabs: a word, or only an arrow
/// where there is little room.
fn update_place(full: RectF, tabs: usize, word_w: f32) -> RectF {
    let free = row(full, tabs).0 - full.x - 14.0;
    let wide = word_w.max(UPDATE_W);
    let w = if free >= wide + 4.0 { wide } else { ARROW_W };
    RectF { x: full.x + full.w - 14.0 - w, y: full.y + 11.0, w, h: 24.0 }
}

/// A new version can be put in place.
pub fn draw_update(p: &mut Painter, full: RectF, tabs: usize, hits: &mut Vec<HitRegion>) {
    let st = TextStyle { size: 11.5, weight: 700, color: INK, align: Align::Center, ..TextStyle::default() };
    let word = tr("Update");
    let r = update_place(full, tabs, p.text_width(word, &st).ceil() + 20.0);
    let accent = p.theme.accent;
    p.round_rect(r, r.h / 2.0, accent);
    if r.w < UPDATE_W {
        p.icon('\u{E896}', r, 11.0, INK);
    } else {
        p.text(word, r, &st);
    }
    hits.push(HitRegion { rect: r, action: Action::Update, drag: false });
}

const SLIDE_MS: u64 = 180;

/// Position in tab slots, so the marker follows the row at any width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marker {
    slot: f32,
    stretch: f32,
}

impl Marker {
    fn resting(index: usize) -> Self {
        Self { slot: index as f32, stretch: 0.0 }
    }
}

#[derive(Default)]
pub struct TabSlide {
    slide: Option<(Marker, usize, u64)>,
}

impl TabSlide {
    pub fn start(&mut self, old: usize, new: usize, now: u64) {
        // A second wheel step can arrive before the first one finishes.
        let from = self.frame(now).unwrap_or_else(|| Marker::resting(old));
        self.slide = Some((from, new, now));
    }

    pub fn frame(&mut self, now: u64) -> Option<Marker> {
        let (from, to, start) = self.slide?;
        let elapsed = now.saturating_sub(start);
        if elapsed >= SLIDE_MS {
            self.slide = None;
            return None;
        }
        let t = elapsed as f32 / SLIDE_MS as f32;
        let ease = t * t * (3.0 - 2.0 * t);
        let slot = from.slot + (to as f32 - from.slot) * ease;
        let stretch = (4.0 * t * (1.0 - t)).max(from.stretch * (1.0 - ease));
        Some(Marker { slot, stretch })
    }

    pub fn running(&self) -> bool {
        self.slide.is_some()
    }
}

/// Draws the tabs centred in the top row, the active one with its name in a
/// pill, and returns the remaining area.
pub fn draw_tabs(p: &mut Painter, full: RectF, order: &[PanelId], active: PanelId, marker: Option<Marker>, hits: &mut Vec<HitRegion>) -> RectF {
    let (_, step, room) = row(full, order.len());
    let theme = p.theme.clone();
    let accent = theme.accent;
    let st = TextStyle { size: NAME_SIZE, weight: 600, color: theme.text, ..TextStyle::default() };
    let names: Vec<f32> = order.iter().map(|id| if room > 0.0 { (p.text_width(tr(id.title()), &st).ceil() + NAME_PAD).min(room) } else { 0.0 }).collect();
    let at = order.iter().position(|id| *id == active).unwrap_or(0);
    let slot = marker.map_or(at as f32, |m| m.slot).clamp(0.0, order.len().saturating_sub(1) as f32);
    let cells = cells(step, &names, slot);
    let Some(last) = cells.last() else { return content(full) };
    let left = full.x + (full.w - last.0 - last.1) / 2.0;
    let y = full.y + (TAB_ROW_HEIGHT - TAB_SIZE) / 2.0 + 4.0;
    let (px, pw) = pill(&cells, step, slot);
    let mark = RectF { x: left + px - 2.0, y: y + (TAB_SIZE - PILL_H) / 2.0, w: pw + 4.0, h: PILL_H };
    p.round_rect(mark, PILL_H / 2.0, Rgba(accent.0, accent.1, accent.2, PILL_FILL));
    for (&id, (&(x, w), name)) in order.iter().zip(cells.iter().zip(&names)) {
        let r = RectF { x: left + x, y, w, h: TAB_SIZE };
        let icon = RectF { w: step, ..r };
        p.icon(id.glyph(), icon, 15.0, if id == active { accent } else { theme.subtext });
        p.light_as(RectF { x: icon.x + 1.0, y: r.y + 2.0, w: icon.w - 2.0, h: r.h - 4.0 }, TAB_LIGHT_R);
        if w > step + 1.0 {
            // While the pill passes, a name fades in as it unfolds.
            let shown = ((w - step) / name).clamp(0.0, 1.0);
            let color = Rgba(theme.text.0, theme.text.1, theme.text.2, (f32::from(theme.text.3) * shown * shown) as u8);
            p.push_clip(RectF { x: r.x + step, w: w - step, ..r });
            p.text(tr(id.title()), RectF { x: r.x + step, y: r.y, w: name - NAME_PAD + 2.0, h: r.h }, &TextStyle { color, ..st });
            p.pop_clip();
        }
        hits.push(HitRegion { rect: r, action: Action::SelectTab(id), drag: false });
    }
    content(full)
}

/// What the tabs leave free.
fn content(full: RectF) -> RectF {
    // The same room at the sides and below (#22).
    RectF { x: full.x + PANEL_INSET, y: full.y + TAB_ROW_HEIGHT + 6.0, w: full.w - 2.0 * PANEL_INSET, h: full.h - TAB_ROW_HEIGHT - 6.0 - PANEL_INSET }
}

/// One wheel notch (Windows' WHEEL_DELTA).
const NOTCH: i32 = 120;

/// Turns wheel and touchpad steps into tab moves: one tab per notch, so a
/// swipe goes as far as the fingers do.
#[derive(Default)]
pub struct TabWheel {
    acc: i32,
}

impl TabWheel {
    /// Adds `delta` (positive: towards the next tab); returns how many tabs
    /// to move.
    pub fn turn(&mut self, delta: i32) -> i32 {
        // Turning back drops what was left of the other way.
        if delta.signum() == -self.acc.signum() {
            self.acc = 0;
        }
        self.acc += delta;
        let steps = self.acc / NOTCH;
        self.acc -= steps * NOTCH;
        steps
    }
}

/// The tab `step` away from `active` among `count`, stopping at the ends.
pub fn step_tab(active: usize, count: usize, step: i32) -> usize {
    (active as i64 + step as i64).clamp(0, count.saturating_sub(1) as i64) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_marker_stretches_then_returns_to_rest() {
        let mut slide = TabSlide::default();
        slide.start(1, 5, 100);
        assert_eq!(slide.frame(100), Some(Marker::resting(1)));
        assert_eq!(slide.frame(100 + SLIDE_MS / 2), Some(Marker { slot: 3.0, stretch: 1.0 }));
        assert_eq!(slide.frame(100 + SLIDE_MS), None);
        assert!(!slide.running());
    }

    #[test]
    fn a_quick_reversal_starts_where_the_marker_is() {
        let mut slide = TabSlide::default();
        slide.start(0, 4, 0);
        let now = SLIDE_MS / 2;
        let before = slide.frame(now);
        slide.start(4, 0, now);
        assert_eq!(slide.frame(now), before);
        assert_eq!(slide.frame(now + SLIDE_MS / 2).unwrap().slot, 1.0);
    }

    #[test]
    fn the_update_button_stays_clear_of_the_tabs() {
        let full = |w| RectF { x: 0.0, y: 0.0, w, h: 260.0 };
        for (w, n) in [(560.0, 14), (520.0, 14), (800.0, 14), (520.0, 6), (520.0, 1)] {
            let (x, step, room) = row(full(w), n);
            let r = update_place(full(w), n, UPDATE_W);
            assert!(r.x >= x + n as f32 * step + room && r.x + r.w <= w, "{w} {n}");
        }
        assert_eq!(update_place(full(560.0), 6, UPDATE_W).w, UPDATE_W);
    }

    #[test]
    fn many_tabs_move_together_and_few_dont_spread() {
        let full = RectF { x: 10.0, y: 0.0, w: 520.0, h: 260.0 };
        let (x, step, room) = row(full, 14);
        assert!(step >= STEP_MIN && step < TAB_SIZE && x >= 10.0 + SIDE && room > 0.0);
        assert_eq!(row(full, 4).1, TAB_SIZE + TAB_GAP);
        // Too many for a name: the icons keep their distance.
        assert_eq!(row(full, 16).2, 0.0);
    }

    #[test]
    fn the_pill_fits_its_tab_and_slides_without_a_jump() {
        let names = [40.0, 60.0, 20.0];
        let at = |slot| pill(&cells(30.0, &names, slot), 30.0, slot);
        assert_eq!(at(0.0), (0.0, 70.0));
        assert_eq!(at(1.0), (30.0, 90.0));
        assert_eq!(at(2.0), (60.0, 50.0));
        for i in 0..200 {
            let (a, b) = (at(i as f32 / 100.0), at((i + 1) as f32 / 100.0));
            assert!((a.0 - b.0).abs() < 2.0 && (a.1 - b.1).abs() < 2.0, "{i}: {a:?} {b:?}");
        }
    }

    #[test]
    fn one_wheel_notch_moves_one_tab_and_stops_at_the_ends() {
        let mut w = TabWheel::default();
        assert_eq!(w.turn(120), 1);
        assert_eq!(step_tab(0, 5, 1), 1);
        assert_eq!(step_tab(4, 5, 1), 4);
        assert_eq!(step_tab(0, 5, -1), 0);
        assert_eq!(step_tab(3, 5, -1), 2);
    }

    #[test]
    fn a_touchpad_swipe_moves_as_far_as_the_fingers_go() {
        let mut w = TabWheel::default();
        // 750 in small steps: six tabs, as six wheel notches would.
        let moved: i32 = (0..30).map(|_| w.turn(-25)).sum();
        assert_eq!(moved, -6);
        // Turning back starts afresh, without the rest of the last swipe.
        let back: i32 = (0..10).map(|_| w.turn(25)).sum();
        assert_eq!(back, 2);
    }

    #[test]
    fn a_fast_wheel_spin_moves_one_tab_per_notch() {
        let mut w = TabWheel::default();
        let moved: i32 = (0..5).map(|_| w.turn(120)).sum();
        assert_eq!(moved, 5);
        // Windows may join a fast spin's notches into one message.
        assert_eq!(w.turn(360), 3);
        assert_eq!(w.turn(-120), -1);
        // A wheel notch right after a touchpad swipe still counts.
        let mut w = TabWheel::default();
        let _: i32 = (0..8).map(|_| w.turn(25)).sum();
        assert_eq!(w.turn(120), 1);
    }

    #[test]
    fn a_small_nudge_moves_no_tab() {
        let mut w = TabWheel::default();
        assert_eq!(w.turn(40) + w.turn(40), 0);
    }
}
