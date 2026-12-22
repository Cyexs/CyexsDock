//! "call mum 6pm" into what and when (pure). Times are minutes of local time
//! since 1970, as the clock on the wall shows them. Turkish words are understood
//! too ("annemi cuma günü 18'de ara"), whatever language the app shows.

use super::dates::{Day, Month};

pub const DAY_MIN: i64 = 24 * 60;
/// A day without a time means this one (9:00), "tonight" this one (20:00).
const MORNING: i64 = 9 * 60;
const EVENING: i64 = 20 * 60;
/// From this hour on a bare "7" or "at 7" on another day is in the morning.
const DAY_STARTS: u32 = 7;
/// The furthest "in 3 hours", "in 2 weeks" can be.
const MOST_IN: i64 = 100_000;

/// Words that belong to the time after them.
const LINKS: [&str; 8] = ["at", "@", "on", "by", "next", "this", "around", "from"];
const LEADS: [&str; 5] = ["remind me to ", "remind me ", "reminder ", "bana hatırlat ", "hatırlat "];

const WEEKDAYS: [&str; 7] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];
const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];

/// English words that are ordinary ones in Turkish: "çöpü at", "on yumurta".
const ALSO_TURKISH: [&str; 3] = ["at", "on", "in"];

/// Without the Turkish letters' marks, so "yarin" is "yarın" too.
fn plain(s: &str) -> String {
    let letter = |c| match c {
        'ı' => 'i',
        'ş' => 's',
        'ç' => 'c',
        'ğ' => 'g',
        'ö' => 'o',
        'ü' => 'u',
        c => c,
    };
    // A capital İ becomes an i with a dot of its own.
    s.chars().filter(|c| *c != '\u{307}').map(letter).collect()
}

/// The English word for a Turkish one about the time, given `plain`.
fn english(s: &str, next: &str) -> Option<&'static str> {
    let s = s.split(['\'', '’']).next().unwrap_or(s);
    Some(match s {
        "bugun" => "today",
        "yarin" | "yarina" => "tomorrow",
        "pazartesi" | "pazartesiye" => "monday",
        "sali" | "saliya" => "tuesday",
        "carsamba" | "carsambaya" => "wednesday",
        "persembe" | "persembeye" => "thursday",
        "cuma" | "cumaya" => "friday",
        "cumartesi" | "cumartesiye" => "saturday",
        // It is also a market: the short name counts only next to a time.
        "pazar" => if next == "gunu" { "sunday" } else { "sun" },
        "ocak" => "january",
        "subat" => "february",
        "mart" => "march",
        "nisan" => "april",
        "mayis" => "may",
        "haziran" => "june",
        "temmuz" => "july",
        "agustos" => "august",
        "eylul" => "september",
        "ekim" => "october",
        "kasim" => "november",
        "aralik" => "december",
        "oglen" | "ogleyin" => "noon",
        "bu" => "this",
        "gelecek" | "onumuzdeki" => "next",
        _ => return None,
    })
}

/// Why there is no reminder in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    NoTime,
    Past,
}

/// A time as it was written.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Clock {
    minute: i64,
    /// Could be in the morning or in the evening.
    either: bool,
}

/// The words, and which of them are about the time.
struct Words<'a> {
    all: Vec<&'a str>,
    low: Vec<String>,
    /// `low` as `plain`, before it was turned into English.
    tr: Vec<String>,
    used: Vec<bool>,
}

impl<'a> Words<'a> {
    /// `turkish`: it is likely Turkish, so "at" is no English one.
    fn new(text: &'a str, turkish: bool) -> Self {
        let all: Vec<&str> = text.split_whitespace().collect();
        let low: Vec<String> = all.iter().map(|w| w.trim_end_matches([',', ';', '!', '?', '.']).to_lowercase()).collect();
        let tr: Vec<String> = low.iter().map(|w| plain(w)).collect();
        let word = |(i, w): (usize, String)| match english(&tr[i], tr.get(i + 1).map_or("", String::as_str)) {
            Some(e) => e.to_string(),
            None if turkish && ALSO_TURKISH.contains(&w.as_str()) => format!("~{w}"),
            None => w,
        };
        let low = low.into_iter().enumerate().map(word).collect();
        Words { used: vec![false; all.len()], all, low, tr }
    }

