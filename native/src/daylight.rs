//! The "Daylight" theme: the island's glass and accent follow the light
//! outside, from dawn over noon and dusk into the night. And the small arc
//! that shows where the sun is.

use std::f32::consts::PI;
use std::sync::Mutex;

use chrono::Timelike;
use windows::Foundation::Numerics::Vector2;

use crate::config::{Rgba, Theme};
use crate::layout::RectF;
use crate::ui::painter::Painter;

pub const NAME: &str = "daylight";
const DAY: u32 = 24 * 60;
/// How often the colours are looked at again: they move too slowly to see.
const SLOT: u32 = 10;

/// Today's sunrise and sunset: the usual ones until the Prayer tab knows the
/// place's own.
static SUN: Mutex<(u32, u32)> = Mutex::new((6 * 60 + 30, 18 * 60 + 30));

pub fn set_sun(rise: u32, set: u32) {
    if rise < set {
        *SUN.lock().unwrap_or_else(|e| e.into_inner()) = (rise, set);
    }
}

type Rgb = (u8, u8, u8);

/// Minute of the day, the glass, the accent. The last one leads to the first.
const LIGHT: [(u32, Rgb, Rgb); 9] = [
    (0, (0x10, 0x14, 0x2A), (0xA3, 0xB1, 0xFF)),
    (5 * 60, (0x16, 0x16, 0x30), (0xB4, 0xAE, 0xFF)),
    (6 * 60 + 45, (0x2C, 0x1C, 0x2A), (0xFF, 0xB0, 0x9C)),
    (9 * 60, (0x16, 0x26, 0x36), (0x8F, 0xD0, 0xFF)),
    (13 * 60, (0x12, 0x2A, 0x38), (0x86, 0xDD, 0xF5)),
    // Over cream: straight from blue to gold leads through mud.
    (15 * 60, (0x20, 0x27, 0x2A), (0xF3, 0xE7, 0xC8)),
    (16 * 60 + 30, (0x2E, 0x22, 0x18), (0xFF, 0xC9, 0x7A)),
    (18 * 60 + 45, (0x30, 0x18, 0x26), (0xFF, 0x9C, 0x8F)),
    (21 * 60, (0x18, 0x15, 0x30), (0xBB, 0xA8, 0xFF)),
];

