//! Prayer times as Türkiye's Diyanet gives them, from Aladhan (free, no
//! account). A month is fetched at once and kept, so they are there offline.

pub mod panel;

use chrono::{Datelike, NaiveDate, NaiveDateTime, Timelike};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::events::{AppEvent, EventSender};
use crate::log;
use crate::net::Net;
use crate::widgets::weather::{Trouble, find_place};

/// In the day's order, with the names the service uses.
const FIELDS: [&str; 6] = ["Fajr", "Sunrise", "Dhuhr", "Asr", "Maghrib", "Isha"];
/// Not a prayer: nobody is called at it.
pub const SUNRISE: usize = 1;
pub const MAGHRIB: usize = 4;
/// Diyanet İşleri Başkanlığı.
const METHOD: u32 = 13;

/// The name of the `i`th time, in English: `tr` where it is shown.
pub fn name(i: usize) -> &'static str {
    [k!("Fajr"), k!("Sunrise"), k!("Dhuhr"), k!("Asr"), k!("Maghrib"), k!("Isha")][i]
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Day {
    /// "2026-12-22": sorts as the days do.
    pub date: String,
    /// Minutes of the day, as in `FIELDS`.
    pub at: [u32; 6],
}

pub fn date_text(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

/// What is kept between two starts.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Times {
    /// The place as the user typed it, and as the service spells it.
    pub asked: String,
    pub place: String,
    pub days: Vec<Day>,
}

/// The next time to come.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Next {
    pub which: usize,
    /// Minute of its day.
    pub at: u32,
    /// Seconds until then.
    pub left: i64,
}

impl Times {
    pub fn day(&self, d: NaiveDate) -> Option<&Day> {
        let text = date_text(d);
        self.days.iter().find(|x| x.date == text)
    }

    pub fn next(&self, now: NaiveDateTime) -> Option<Next> {
        let second = i64::from(now.num_seconds_from_midnight());
        let coming = |d: &Day, ahead: i64| {
            let left = |m: u32| i64::from(m) * 60 + ahead * 86_400 - second;
            (0..6).find(|&i| left(d.at[i]) > 0).map(|i| Next { which: i, at: d.at[i], left: left(d.at[i]) })
        };
        let today = self.day(now.date()).and_then(|d| coming(d, 0));
        today.or_else(|| self.day(now.date().succ_opt()?).and_then(|d| coming(d, 1)))
    }

    /// The month to fetch so that today and tomorrow are known.
    pub fn missing(&self, today: NaiveDate) -> Option<(i32, u32)> {
        let both = [Some(today), today.succ_opt()];
        both.into_iter().flatten().find(|d| self.day(*d).is_none()).map(|d| (d.year(), d.month()))
    }

    /// Adds a fetched month and forgets the days that are over.
    fn add(&mut self, new: Times, today: NaiveDate) {
        if new.asked != self.asked {
            self.days.clear();
        }
        let first = date_text(today);
        let mut days: Vec<Day> = self.days.drain(..).filter(|d| new.days.iter().all(|n| n.date != d.date)).collect();
        days.extend(new.days.iter().cloned());
        days.retain(|d| d.date >= first);
        days.sort_by(|a, b| a.date.cmp(&b.date));
        *self = Times { days, ..new };
    }
}