    fn at(&self, i: usize) -> &str {
        self.low.get(i).map_or("", String::as_str)
    }

    /// The word as `plain` Turkish; none when it is taken already.
    fn tr(&self, i: usize) -> &str {
        self.tr.get(i).filter(|_| !self.used[i]).map_or("", String::as_str)
    }

    fn before(&self, i: usize) -> &str {
        i.checked_sub(1).map_or("", |b| self.at(b))
    }

    /// Takes `n` words from `i` on, and what leads up to them.
    fn take(&mut self, i: usize, n: usize) {
        self.used[i..i + n].fill(true);
        let mut b = i;
        while b > 0 && !self.used[b - 1] && LINKS.contains(&self.before(b)) {
            b -= 1;
            self.used[b] = true;
        }
    }

    fn rest(&self) -> String {
        let left: Vec<&str> = self.all.iter().zip(&self.used).filter(|(_, u)| !**u).map(|(w, _)| *w).collect();
        left.join(" ")
    }
}

/// "6", "6:30", "6.30" as hour and minute.
fn hour_minute(s: &str) -> Option<(u32, u32)> {
    let digits = |s: &str, most: usize| (!s.is_empty() && s.len() <= most && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten();
    match s.split_once([':', '.']) {
        Some((h, m)) if m.len() == 2 => Some((digits(h, 2)?, digits(m, 2).filter(|m| *m < 60)?)),
        Some(_) => None,
        None => Some((digits(s, 2)?, 0)),
    }
}

/// With "am" or "pm" after it.
fn with_half(s: &str, half: &str) -> Option<Clock> {
    let late = match half {
        "am" | "a.m" => 0,
        "pm" | "p.m" => 12,
        _ => return None,
    };
    let (h, m) = hour_minute(s).filter(|(h, _)| (1..=12).contains(h))?;
    Some(Clock { minute: i64::from((h % 12 + late) * 60 + m), either: false })
}

/// `s` is a time by itself; `led`: after "at", where less will do.
fn clock(s: &str, led: bool) -> Option<Clock> {
    match s {
        "noon" => return Some(Clock { minute: 12 * 60, either: false }),
        "midnight" => return Some(Clock { minute: DAY_MIN, either: false }),
        _ => {}
    }
    if let Some(c) = ["am", "pm", "a.m", "p.m"].iter().find_map(|half| with_half(s.strip_suffix(half)?, half)) {
        return Some(c);
    }
    if !led && !s.contains(':') {
        return None;
    }
    let (h, m) = hour_minute(s).filter(|(h, _)| *h < 24)?;
    Some(Clock { minute: i64::from(h * 60 + m), either: (1..12).contains(&h) && !s.starts_with('0') })
}

/// "18", "18:30" or "18'de", and whether it has that ending: "at".
fn turkish_number(s: &str) -> Option<((u32, u32), bool)> {
    let (n, led) = match s.split_once(['\'', '’']) {
        Some((n, "de" | "da" | "te" | "ta")) => (n, true),
        Some(_) => return None,
        None => (s, false),
    };
    hour_minute(n).filter(|(h, _)| *h < 24).map(|t| (t, led))
}

/// "akşam 8", "sabah 9.30'da", "saat 6'da", "8 buçukta", "gece yarısı"; the
/// last one counts.
fn find_turkish_clock(w: &mut Words) -> Option<(usize, Clock)> {
    for i in (0..w.tr.len()).rev() {
        if w.tr(i) == "gece" && w.tr(i + 1).starts_with("yarisi") {
            w.take(i, 2);
            return Some((i, Clock { minute: DAY_MIN, either: false }));
        }
        let Some(((h, m), led)) = turkish_number(w.tr(i)) else { continue };
        let half = m == 0 && matches!(w.tr(i + 1), "bucuk" | "bucukta");
        let mut from = i;
        let hour_word = i > 0 && w.tr(i - 1) == "saat";
        from -= usize::from(hour_word);
        let part = match (from.checked_sub(1).map_or("", |b| w.tr(b)), from.checked_sub(2).map_or("", |b| w.tr(b))) {
            ("sonra", "ogleden") => {
                from -= 2;
                "aksam"
            }
            (p @ ("sabah" | "aksam" | "gece" | "ogle" | "oglen"), _) => {
                from -= 1;
                p
            }
            _ => "",
        }
        .to_string();
        if part.is_empty() && !half && !led && !hour_word {
            continue;
        }
        let late = match part.as_str() {
            "aksam" | "ogle" | "oglen" => (1..12).contains(&h) && (h < 10 || part == "aksam"),
            "gece" => (6..12).contains(&h),
            _ => false,
        };
        let either = part.is_empty() && (1..12).contains(&h) && !w.tr(i).starts_with('0');
        w.take(from, i + 1 - from + usize::from(half));
        let minute = i64::from((h + if late { 12 } else { 0 }) * 60 + if half { 30 } else { m });
        return Some((from, Clock { minute, either }));
    }
    None
}

/// "10 dakika sonra", "yarım saat sonra", "3 gün sonra": minutes from now.
fn find_turkish_in(w: &mut Words) -> Option<i64> {
    for i in (1..w.tr.len()).filter(|i| w.tr(*i) == "sonra").collect::<Vec<_>>() {
        let last = w.tr(i - 1);
        let (number, unit) = last.split_at(last.find(|c: char| !c.is_ascii_digit()).unwrap_or(last.len()));
        let each = match unit {
            "dk" | "dakika" => 1,
            "sa" | "saat" => 60,
            "gun" => DAY_MIN,
            "hafta" => 7 * DAY_MIN,
            _ => continue,
        };
        let from = if number.is_empty() { i.checked_sub(2) } else { Some(i - 1) };
        let Some(from) = from else { continue };
        let n = match if number.is_empty() { w.tr(from) } else { number } {
            "yarim" if each == 60 => {
                w.take(from, i + 1 - from);
                return Some(30);
            }
            "bir" => 1,
            "iki" => 2,
            "uc" => 3,
            "dort" => 4,
            "bes" => 5,
            "on" => 10,
            n => n.parse().unwrap_or(0),
        };
        if (1..=MOST_IN).contains(&n) {
            w.take(from, i + 1 - from);
            return Some(n * each);
        }
    }
    None
}

/// The time in the words; the last one counts.
fn find_clock(w: &mut Words) -> Option<(usize, Clock)> {
    for i in (0..w.low.len()).rev().filter(|i| !w.used[*i]).collect::<Vec<_>>() {
        if let Some(c) = with_half(w.at(i).trim_start_matches('@'), w.at(i + 1)) {
            w.take(i, 2);
            return Some((i, c));
        }
        if let Some(c) = clock(w.at(i).trim_start_matches('@'), w.at(i).starts_with('@')) {
            w.take(i, 1);
            return Some((i, c));
        }
    }
    // "at 6", unless more follows it ("at 5 Park Street").
    for i in (1..w.low.len()).rev() {
        let ends = i + 1 == w.low.len() || w.used[i + 1];
        if ends && !w.used[i] && matches!(w.before(i), "at" | "@") {
            if let Some(c) = clock(w.at(i), true) {
                w.take(i, 1);
                return Some((i, c));
            }
        }
    }
    None
}

/// "in 10 minutes", "in 2h", "in half an hour", "in 3 days": minutes from now.
fn find_in(w: &mut Words) -> Option<i64> {
    for i in 0..w.low.len().saturating_sub(1) {
        if w.at(i) != "in" {
            continue;
        }
        if w.at(i + 1) == "half" && w.at(i + 2) == "an" && w.at(i + 3) == "hour" {
            w.take(i, 4);
            return Some(30);
        }
        let (number, unit) = w.at(i + 1).split_at(w.at(i + 1).find(|c: char| !c.is_ascii_digit()).unwrap_or(w.at(i + 1).len()));
        let (n, unit, words) = match (number, unit) {
            ("", "a" | "an" | "one") => (1, w.at(i + 2), 3),
            ("", _) => continue,
            (n, "") => (n.parse().unwrap_or(0), w.at(i + 2), 3),
            (n, unit) => (n.parse().unwrap_or(0), unit, 2),
        };
        let each = match unit {
            "m" | "min" | "mins" | "minute" | "minutes" => 1,
            "h" | "hr" | "hrs" | "hour" | "hours" => 60,
            "d" | "day" | "days" => DAY_MIN,
            "week" | "weeks" => 7 * DAY_MIN,
            _ => continue,
        };
        if (1..=MOST_IN).contains(&n) {
            w.take(i, words);
            return Some(n * each);
        }
    }
    None
}

/// The place in `names` of `s`, written out or as its first letters.
fn named(names: &[&str], s: &str) -> Option<usize> {
    names.iter().position(|n| *n == s || (s.len() >= 3 && s.len() <= 4 && n.starts_with(s)))
}

/// 1..=31 out of "12", "12th", "3rd".
fn day_number(s: &str) -> Option<u8> {
    let digits = ["st", "nd", "rd", "th"].iter().find_map(|e| s.strip_suffix(e)).unwrap_or(s);
    digits.parse().ok().filter(|d| digits.len() <= 2 && (1..=31).contains(d))
}

/// The next `day`.`month` that isn't over.
fn next_date(month: u8, day: u8, today: Day) -> Option<Day> {
    let there = |d: &Day| Month::of(Day::from_number(d.number())) == Month::of(*d);
    (0..=8).map(|y| Day { year: today.year + y, month, day }).find(|d| there(d) && *d >= today)
}

/// A day in the words. `time`: where the time was found; short names of
/// weekdays count only next to it ("fri 3pm", not "sun cream").
fn find_day(w: &mut Words, time: Option<usize>, today: Day) -> Option<(Day, bool)> {
    let found = day_in(w, time, today)?;
    let Some(i) = (0..w.tr.len()).rev().find(|i| w.used[*i] && !w.used.get(i + 1).copied().unwrap_or(true) && english(&w.tr[*i], "gunu").is_some()) else { return Some(found) };
    // What Turkish puts after the day: "cuma günü", "yarın akşam".
    let mut next = i + 1;
    if w.tr(next) == "gunu" {
        w.used[next] = true;
        next += 1;
    }
    let evening = matches!(w.tr(next), "aksam" | "aksami" | "gece" | "gecesi");
    if evening || matches!(w.tr(next), "sabah" | "sabahi") {
        w.used[next] = true;
    }
    Some((found.0, found.1 || evening))
}

fn day_in(w: &mut Words, time: Option<usize>, today: Day) -> Option<(Day, bool)> {
    for i in 0..w.low.len() {
        if w.used[i] {
            continue;
        }
        let turkish = match (w.tr(i), w.tr(i + 1)) {
            ("bu", "aksam" | "gece") => Some((0, true, 2)),
            ("obur", "gun") => Some((2, false, 2)),
            // The weekday after it is that of the week to come.
            ("haftaya", _) => Some(match named(&WEEKDAYS, w.at(i + 1)).filter(|_| w.low.len() > i + 1) {
                Some(n) => (7 - i64::from(today.weekday()) + n as i64, false, 2),
                None => (7, false, 1),
            }),
            _ => None,
        };
        if let Some((n, tonight, words)) = turkish {
            w.take(i, words);
            return Some((Day::from_number(today.number() + n), tonight));
        }
        let ahead = match w.at(i) {
            "today" => Some((0, false)),
            "tonight" => Some((0, true)),
            "tomorrow" | "tmrw" | "tmr" => Some((1, false)),
            _ => None,
        };
        if let Some((n, tonight)) = ahead {
            w.take(i, 1);
            return Some((Day::from_number(today.number() + n), tonight));
        }
        let by_time = time.is_some_and(|_| (i > 0 && w.used[i - 1]) || w.used.get(i + 1) == Some(&true));
        let led = matches!(w.before(i), "on" | "next" | "this" | "by");
        if let Some(n) = named(&WEEKDAYS, w.at(i)).filter(|n| WEEKDAYS[*n] == w.at(i) || by_time || led) {
            let on = (n as i64 - i64::from(today.weekday())).rem_euclid(7);
            w.take(i, 1);
            // "Next" and a day is never today.
            return Some((Day::from_number(today.number() + if on == 0 { 7 } else { on }), false));
        }
        for (m, d) in [(i, i + 1), (i + 1, i)] {
            let free = !w.used.get(m).is_none_or(|u| *u) && !w.used.get(d).is_none_or(|u| *u);
            if let (true, Some(month), Some(day)) = (free, named(&MONTHS, w.at(m)), day_number(w.at(d))) {
                let date = next_date(month as u8 + 1, day, today)?;
                w.take(i, 2);
                return Some((date, false));
            }
        }
    }
    None
}

fn capital(s: &str, turkish: bool) -> String {
    let mut c = s.chars();
    match c.next() {
        Some('i') if turkish => std::iter::once('İ').chain(c).collect(),
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// What to say, and when. `picked` is the day on show, for text that names none.
pub fn read(text: &str, picked: Day, now: i64) -> Result<(String, i64), Why> {
    read_as(text, picked, now, crate::i18n::current() == crate::i18n::Lang::Tr)
}

fn read_as(text: &str, picked: Day, now: i64, turkish: bool) -> Result<(String, i64), Why> {
    let low = text.trim_start().to_lowercase();
    let text = LEADS.iter().find(|l| low.starts_with(**l)).and_then(|l| text.trim_start().get(l.len()..)).unwrap_or(text);
    let mut w = Words::new(text, turkish);
    let today = Day::from_number(now.div_euclid(DAY_MIN));
    let ahead = find_in(&mut w).or_else(|| find_turkish_in(&mut w));
    let at = match ahead {
        Some(m) if m % DAY_MIN != 0 => now + m,
        _ => {
            let time = find_turkish_clock(&mut w).or_else(|| find_clock(&mut w));
            let named = match ahead {
                Some(m) => Some((Day::from_number(today.number() + m / DAY_MIN), false)),
                None => find_day(&mut w, time.map(|t| t.0), today),
            };
            when(time.map(|t| t.1), named, picked.max(today), today, now)?
        }
    };
    let what = capital(w.rest().trim_end_matches([',', ';', '-', ' ']), turkish);
    Ok((if what.is_empty() { crate::i18n::tr("Reminder").into() } else { what }, at))
}

fn when(time: Option<Clock>, named: Option<(Day, bool)>, picked: Day, today: Day, now: i64) -> Result<i64, Why> {
    let (day, tonight) = named.unwrap_or((picked, false));
    let start = day.number() * DAY_MIN;
    let Some(t) = time else {
        let at = start + if tonight { EVENING } else { MORNING };
        return if (named.is_some() || day > today) && at > now { Ok(at) } else { Err(Why::NoTime) };
    };
    let half = DAY_MIN / 2;
    let later = |d: i64| d + if t.either && t.minute < i64::from(DAY_STARTS) * 60 { t.minute + half } else { t.minute };
    if t.either && (tonight || day == today) {
        let both = [start + t.minute, start + t.minute + half];
        if let Some(at) = both.into_iter().skip(usize::from(tonight)).find(|at| *at > now) {
            return Ok(at);
        }
    } else if later(start) > now {
        return Ok(later(start));
    }
    // Over for today, and nobody said today: tomorrow.
    if named.is_none() { Ok(later(start + DAY_MIN)) } else { Err(Why::Past) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Monday, 14:05.
    const TODAY: Day = Day { year: 2026, month: 12, day: 7 };

    fn now() -> i64 {
        TODAY.number() * DAY_MIN + 14 * 60 + 5
    }

    /// What, days from today, and the time.
    fn got(text: &str) -> (String, i64, String) {
        on(text, TODAY)
    }

    fn on(text: &str, picked: Day) -> (String, i64, String) {
        let (what, at) = read(text, picked, now()).unwrap_or_else(|e| panic!("{text}: {e:?}"));
        let m = at.rem_euclid(DAY_MIN);
        (what, at.div_euclid(DAY_MIN) - TODAY.number(), format!("{}:{:02}", m / 60, m % 60))
    }

    fn is(what: &str, days: i64, time: &str) -> (String, i64, String) {
        (what.into(), days, time.into())
    }

    #[test]
    fn a_time_anywhere_in_the_words() {
        assert_eq!(got("call mum 6pm"), is("Call mum", 0, "18:00"));
        assert_eq!(got("6:30 pm call mum"), is("Call mum", 0, "18:30"));
        assert_eq!(got("remind me to call Mum at 18:30"), is("Call Mum", 0, "18:30"));
        assert_eq!(got("Take the cake out @5"), is("Take the cake out", 0, "17:00"));
        assert_eq!(got("lunch 12pm"), is("Lunch", 1, "12:00"));
        assert_eq!(got("new year midnight"), is("New year", 1, "0:00"));
        assert_eq!(got("pills, 8.15 p.m."), is("Pills", 0, "20:15"));
        assert_eq!(got("6pm"), is("Reminder", 0, "18:00"));
    }

    #[test]
    fn a_time_that_is_over_means_tomorrow_unless_today_was_said() {
        assert_eq!(got("stretch 9am"), is("Stretch", 1, "9:00"));
        assert_eq!(read("stretch today 9am", TODAY, now()), Err(Why::Past));
    }

    #[test]
    fn without_am_or_pm_the_next_one_is_meant() {
        assert_eq!(got("tea at 3"), is("Tea", 0, "15:00"));
        assert_eq!(got("tea at 1"), is("Tea", 1, "13:00"));
        assert_eq!(got("tea at 2:30"), is("Tea", 0, "14:30"));
        assert_eq!(got("run tomorrow at 8"), is("Run", 1, "8:00"));
        assert_eq!(got("dinner tomorrow at 6"), is("Dinner", 1, "18:00"));
        assert_eq!(got("run tomorrow 06:30"), is("Run", 1, "6:30"));
        assert_eq!(got("film tonight at 9"), is("Film", 0, "21:00"));
    }

    #[test]
    fn days_by_name_and_by_date() {
        assert_eq!(got("dentist tomorrow 10am"), is("Dentist", 1, "10:00"));
        assert_eq!(got("dentist on friday at 10"), is("Dentist", 4, "10:00"));
        assert_eq!(got("meeting fri 3pm"), is("Meeting", 4, "15:00"));
        assert_eq!(got("3pm wed meeting"), is("Meeting", 2, "15:00"));
        assert_eq!(got("bins next monday"), is("Bins", 7, "9:00"));
        assert_eq!(got("Mira's birthday 12 dec"), is("Mira's birthday", 5, "9:00"));
        assert_eq!(got("Mira's birthday Jan 3rd 8pm"), is("Mira's birthday", 27, "20:00"));
        assert_eq!(got("feed the cat tonight"), is("Feed the cat", 0, "20:00"));
        assert_eq!(read("taxes feb 31 9am", TODAY, now()).map(|r| r.1.div_euclid(DAY_MIN) - TODAY.number()), Ok(1));
    }

    #[test]
    fn so_long_from_now() {
        assert_eq!(got("tea in 10 minutes"), is("Tea", 0, "14:15"));
        assert_eq!(got("in 2h call back"), is("Call back", 0, "16:05"));
        assert_eq!(got("walk in half an hour"), is("Walk", 0, "14:35"));
        assert_eq!(got("walk in an hour"), is("Walk", 0, "15:05"));
        assert_eq!(got("renew in 3 days at 5pm"), is("Renew", 3, "17:00"));
        assert_eq!(got("look in the attic 5pm"), is("Look in the attic", 0, "17:00"));
    }

    #[test]
    fn the_picked_day_counts_when_none_is_named() {
        let friday = Day { day: 11, ..TODAY };
        assert_eq!(on("call mum 6pm", friday), is("Call mum", 4, "18:00"));
        assert_eq!(on("call mum", friday), is("Call mum", 4, "9:00"));
        assert_eq!(on("call mum tomorrow 6pm", friday), is("Call mum", 1, "18:00"));
        // A day that is over is no day for a reminder.
        assert_eq!(on("call mum 6pm", Day { day: 1, ..TODAY }), is("Call mum", 0, "18:00"));
    }

    #[test]
    fn ordinary_words_and_numbers_stay_words() {
        assert_eq!(got("buy sun cream 6pm"), is("Buy sun cream", 0, "18:00"));
        assert_eq!(got("pay 6.30 for 2 tickets at 5pm"), is("Pay 6.30 for 2 tickets", 0, "17:00"));
        assert_eq!(got("meet at 5 Park Street 6pm"), is("Meet at 5 Park Street", 0, "18:00"));
        assert_eq!(got("মাকে ফোন 6pm"), is("মাকে ফোন", 0, "18:00"));
    }

    fn in_turkish(text: &str) -> (String, i64, String) {
        let (what, at) = read_as(text, TODAY, now(), true).unwrap_or_else(|e| panic!("{text}: {e:?}"));
        let m = at.rem_euclid(DAY_MIN);
        (what, at.div_euclid(DAY_MIN) - TODAY.number(), format!("{}:{:02}", m / 60, m % 60))
    }

    #[test]
    fn turkish_times() {
        assert_eq!(in_turkish("kirayı öde 18:00"), is("Kirayı öde", 0, "18:00"));
        assert_eq!(in_turkish("annemi 18'de ara"), is("Annemi ara", 0, "18:00"));
        assert_eq!(in_turkish("saat 6'da çay"), is("Çay", 0, "18:00"));
        assert_eq!(in_turkish("akşam 8 film"), is("Film", 0, "20:00"));
        assert_eq!(in_turkish("ilaç sabah 9.30'da"), is("İlaç", 1, "9:30"));
        assert_eq!(in_turkish("toplantı öğleden sonra 3"), is("Toplantı", 0, "15:00"));
        assert_eq!(in_turkish("maç 8 buçukta"), is("Maç", 0, "20:30"));
        assert_eq!(in_turkish("ara gece yarısı"), is("Ara", 1, "0:00"));
    }

    #[test]
    fn turkish_days() {
        assert_eq!(in_turkish("yarın dişçi"), is("Dişçi", 1, "9:00"));
        assert_eq!(in_turkish("Yarin disci 10:00"), is("Disci", 1, "10:00"));
        assert_eq!(in_turkish("kirayı cuma öde"), is("Kirayı öde", 4, "9:00"));
        assert_eq!(in_turkish("cuma günü saat 10'da dişçi"), is("Dişçi", 4, "10:00"));
        assert_eq!(in_turkish("dişçi cuma günü"), is("Dişçi", 4, "9:00"));
        assert_eq!(in_turkish("yarın akşam 8'de yemek"), is("Yemek", 1, "20:00"));
        assert_eq!(in_turkish("yarın akşam sinema"), is("Sinema", 1, "20:00"));
        assert_eq!(in_turkish("bu akşam kediyi besle"), is("Kediyi besle", 0, "20:00"));
        assert_eq!(in_turkish("öbür gün spor"), is("Spor", 2, "9:00"));
        assert_eq!(in_turkish("haftaya salı kargo"), is("Kargo", 8, "9:00"));
        assert_eq!(in_turkish("haftaya kargo"), is("Kargo", 7, "9:00"));
        assert_eq!(in_turkish("Mira'nın doğum günü 12 aralık"), is("Mira'nın doğum günü", 5, "9:00"));
        assert_eq!(in_turkish("sınav 3 Ocak'ta 14:00"), is("Sınav", 27, "14:00"));
        assert_eq!(in_turkish("PAZAR GÜNÜ yürüyüş"), is("Yürüyüş", 6, "9:00"));
    }

    #[test]
    fn so_long_from_now_in_turkish() {
        assert_eq!(in_turkish("10 dakika sonra çay"), is("Çay", 0, "14:15"));
        assert_eq!(in_turkish("yarım saat sonra yürü"), is("Yürü", 0, "14:35"));
        assert_eq!(in_turkish("iki saat sonra ara"), is("Ara", 0, "16:05"));
        assert_eq!(in_turkish("3 gün sonra 17:00 yenile"), is("Yenile", 3, "17:00"));
        assert_eq!(in_turkish("10dk sonra fırın"), is("Fırın", 0, "14:15"));
    }

    #[test]
    fn ordinary_turkish_words_stay_words() {
        assert_eq!(in_turkish("çöpü at 18:00"), is("Çöpü at", 0, "18:00"));
        assert_eq!(in_turkish("on yumurta al 18:00"), is("On yumurta al", 0, "18:00"));
        assert_eq!(in_turkish("pazardan elma al 18:00"), is("Pazardan elma al", 0, "18:00"));
        assert_eq!(in_turkish("akşam yemeği hazırla 17:00"), is("Akşam yemeği hazırla", 0, "17:00"));
        for t in ["annemi ara", "pazar arabası al", "akşam yemeği", "2 saat al", "sonra bak"] {
            assert_eq!(read_as(t, TODAY, now(), true), Err(Why::NoTime), "{t}");
        }
        // Without a Turkish app, "at" stays English and Turkish days still work.
        assert_eq!(got("dişçi yarın at 10"), is("Dişçi", 1, "10:00"));
    }

    #[test]
    fn without_a_time_there_is_none() {
        for t in ["", "call mum", "call mum today", "call 12 people", "at", "in", "25:00", "13pm", "in 0 minutes", "ß 6", "@"] {
            assert_eq!(read(t, TODAY, now()), Err(Why::NoTime), "{t}");
        }
    }
}
