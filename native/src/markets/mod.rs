//! What currencies and gold cost in Turkish lira, from finans.truncgil.com
//! (free, no account). Asked only while the tab is opened.

pub mod panel;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::events::{AppEvent, EventSender};
use crate::log;
use crate::net::Net;

const URL: &str = "https://finans.truncgil.com/v3/today.json";

/// What is shown: the service's key, the sign in its circle, and its name in
/// English (`tr` where it is shown).
pub const SHOWN: [(&str, &str, &str); 8] = [
    ("USD", "$", k!("US dollar")),
    ("EUR", "€", k!("Euro")),
    ("GBP", "£", k!("Pound sterling")),
    ("gumus", "Ag", k!("Silver (gram)")),
    ("gram-altin", "gr", k!("Gold (gram)")),
    ("ceyrek-altin", "¼", k!("Quarter gold coin")),
    ("yarim-altin", "½", k!("Half gold coin")),
    ("cumhuriyet-altini", "C", k!("Republic gold coin")),
];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Quote {
    /// What one costs, in lira.
    pub price: f64,
    /// Percent since yesterday.
    pub change: f64,
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Quotes {
    /// In the order of `SHOWN`; `None`: the service left it out.
    pub all: Vec<Option<Quote>>,
    /// When they are from, as the service writes it: "2026-12-22 16:15:02".
    pub at: String,
}

/// "5.915,63", "%-1,14"
fn number(v: &Value) -> Option<f64> {
    let plain: String = v.as_str()?.chars().filter(|c| c.is_ascii_digit() || matches!(c, ',' | '-')).collect();
    plain.replace(',', ".").parse().ok()
}

fn parse(v: &Value) -> Option<Quotes> {
    let quote = |key: &str| {
        let q = v.get(key)?;
        let price = number(q.get("Selling")?).filter(|p| *p > 0.0)?;
        Some(Quote { price, change: q.get("Change").and_then(number).unwrap_or(0.0) })
    };
    let all: Vec<Option<Quote>> = SHOWN.iter().map(|s| quote(s.0)).collect();
    let at = v.get("Update_Date").and_then(Value::as_str).unwrap_or_default().to_string();
    all.iter().any(Option::is_some).then_some(Quotes { all, at })
}

/// Asks in the background; `AppEvent::Markets` brings the answer.
pub fn fetch(tx: EventSender) {
    crate::net::spawn("markets", move || {
        let answer = Net::new().and_then(|n| n.json(URL)).unwrap_or_else(|e| {
            log::debug(&format!("markets failed: {:#010x}", e.code().0));
            None
        });
        tx.send(AppEvent::Markets(answer.and_then(|v| parse(&v))));
    });
}

/// "9.839", "51,47", "0,0194": fewer decimals the bigger it is.
pub fn money(v: f64) -> String {
    let decimals = match v.abs() {
        a if a >= 1000.0 => 0,
        a if a >= 1.0 || a == 0.0 => 2,
        _ => 4,
    };
    let text = format!("{v:.decimals$}");
    let (whole, rest) = text.split_once('.').unwrap_or((&text, ""));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 && c.is_ascii_digit() && !out.ends_with('-') {
            out.push('.');
        }
        out.push(c);
    }
    if rest.is_empty() { out } else { format!("{out},{rest}") }
}

/// What the user typed to convert.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Amount {
    /// So many of each: what are they worth in lira?
    Of(f64),
    /// So many lira: how many of each are that?
    Lira(f64),
}

/// "100", "1.250,50", "5000 tl"
pub fn read_amount(text: &str) -> Option<Amount> {
    let t = text.trim().to_lowercase();
    let lira = ["tl", "₺", "try", "lira"].iter().any(|s| t.ends_with(s) || t.starts_with(s));
    let digits: String = t.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | ',')).collect();
    // The last sign is a decimal one unless three digits follow, as in 1.250.
    let plain = match digits.rfind(['.', ',']) {
        Some(i) if digits.len() - i - 1 != 3 => format!("{}.{}", digits[..i].replace(['.', ','], ""), &digits[i + 1..]),
        _ => digits.replace(['.', ','], ""),
    };
    let n: f64 = plain.parse().ok().filter(|n: &f64| *n > 0.0 && *n < 1e12)?;
    Some(if lira { Amount::Lira(n) } else { Amount::Of(n) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_turkish_numbers_and_skips_what_is_missing() {
        let v = serde_json::from_str(r#"{"Update_Date":"2026-12-22 16:15:02","USD":{"Selling":"51,4690","Change":"%0,05"},"gram-altin":{"Selling":"5.915,63","Change":"%-1,14"},"EUR":{"Selling":"-"}}"#).unwrap();
        let q = parse(&v).unwrap();
        assert_eq!(q.all[0], Some(Quote { price: 51.469, change: 0.05 }));
        assert_eq!(q.all[1], None);
        assert_eq!(q.all[4], Some(Quote { price: 5915.63, change: -1.14 }));
        assert_eq!(parse(&serde_json::json!({ "USD": "down" })), None);
    }

    #[test]
    fn money_is_written_the_turkish_way() {
        assert_eq!([money(9839.0), money(51.469), money(1_234_567.8), money(0.01943), money(999.5)], ["9.839", "51,47", "1.234.568", "0,0194", "999,50"]);
    }

    #[test]
    fn an_amount_may_be_of_something_or_of_lira() {
        assert_eq!(read_amount("100"), Some(Amount::Of(100.0)));
        assert_eq!(read_amount("1.250"), Some(Amount::Of(1250.0)));
        assert_eq!(read_amount("1.250,5"), Some(Amount::Of(1250.5)));
        assert_eq!(read_amount("2.5"), Some(Amount::Of(2.5)));
        assert_eq!(read_amount(" 5000 TL "), Some(Amount::Lira(5000.0)));
        assert_eq!(read_amount("₺750"), Some(Amount::Lira(750.0)));
        for bad in ["", "abc", "0", "tl", "."] {
            assert_eq!(read_amount(bad), None, "{bad}");
        }
    }
}
