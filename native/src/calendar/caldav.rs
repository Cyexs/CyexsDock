//! A calendar account on a CalDAV server (Nextcloud, iCloud, Fastmail…):
//! finds its calendars and reads their events. Only ever read, over https.

use windows::Data::Xml::Dom::{IXmlNode, XmlDocument};
use windows::Foundation::{PropertyValue, Uri};
use windows::core::HSTRING;

use super::feeds::Check;
use super::ics::{self, Event};
use super::words::DAY_MIN;
use crate::ai::chat::api::base64;
use crate::net::Net;

const SPACES: &str = "xmlns:d='DAV:' xmlns:c='urn:ietf:params:xml:ns:caldav'";
/// Where servers keep it, when only their name is given: the usual place
/// (RFC 6764), Nextcloud's, and the front door.
const PLACES: [&str; 3] = ["/.well-known/caldav", "/remote.php/dav/", "/"];
/// How often a server may send us on.
const MOST_HOPS: usize = 5;
const MOST_CALENDARS: usize = 40;
/// A larger answer is refused.
const MOST_BYTES: usize = 10 * 1024 * 1024;

const WHO: &str = r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:prop><d:current-user-principal/><c:calendar-home-set/></d:prop></d:propfind>"#;
const LIST: &str = r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:prop><d:resourcetype/><d:displayname/><c:supported-calendar-component-set/></d:prop></d:propfind>"#;

/// Who asks. No `Debug`: it holds a password.
#[derive(Clone, PartialEq)]
pub struct Login {
    pub user: String,
    pub password: String,
}

impl Login {
    /// As one text to seal: a name typed in one line has no line break.
    pub fn joined(&self) -> String {
        format!("{}\n{}", self.user, self.password)
    }

    pub fn split(text: &str) -> Option<Login> {
        let (user, password) = text.split_once('\n')?;
        Some(Login { user: user.into(), password: password.into() })
    }
}

pub struct Answer {
    pub status: u32,
    /// Where it sends us instead.
    pub to: Option<String>,
    pub body: String,
}

/// Puts one question: method, address, depth and body.
type Ask<'a> = &'a dyn Fn(&str, &str, &str, &str) -> Result<Answer, Check>;

/// The account's name and its events between two times (local minutes).
pub fn read(server: &str, login: &Login, from: i64, to: i64, local: &dyn Fn(chrono::DateTime<chrono::Utc>) -> chrono::NaiveDateTime) -> Result<(String, Vec<Event>), Check> {
    let net = Net::staying().map_err(|_| Check::NoServer)?;
    let key = format!("Basic {}", base64(format!("{}:{}", login.user, login.password).as_bytes()));
    let ask = |method: &str, url: &str, depth: &str, body: &str| {
        let headers = [("Authorization", key.clone()), ("Depth", depth.to_string())];
        net.dav(method, url, &headers, body, MOST_BYTES).map_err(|_| Check::NoServer)
    };
    events(&ask, server, from, to, local)
}

fn events(ask: Ask, server: &str, from: i64, to: i64, local: &dyn Fn(chrono::DateTime<chrono::Utc>) -> chrono::NaiveDateTime) -> Result<(String, Vec<Event>), Check> {
    let home = home(ask, server)?;
    let (at, doc) = question(ask, "PROPFIND", &home, "1", LIST)?.ok_or(Check::NoneThere)?;
    let calendars = calendars(&doc, &at);
    if calendars.is_empty() {
        return Err(Check::NoneThere);
    }
    // A day more on both sides: these times are local, the server's are not.
    let stamp = |m: i64| chrono::DateTime::from_timestamp(m * 60, 0).map(|t| t.format("%Y%m%dT%H%M%SZ").to_string()).unwrap_or_default();
    let body = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><c:calendar-query xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:prop><c:calendar-data/></d:prop><c:filter><c:comp-filter name="VCALENDAR"><c:comp-filter name="VEVENT"><c:time-range start="{}" end="{}"/></c:comp-filter></c:comp-filter></c:filter></c:calendar-query>"#,
        stamp(from - DAY_MIN),
        stamp(to + DAY_MIN)
    );
    let mut out = Vec::new();
    let mut read = 0;
    for (_, url) in &calendars {
        // One it won't show is left out; one that doesn't answer stops it
        // all, so the events of last time stay.
        let Some((_, doc)) = question(ask, "REPORT", url, "1", &body)? else { continue };
        read += 1;
        for text in nodes(&doc, "//c:calendar-data").iter().filter_map(text_of) {
            out.extend(ics::read(&text, from, to, local).unwrap_or_default());
        }
    }
    if read == 0 {
        return Err(Check::NoneThere);
    }
    let name = match &calendars[..] {
        [(Some(only), _)] => only.clone(),
        _ => host(server).unwrap_or_else(|| server.into()),
    };
    Ok((name, out))
}

