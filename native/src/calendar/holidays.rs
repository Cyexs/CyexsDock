//! Türkiye's public holidays. The names stay Turkish: they are names.

use std::sync::atomic::{AtomicBool, Ordering};

use super::dates::Day;
use super::ics::Event;
use crate::config::Rgba;

pub const COLOUR: Rgba = Rgba(0xFF, 0x6B, 0x62, 0xFF);
const DAY_MIN: i64 = 24 * 60;

static SHOWN: AtomicBool = AtomicBool::new(false);

/// `[calendar] holidays`.
pub fn set_shown(on: bool) {
    SHOWN.store(on, Ordering::Relaxed);
}

const FIXED: [(u8, u8, &str); 8] = [
    (1, 1, "Yılbaşı"),
    (4, 23, "Ulusal Egemenlik ve Çocuk Bayramı"),
    (5, 1, "Emek ve Dayanışma Günü"),
    (5, 19, "Atatürk'ü Anma, Gençlik ve Spor Bayramı"),
    (7, 15, "Demokrasi ve Millî Birlik Günü"),
    (8, 30, "Zafer Bayramı"),
    (10, 28, "Cumhuriyet Bayramı Arifesi (yarım gün)"),
    (10, 29, "Cumhuriyet Bayramı"),
];

/// The first days of Ramazan and Kurban Bayramı (year, month, day, month,
/// day), from Diyanet's calendar. shortcut: known until 2030, add the later
/// years then; from 2027 on Diyanet may still move one by a day.
const FEASTS: [(i32, u8, u8, u8, u8); 6] =
    [(2025, 3, 30, 6, 6), (2026, 3, 20, 5, 27), (2027, 3, 9, 5, 16), (2028, 2, 27, 5, 5), (2029, 2, 15, 4, 24), (2030, 2, 5, 4, 14)];

fn name_on(d: Day) -> Option<String> {
    let feast = FEASTS.iter().filter(|f| f.0 == d.year).flat_map(|&(year, rm, rd, km, kd)| {
        [("Ramazan Bayramı", Day { year, month: rm, day: rd }, 3), ("Kurban Bayramı", Day { year, month: km, day: kd }, 4)]
    });
    for (name, first, days) in feast {
        match d.number() - first.number() {
            -1 => return Some(format!("{name} Arifesi (yarım gün)")),
            n if (0..days).contains(&n) => return Some(format!("{name} {}. Gün", n + 1)),
            _ => {}
        }
    }
    FIXED.iter().find(|f| (f.0, f.1) == (d.month, d.day)).map(|f| f.2.to_string())
}

/// Whether `d` is one of the days of Ramazan or Kurban Bayramı.
pub fn feast(d: Day) -> bool {
    name_on(d).is_some_and(|n| n.ends_with(". Gün"))
}

/// The holiday on day `d`, if they are shown.
pub fn on(d: Day) -> Option<Event> {
    if !SHOWN.load(Ordering::Relaxed) {
        return None;
    }
    let start = d.number() * DAY_MIN;
    name_on(d).map(|n| Event { title: n.as_str().into(), start, end: start + DAY_MIN, all_day: true })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feasts_have_their_eve_and_days_and_the_fixed_ones_come_every_year() {
        let on = |year, month, day| name_on(Day { year, month, day });
        assert_eq!(on(2026, 3, 19).as_deref(), Some("Ramazan Bayramı Arifesi (yarım gün)"));
        assert_eq!(on(2026, 3, 22).as_deref(), Some("Ramazan Bayramı 3. Gün"));
        assert_eq!(on(2026, 3, 23), None);
        assert_eq!(on(2026, 5, 30).as_deref(), Some("Kurban Bayramı 4. Gün"));
        assert_eq!(on(2040, 10, 29).as_deref(), Some("Cumhuriyet Bayramı"));
    }

    #[test]
    fn a_feast_that_ends_in_the_next_month_goes_on_there() {
        // 27 February 2028 is a leap year's: the third day is the 29th.
        assert_eq!(name_on(Day { year: 2028, month: 2, day: 29 }).as_deref(), Some("Ramazan Bayramı 3. Gün"));
        assert_eq!(name_on(Day { year: 2028, month: 3, day: 1 }), None);
    }
}
