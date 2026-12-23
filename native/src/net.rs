//! The few requests CyexsDock makes to the internet, each for something the
//! user asked for (lyrics, weather, wallpapers, the AI chat). No cookies and nothing in
//! Windows' web cache; what is kept, the callers keep in the data folder.

use std::sync::OnceLock;
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

use windows::Foundation::{AsyncStatus, Uri};
use windows::Storage::Streams::{DataReader, InputStreamOptions, UnicodeEncoding};
use windows::Web::Http::Filters::{HttpBaseProtocolFilter, HttpCacheReadBehavior, HttpCacheWriteBehavior, HttpCookieUsageBehavior};
use windows::Web::Http::{HttpClient, HttpCompletionOption, HttpMethod, HttpRequestMessage, HttpResponseMessage, HttpStringContent};
use windows::Win32::Foundation::E_ABORT;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::{Error, HSTRING, Result, h};

use crate::calendar::caldav::Answer;
use crate::log;

const USER_AGENT: &str = "CyexsDock";
/// Larger answers are refused.
const MAX_BYTES: u32 = 40 * 1024 * 1024;
/// An answer that comes in pieces is given up after this long without a first
/// sign, and without another piece.
const FIRST_SIGN: Duration = Duration::from_secs(40);
const SILENCE: Duration = Duration::from_secs(120);
const LOOK: Duration = Duration::from_millis(15);

/// Waits for `$op`, but not when `$stop` says so or after `$most`.
macro_rules! wait {
    ($op:expr, $stop:expr, $most:expr) => {{
        let op = $op;
        let since = Instant::now();
        while op.Status()? == AsyncStatus::Started {
            if $stop() || since.elapsed() > $most {
                let _ = op.Cancel();
                return Err(Error::from_hresult(E_ABORT));
            }
            std::thread::sleep(LOOK);
        }
        op.GetResults()?
    }};
}

pub struct Net(HttpClient);

impl Net {
    pub fn new() -> Result<Net> {
        Self::with(true)
    }

    /// One that is told of a redirect instead of following it: what it sends
    /// along is for one server only.
    pub fn staying() -> Result<Net> {
        Self::with(false)
    }

    fn with(redirects: bool) -> Result<Net> {
        let filter = HttpBaseProtocolFilter::new()?;
        filter.SetAllowAutoRedirect(redirects)?;
        filter.SetAllowUI(false)?;
        // Windows' own unpacking fails on the weather service's compressed
        // answers (0x80072F8F: decoding failed), so plain ones are asked for.
        filter.SetAutomaticDecompression(false)?;
        filter.SetCookieUsageBehavior(HttpCookieUsageBehavior::NoCookies)?;
        let cache = filter.CacheControl()?;
        cache.SetReadBehavior(HttpCacheReadBehavior::NoCache)?;
        cache.SetWriteBehavior(HttpCacheWriteBehavior::NoCache)?;
        let client = HttpClient::Create(&filter)?;
        client.DefaultRequestHeaders()?.UserAgent()?.TryParseAdd(&HSTRING::from(USER_AGENT))?;
        Ok(Net(client))
    }

    /// The answer, when the server gave one ("not found" and the like: `None`).
    fn get(&self, url: &str) -> Result<Option<HttpResponseMessage>> {
        let resp = self.0.GetAsync(&Uri::CreateUri(&HSTRING::from(url))?)?.join()?;
        Ok(resp.IsSuccessStatusCode()?.then_some(resp))
    }

    fn ask(&self, method: HttpMethod, url: &str, headers: &[(&str, String)]) -> Result<HttpRequestMessage> {
        let req = HttpRequestMessage::Create(&method, &Uri::CreateUri(&HSTRING::from(url))?)?;
        for (name, value) in headers {
            req.Headers()?.TryAppendWithoutValidation(&HSTRING::from(*name), &HSTRING::from(value.as_str()))?;
        }
        Ok(req)
    }

    /// The answer to a question with headers of its own: its status and text.
    pub fn answer(&self, url: &str, headers: &[(&str, String)]) -> Result<(u32, String)> {
        let resp = self.0.SendRequestAsync(&self.ask(HttpMethod::Get()?, url, headers)?)?.join()?;
        let body = resp.Content()?.ReadAsStringAsync()?.join()?;
        Ok((resp.StatusCode()?.0 as u32, body.to_string_lossy()))
    }