fn mixed(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let m = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

pub fn theme_at(minute: u32) -> Theme {
    let now = minute % DAY;
    let i = LIGHT.iter().rposition(|l| l.0 <= now).unwrap_or(0);
    let (from, to) = (LIGHT[i], LIGHT[(i + 1) % LIGHT.len()]);
    let end = if to.0 > from.0 { to.0 } else { DAY };
    let t = (now - from.0) as f32 / (end - from.0) as f32;
    let (tint, accent) = (mixed(from.1, to.1, t), mixed(from.2, to.2, t));
    Theme { tint: Rgba(tint.0, tint.1, tint.2, 0xB8), accent: Rgba(accent.0, accent.1, accent.2, 0xFF), ..Theme::default() }
}

pub fn minute_now() -> u32 {
    let t = chrono::Local::now();
    t.hour() * 60 + t.minute()
}

/// Changes whenever the theme should be built again.
pub fn slot_now() -> u32 {
    minute_now() / SLOT
}

pub fn theme_now() -> Theme {
    theme_at(slot_now() * SLOT)
}

/// How far the sun (by night the moon) is on its way: 0 rising, 1 setting;
/// and whether it is day.
pub fn way(minute: u32, (rise, set): (u32, u32)) -> (f32, bool) {
    if (rise..set).contains(&minute) {
        return ((minute - rise) as f32 / (set - rise) as f32, true);
    }
    let night = DAY - (set - rise);
    (((minute + DAY - set) % DAY) as f32 / night as f32, false)
}

/// A point of the arc in `r`, `t` from its left end (0) to its right (1).
pub fn arc_point(r: RectF, t: f32) -> Vector2 {
    let a = PI * (1.0 - t);
    Vector2 { x: r.x + r.w / 2.0 + a.cos() * r.w / 2.0, y: r.y + r.h - a.sin() * r.h }
}

/// The part of the arc from `from` to `to`.
pub fn draw_arc(p: &mut Painter, r: RectF, (from, to): (f32, f32), width: f32, c: Rgba) {
    const STEPS: usize = 40;
    let pts: Vec<Vector2> = (0..=STEPS).map(|i| arc_point(r, from + (to - from) * i as f32 / STEPS as f32)).collect();
    p.stroke(&pts, width, c);
}

/// The sun as a disc, the moon as a crescent, `r` big at `at`.
pub fn draw_light(p: &mut Painter, at: Vector2, r: f32, day: bool, c: Rgba) {
    if day {
        return p.circle(at.x, at.y, r, c);
    }
    p.fill_polygon(&crescent(at, r), c);
}

/// The outline of a waxing moon: the disc's rim, and back along a second
/// circle that cuts into it from the upper right.
fn crescent(at: Vector2, r: f32) -> Vec<Vector2> {
    const STEPS: usize = 24;
    /// Where the tips are, seen from the disc's middle; and the cut's circle.
    const TIP: f32 = 1.0;
    const CUT: f32 = 0.86;
    let (cut_r, cut_d) = (CUT * r, (TIP.cos() + (CUT * CUT - TIP.sin().powi(2)).max(0.0).sqrt()) * r);
    let turn = |x: f32, y: f32| {
        let (s, c) = (-PI / 4.0).sin_cos();
        Vector2 { x: at.x + x * c - y * s, y: at.y + x * s + y * c }
    };
    let rim = (0..=STEPS).map(|i| {
        let a = TIP + (2.0 * PI - 2.0 * TIP) * i as f32 / STEPS as f32;
        turn(a.cos() * r, a.sin() * r)
    });
    let half = (TIP.sin() * r / cut_r).asin();
    let back = (0..=STEPS).map(|i| {
        let a = PI + half - 2.0 * half * i as f32 / STEPS as f32;
        turn(cut_d + a.cos() * cut_r, a.sin() * cut_r)
    });
    rim.chain(back).collect()
}

/// The closed island's small sky: the way, and the sun or moon on it.
pub fn draw_small(p: &mut Painter, r: RectF, minute: u32) {
    let (c, text) = (p.theme.accent, p.theme.text);
    let sun = *SUN.lock().unwrap_or_else(|e| e.into_inner());
    let (t, day) = way(minute, sun);
    draw_arc(p, r, (0.0, 1.0), r.w * 0.075, Rgba(text.0, text.1, text.2, 0x48));
    let at = arc_point(r, t);
    p.glow(at.x, at.y, r.w * 0.42, Rgba(c.0, c.1, c.2, 0x70));
    draw_light(p, at, r.w * if day { 0.17 } else { 0.2 }, day, c);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_light_changes_without_jumps_also_at_midnight() {
        let far = |a: u8, b: u8| a.abs_diff(b);
        for m in 0..DAY {
            let (a, b) = (theme_at(m), theme_at(m + 1));
            for (x, y) in [(a.accent, b.accent), (a.tint, b.tint)] {
                assert!(far(x.0, y.0) <= 3 && far(x.1, y.1) <= 3 && far(x.2, y.2) <= 3, "minute {m}");
            }
        }
    }

    #[test]
    fn the_accent_is_readable_on_the_glass_all_day() {
        let light = |c: Rgba| 0.2126 * f32::from(c.0) + 0.7152 * f32::from(c.1) + 0.0722 * f32::from(c.2);
        for m in 0..DAY {
            let t = theme_at(m);
            assert!(light(t.accent) - light(t.tint) > 110.0, "minute {m}");
        }
    }

    #[test]
    fn the_moon_closes_and_stays_in_its_disc() {
        let at = Vector2 { x: 10.0, y: 10.0 };
        let m = crescent(at, 8.0);
        assert!(m.iter().all(|p| (p.x - at.x).hypot(p.y - at.y) <= 8.01));
        let (first, last) = (m[0], m[m.len() - 1]);
        assert!((first.x - last.x).hypot(first.y - last.y) < 0.1, "{first:?} {last:?}");
    }

    #[test]
    fn the_sun_goes_from_rise_to_set_and_the_moon_back_again() {
        let sun = (360, 1080);
        assert_eq!(way(360, sun), (0.0, true));
        assert_eq!(way(720, sun), (0.5, true));
        assert_eq!(way(1080, sun), (0.0, false));
        assert_eq!(way(0, sun), (0.5, false));
        assert!(way(359, sun).0 > 0.99 && !way(359, sun).1);
    }
}