/// The folder the user's calendars are in.
fn home(ask: Ask, server: &str) -> Result<String, Check> {
    let bare = Uri::CreateUri(&HSTRING::from(server)).and_then(|u| u.Path()).is_ok_and(|p| p.is_empty() || p == "/");
    let starts: Vec<String> = if bare { PLACES.iter().filter_map(|p| join(server, p)).collect() } else { vec![server.into()] };
    for start in starts {
        let Some((at, doc)) = question(ask, "PROPFIND", &start, "0", WHO)? else { continue };
        if let Some(home) = href(&doc, "//c:calendar-home-set/d:href", &at) {
            return Ok(home);
        }
        if let Some(me) = href(&doc, "//d:current-user-principal/d:href", &at)
            && let Some((at, doc)) = question(ask, "PROPFIND", &me, "0", WHO)?
            && let Some(home) = href(&doc, "//c:calendar-home-set/d:href", &at)
        {
            return Ok(home);
        }
    }
    // The address may be that folder itself.
    Ok(server.into())
}

/// Every calendar with events in a folder's list: its name and address.
fn calendars(list: &XmlDocument, at: &str) -> Vec<(Option<String>, String)> {
    let found = nodes(list, "//d:response[.//d:resourcetype/c:calendar and (not(.//c:comp) or .//c:comp[@name='VEVENT'])]");
    let one = |n: &IXmlNode, path: &str| n.SelectSingleNodeNS(&HSTRING::from(path), &spaces()?).ok().as_ref().and_then(text_of);
    found.iter().filter_map(|n| Some((one(n, ".//d:displayname"), join(at, &one(n, "d:href")?)?))).take(MOST_CALENDARS).collect()
}

/// Asks, going where the server sends us as long as it is the same one: the
/// password is for no other. `None` when it has nothing to say there.
fn question(ask: Ask, method: &str, url: &str, depth: &str, body: &str) -> Result<Option<(String, XmlDocument)>, Check> {
    let mut url = url.to_string();
    for _ in 0..MOST_HOPS {
        let a = ask(method, &url, depth, body)?;
        match (a.status, a.to) {
            (401, _) => return Err(Check::BadLogin),
            // iCloud's way to say it; elsewhere it may only mean "not this page".
            (403, _) if body == LIST => return Err(Check::BadLogin),
            (200..=299, _) => return Ok(document(&a.body).map(|d| (url, d))),
            (300..=399, Some(to)) => match join(&url, &to).filter(|to| host(to) == host(&url)) {
                Some(to) => url = to,
                None => return Ok(None),
            },
            _ => return Ok(None),
        }
    }
    Ok(None)
}

fn document(text: &str) -> Option<XmlDocument> {
    // No answer needs one, and it can make a small text endlessly long.
    if text.contains("<!DOCTYPE") {
        return None;
    }
    let doc = XmlDocument::new().ok()?;
    doc.LoadXml(&HSTRING::from(text.trim_start_matches('\u{feff}'))).ok()?;
    Some(doc)
}

fn spaces() -> Option<windows::core::IInspectable> {
    PropertyValue::CreateString(&HSTRING::from(SPACES)).ok()
}

fn nodes(doc: &XmlDocument, path: &str) -> Vec<IXmlNode> {
    let found = spaces().and_then(|s| doc.SelectNodesNS(&HSTRING::from(path), &s).ok());
    found.map(|l| l.into_iter().collect()).unwrap_or_default()
}