    /// Sends `json` and gives the answer to `piece` as it comes (and whether
    /// it is one, not a refusal), until `stop`. Returns the status.
    pub fn post(&self, url: &str, headers: &[(&str, String)], json: &str, stop: &dyn Fn() -> bool, piece: &mut dyn FnMut(bool, &[u8])) -> Result<u32> {
        let req = self.ask(HttpMethod::Post()?, url, headers)?;
        req.SetContent(&HttpStringContent::CreateFromStringWithEncodingAndMediaType(&HSTRING::from(json), UnicodeEncoding::Utf8, h!("application/json"))?)?;
        let resp = wait!(self.0.SendRequestWithOptionAsync(&req, HttpCompletionOption::ResponseHeadersRead)?, stop, FIRST_SIGN);
        let (ok, status) = (resp.IsSuccessStatusCode()?, resp.StatusCode()?.0 as u32);
        let reader = DataReader::CreateDataReader(&resp.Content()?.ReadAsInputStreamAsync()?.join()?)?;
        reader.SetInputStreamOptions(InputStreamOptions::Partial)?;
        loop {
            let n = wait!(reader.LoadAsync(PIECE)?, stop, SILENCE);
            if n == 0 {
                return Ok(status);
            }
            let mut bytes = vec![0u8; n as usize];
            reader.ReadBytes(&mut bytes)?;
            piece(ok, &bytes);
        }
    }

    /// A question to a calendar server; an answer longer than `most` is an error.
    pub fn dav(&self, method: &str, url: &str, headers: &[(&str, String)], xml: &str, most: usize) -> Result<Answer> {
        let go_on = || false;
        let req = self.ask(HttpMethod::Create(&HSTRING::from(method))?, url, headers)?;
        req.SetContent(&HttpStringContent::CreateFromStringWithEncodingAndMediaType(&HSTRING::from(xml), UnicodeEncoding::Utf8, h!("application/xml"))?)?;
        let resp = wait!(self.0.SendRequestWithOptionAsync(&req, HttpCompletionOption::ResponseHeadersRead)?, go_on, FIRST_SIGN);
        let to = resp.Headers()?.Location().and_then(|u| u.AbsoluteUri()).ok().map(|u| u.to_string_lossy());
        let reader = DataReader::CreateDataReader(&resp.Content()?.ReadAsInputStreamAsync()?.join()?)?;
        reader.SetInputStreamOptions(InputStreamOptions::Partial)?;
        let body = read_capped(
            || {
                let n = wait!(reader.LoadAsync(PIECE)?, go_on, FIRST_SIGN);
                let mut piece = vec![0u8; n as usize];
                reader.ReadBytes(&mut piece)?;
                Ok(piece)
            },
            most as u32,
        )?;
        let body = body.ok_or_else(|| Error::from_hresult(E_ABORT))?;
        Ok(Answer { status: resp.StatusCode()?.0 as u32, to, body: String::from_utf8_lossy(&body).into_owned() })
    }

    pub fn json(&self, url: &str) -> Result<Option<serde_json::Value>> {
        let Some(resp) = self.get(url)? else { return Ok(None) };
        let body = resp.Content()?.ReadAsStringAsync()?.join()?;
        Ok(serde_json::from_str(&body.to_string_lossy()).ok())
    }

    pub fn bytes(&self, url: &str) -> Result<Option<Vec<u8>>> {
        self.bytes_up_to(url, MAX_BYTES)
    }

    /// The answer's bytes, when there are at most `most` of them.
    pub fn bytes_up_to(&self, url: &str, most: u32) -> Result<Option<Vec<u8>>> {
        // Only the headers first: the body is read below, a piece at a time.
        let resp = self.0.GetWithOptionAsync(&Uri::CreateUri(&HSTRING::from(url))?, HttpCompletionOption::ResponseHeadersRead)?.join()?;
        if !resp.IsSuccessStatusCode()? {
            return Ok(None);
        }
        // Refused before reading, when the server says how long it is.
        let said = resp.Content()?.Headers()?.ContentLength().ok().and_then(|n| n.Value().ok());
        if said.is_some_and(|n| n > u64::from(most)) {
            return Ok(None);
        }
        let reader = DataReader::CreateDataReader(&resp.Content()?.ReadAsInputStreamAsync()?.join()?)?;
        reader.SetInputStreamOptions(InputStreamOptions::Partial)?;
        read_capped(
            || {
                let n = reader.LoadAsync(PIECE)?.join()?;
                let mut piece = vec![0u8; n as usize];
                reader.ReadBytes(&mut piece)?;
                Ok(piece)
            },
            most,
        )
    }
}