/// "17:44 (+03)"
fn parse_minute(s: &str) -> Option<u32> {
    let (h, m) = s.split_whitespace().next()?.split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

fn parse_month(v: &Value) -> Option<Vec<Day>> {
    let day = |d: &Value| {
        let date = NaiveDate::parse_from_str(d.pointer("/date/gregorian/date")?.as_str()?, "%d-%m-%Y").ok()?;
        let mut at = [0; 6];
        for (to, key) in at.iter_mut().zip(FIELDS) {
            *to = parse_minute(d.get("timings")?.get(key)?.as_str()?)?;
        }
        Some(Day { date: date_text(date), at })
    };
    let days: Vec<Day> = v.get("data")?.as_array()?.iter().map(day).collect::<Option<_>>()?;
    (!days.is_empty()).then_some(days)
}

fn look_up(asked: &str, (year, month): (i32, u32)) -> windows::core::Result<Result<Times, Trouble>> {
    let net = Net::new()?;
    let place = match find_place(&net, asked)? {
        Ok(p) => p,
        Err(t) => return Ok(Err(t)),
    };
    let (lat, lon) = place.at;
    let url = format!("https://api.aladhan.com/v1/calendar/{year}/{month}?latitude={lat:.2}&longitude={lon:.2}&method={METHOD}");
    let days = net.json(&url)?.and_then(|v| parse_month(&v));
    Ok(days.map(|days| Times { asked: asked.to_string(), place: place.name, days }).ok_or(Trouble::Offline))
}

/// Asks in the background; `AppEvent::Prayer` brings the answer.
pub fn fetch(asked: String, month: (i32, u32), tx: EventSender) {
    crate::net::spawn("prayer", move || {
        let answer = look_up(&asked, month).unwrap_or_else(|e| {
            log::debug(&format!("prayer times failed: {:#010x}", e.code().0));
            Err(Trouble::Offline)
        });
        tx.send(AppEvent::Prayer { asked, answer });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, d).unwrap()
    }

    fn times() -> Times {
        let day = |d: u32| Day { date: date_text(date(12, d)), at: [392 + d, 482, 778, 922, 1064, 1149] };
        Times { asked: "istanbul".into(), place: "İstanbul".into(), days: vec![day(22), day(23)] }
    }

    #[test]
    fn reads_a_month_and_refuses_half_a_day() {
        let day = r#"{"timings":{"Fajr":"06:32 (+03)","Sunrise":"08:02 (+03)","Dhuhr":"12:58 (+03)","Asr":"15:22 (+03)","Maghrib":"17:44 (+03)","Isha":"19:09 (+03)"},"date":{"gregorian":{"date":"01-12-2026"}}}"#;
        let month = |s: &str| parse_month(&serde_json::from_str(&format!("{{\"data\":[{s}]}}")).unwrap());
        assert_eq!(month(day), Some(vec![Day { date: "2026-12-01".into(), at: [392, 482, 778, 922, 1064, 1149] }]));
        assert_eq!(month(&day.replace("15:22", "late")), None);
        assert_eq!(month(""), None);
    }

    #[test]
    fn the_next_time_goes_over_midnight() {
        let t = times();
        let at = |d, h, m, s| t.next(date(12, d).and_hms_opt(h, m, s).unwrap());
        assert_eq!(at(22, 17, 0, 0), Some(Next { which: MAGHRIB, at: 1064, left: 44 * 60 }));
        // At its own second it has come: the one after is next.
        assert_eq!(at(22, 17, 44, 0).unwrap().which, 5);
        assert_eq!(at(22, 23, 0, 0), Some(Next { which: 0, at: 415, left: 3600 + 415 * 60 }));
        assert_eq!(at(23, 23, 0, 0), None);
    }

    #[test]
    fn tomorrow_is_fetched_before_the_month_ends() {
        let mut t = times();
        assert_eq!(t.missing(date(12, 22)), None);
        assert_eq!(t.missing(date(12, 23)), Some((2026, 12)));
        t.days.push(Day { date: "2026-12-31".into(), at: [0; 6] });
        assert_eq!(t.missing(date(12, 31)), Some((2027, 1)));
        assert_eq!(Times::default().missing(date(12, 5)), Some((2026, 12)));
    }

    #[test]
    fn a_new_month_joins_the_old_one_and_another_town_replaces_it() {
        let mut t = times();
        let new = Times { days: vec![Day { date: "2027-01-01".into(), at: [1; 6] }], ..times() };
        t.add(new.clone(), date(12, 23));
        assert_eq!(t.days.iter().map(|d| d.date.as_str()).collect::<Vec<_>>(), ["2026-12-23", "2027-01-01"]);
        t.add(Times { asked: "ankara".into(), ..new }, date(12, 23));
        assert_eq!(t.days.len(), 1);
    }
}