fn text_of(n: &IXmlNode) -> Option<String> {
    Some(n.InnerText().ok()?.to_string_lossy().trim().to_string()).filter(|t| !t.is_empty())
}

fn href(doc: &XmlDocument, path: &str, at: &str) -> Option<String> {
    join(at, &nodes(doc, path).first().and_then(text_of)?)
}

/// `to` as seen from `at`; nothing but https.
fn join(at: &str, to: &str) -> Option<String> {
    let u = Uri::CreateUri(&HSTRING::from(at)).ok()?.CombineUri(&HSTRING::from(to)).ok()?;
    (u.SchemeName().ok()? == "https").then(|| u.AbsoluteUri().ok().map(|a| a.to_string_lossy()))?
}

pub fn host(url: &str) -> Option<String> {
    Some(Uri::CreateUri(&HSTRING::from(url)).ok()?.Host().ok()?.to_string_lossy()).filter(|h| !h.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const NEXTCLOUD: &str = r##"<?xml version="1.0"?>
<d:multistatus xmlns:d="DAV:" xmlns:cal="urn:ietf:params:xml:ns:caldav">
 <d:response><d:href>/dav/calendars/alice/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop></d:propstat></d:response>
 <d:response><d:href>/dav/calendars/alice/personal%20one/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/><cal:calendar/></d:resourcetype><d:displayname>Personal</d:displayname>
  <cal:supported-calendar-component-set><cal:comp name="VTODO"/><cal:comp name="VEVENT"/></cal:supported-calendar-component-set></d:prop></d:propstat></d:response>
 <d:response><d:href>/dav/calendars/alice/tasks/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/><cal:calendar/></d:resourcetype><d:displayname>Tasks</d:displayname>
  <cal:supported-calendar-component-set><cal:comp name="VTODO"/></cal:supported-calendar-component-set></d:prop></d:propstat></d:response>
 <d:response><d:href>/dav/calendars/alice/birthdays/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/><cal:calendar/></d:resourcetype></d:prop></d:propstat></d:response>
</d:multistatus>"##;
    const REPORT: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?><d:multistatus xmlns:d=\"DAV:\" xmlns:cal=\"urn:ietf:params:xml:ns:caldav\"><d:response><d:propstat><d:prop><cal:calendar-data>BEGIN:VCALENDAR&#13;\nBEGIN:VEVENT&#13;\nUID:w&#13;\nSUMMARY:Toplantı &amp; çay&#13;\nDTSTART:20261228T083000Z&#13;\nDTEND:20261228T084500Z&#13;\nRRULE:FREQ=DAILY;COUNT=2&#13;\nEND:VEVENT&#13;\nEND:VCALENDAR&#13;\n</cal:calendar-data></d:prop></d:propstat></d:response></d:multistatus>";

    fn said(status: u32, body: &str) -> Result<Answer, Check> {
        Ok(Answer { status, to: None, body: body.into() })
    }

    fn sent(to: &str) -> Result<Answer, Check> {
        Ok(Answer { status: 301, to: Some(to.into()), body: String::new() })
    }

    fn who(what: &str, href: &str) -> String {
        format!("<d:multistatus xmlns:d=\"DAV:\" xmlns:c=\"urn:ietf:params:xml:ns:caldav\"><d:response><d:propstat><d:prop><{what}><d:href>{href}</d:href></{what}></d:prop></d:propstat></d:response></d:multistatus>")
    }

    fn span() -> (i64, i64) {
        let at = |d| chrono::NaiveDate::from_ymd_opt(2026, 12, d).unwrap().and_time(chrono::NaiveTime::MIN).and_utc().timestamp() / 60;
        (at(20), at(31))
    }

    fn run(ask: Ask, server: &str) -> Result<(String, Vec<Event>), Check> {
        let (from, to) = span();
        events(ask, server, from, to, &|t| t.naive_utc())
    }

    #[test]
    fn a_servers_name_is_enough_to_find_the_calendars_and_their_events() {
        let asked = RefCell::new(Vec::new());
        let ask = |method: &str, url: &str, depth: &str, _: &str| {
            asked.borrow_mut().push(format!("{method} {depth} {url}"));
            match url.strip_prefix("https://cloud.example.com").unwrap() {
                "/.well-known/caldav" => sent("/dav/"),
                "/dav/" => said(207, &who("d:current-user-principal", "/dav/me/")),
                "/dav/me/" => said(207, &who("c:calendar-home-set", "/dav/calendars/alice/")),
                "/dav/calendars/alice/" => said(207, NEXTCLOUD),
                "/dav/calendars/alice/personal%20one/" => said(207, REPORT),
                _ => said(403, ""),
            }
        };
        let (name, list) = run(&ask, "https://cloud.example.com").unwrap();
        assert_eq!(name, "cloud.example.com");
        assert_eq!(list.iter().map(|e| (&*e.title, e.end - e.start)).collect::<Vec<_>>(), [("Toplantı & çay", 15), ("Toplantı & çay", 15)]);
        let asked = asked.into_inner();
        assert_eq!(asked[4], "REPORT 1 https://cloud.example.com/dav/calendars/alice/personal%20one/");
        assert!(!asked.iter().any(|a| a.contains("tasks")), "a list of tasks has no events: {asked:?}");
    }

    #[test]
    fn the_password_goes_to_no_other_server_a_redirect_names_and_never_unencrypted() {
        for to in ["https://evil.example.net/dav/", "http://cloud.example.com/dav/"] {
            let ask = |_: &str, url: &str, _: &str, _: &str| {
                assert_eq!(host(url).as_deref(), Some("cloud.example.com"));
                assert!(url.starts_with("https://"));
                sent(to)
            };
            assert_eq!(run(&ask, "https://cloud.example.com").err(), Some(Check::NoneThere));
        }
        assert_eq!(join("https://a.com/x/", "http://a.com/y"), None);
        assert_eq!(join("https://a.com/x/", "/y/%40me/").as_deref(), Some("https://a.com/y/%40me/"));
    }

    #[test]
    fn what_goes_wrong_is_told_apart() {
        assert_eq!(run(&|_, _, _, _| said(401, ""), "https://a.com").err(), Some(Check::BadLogin));
        assert_eq!(run(&|_, _, _, _| said(404, ""), "https://a.com").err(), Some(Check::NoneThere));
        assert_eq!(run(&|_, _, _, _| said(200, "<html>hello"), "https://a.com/dav").err(), Some(Check::NoneThere));
        assert_eq!(run(&|_, _, _, _| Err(Check::NoServer), "https://a.com").err(), Some(Check::NoServer));
        let endless = "<!DOCTYPE x [<!ENTITY a \"aa\">]><x>&a;</x>";
        assert!(document(endless).is_none());
        // One calendar without an answer: nothing is taken in half.
        let half = |_: &str, url: &str, _: &str, _: &str| match url {
            "https://a.com/dav/" => said(207, NEXTCLOUD),
            u if u.contains("personal") => said(207, REPORT),
            _ => Err(Check::NoServer),
        };
        assert_eq!(run(&half, "https://a.com/dav/").err(), Some(Check::NoServer));
    }

    #[test]
    #[ignore = "asks Fastmail's and iCloud's calendar servers, as nobody"]
    fn live_real_servers_refuse_a_login_that_is_no_ones() {
        let nobody = Login { user: "nobody@example.com".into(), password: "wrong".into() };
        for server in ["https://caldav.fastmail.com", "https://caldav.icloud.com"] {
            let got = read(server, &nobody, 0, 1, &|t| t.naive_utc()).map(|_| ());
            println!("{server}: {got:?}");
            assert_eq!(got, Err(Check::BadLogin), "{server}");
        }
    }

    #[test]
    fn a_login_is_one_text_and_back() {
        let l = Login { user: "me@example.com".into(), password: "a:b c".into() };
        assert!(Login::split(&l.joined()) == Some(l));
        assert!(Login::split("nothing").is_none());
    }
}