/// How much of an answer is read at a time.
const PIECE: u32 = 64 * 1024;

/// The pieces `next` gives until an empty one, or `None` as soon as they
/// come to more than `most` bytes (the rest is never read).
fn read_capped(mut next: impl FnMut() -> Result<Vec<u8>>, most: u32) -> Result<Option<Vec<u8>>> {
    let mut out = Vec::new();
    loop {
        let piece = next()?;
        if piece.is_empty() {
            return Ok(Some(out));
        }
        out.extend_from_slice(&piece);
        if out.len() > most as usize {
            return Ok(None);
        }
    }
}

type Job = Box<dyn FnOnce() + Send>;

/// Runs `job` on a thread of its own. Starting one can take Windows (and
/// whatever watches programs there) half a second, so a thread that does
/// nothing else starts them: the caller, often the UI, goes on at once.
pub fn start(name: &str, job: impl FnOnce() + Send + 'static) {
    static STARTER: OnceLock<Sender<(String, Job)>> = OnceLock::new();
    let starter = STARTER.get_or_init(|| {
        let (tx, rx) = channel::<(String, Job)>();
        let spawned = std::thread::Builder::new().name("starter".into()).spawn(move || {
            for (name, job) in rx {
                if let Err(e) = std::thread::Builder::new().name(name.clone()).spawn(job) {
                    log::debug(&format!("{name} thread failed: {e}"));
                }
            }
        });
        if let Err(e) = spawned {
            log::debug(&format!("starter thread failed: {e}"));
        }
        tx
    });
    let _ = starter.send((name.to_string(), Box::new(job)));
}

/// Runs `job` on a thread of its own, ready for `Net`.
pub fn spawn(name: &str, job: impl FnOnce() + Send + 'static) {
    start(name, move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        job();
    });
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_too_long_is_given_up_without_reading_the_rest() {
        let mut asked = 0;
        let got = read_capped(
            || {
                asked += 1;
                Ok(vec![7u8; 4])
            },
            10,
        );
        assert_eq!(got.unwrap(), None);
        assert_eq!(asked, 3, "stopped at the chunk that went over");
        let mut parts = vec![vec![1u8, 2], vec![3], vec![]].into_iter();
        assert_eq!(read_capped(|| Ok(parts.next().unwrap_or_default()), 3).unwrap(), Some(vec![1, 2, 3]), "exactly the most is fine");
    }

    #[test]
    fn a_calendar_server_is_asked_as_told_and_a_redirect_is_not_followed() {
        use std::io::{Read, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/dav/", server.local_addr().unwrap());
        let heard = std::thread::spawn(move || {
            let (mut s, _) = server.accept().unwrap();
            let mut got = Vec::new();
            let mut piece = [0u8; 4096];
            while !String::from_utf8_lossy(&got).ends_with("<ask/>") {
                let n = s.read(&mut piece).unwrap();
                assert!(n > 0, "closed early: {}", String::from_utf8_lossy(&got));
                got.extend_from_slice(&piece[..n]);
            }
            s.write_all(b"HTTP/1.1 301 Moved\r\nLocation: /other/\r\nContent-Length: 5\r\nConnection: close\r\n\r\nmoved").unwrap();
            String::from_utf8(got).unwrap()
        });
        let headers = [("Authorization", "Basic YTpi".to_string()), ("Depth", "0".to_string())];
        let a = Net::staying().unwrap().dav("PROPFIND", &url, &headers, "<ask/>", 1000).unwrap();
        assert_eq!((a.status, a.body.as_str()), (301, "moved"));
        assert!(a.to.is_some_and(|t| t.ends_with("/other/")));
        let heard = heard.join().unwrap();
        assert!(heard.starts_with("PROPFIND /dav/ HTTP/1.1") && heard.contains("Authorization: Basic YTpi") && heard.contains("Depth: 0"), "{heard}");
    }

    #[test]
    fn query_values_are_percent_encoded() {
        assert_eq!(url_encode("AC/DC & Me ü"), "AC%2FDC%20%26%20Me%20%C3%BC");
        assert_eq!(url_encode("a-b_c.d~"), "a-b_c.d~");
    }
}
