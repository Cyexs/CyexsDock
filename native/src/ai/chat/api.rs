//! Asking Gemini, Claude and OpenAI: what is sent, and the answer as it comes.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use windows::Win32::Foundation::E_ABORT;

use super::{File, News, Provider, Trouble, Turn, cli, keys};
use crate::events::{AppEvent, EventSender};
use crate::net::{self, Net};

const SYSTEM: &str = "You are a helpful assistant inside CyexsDock, a Windows desktop app. Answer in the language the user writes in. Be concise; use Markdown for lists and code.";
const GEMINI_SPARE: &str = "gemini-3.5-flash-lite";
/// How many of the last messages go along.
const MEMORY: usize = 40;
const MAX_TOKENS: u32 = 4096;
/// The answer is passed on at most this often: it is drawn each time.
const PASS_ON: Duration = Duration::from_millis(50);
const TRY_AGAIN: Duration = Duration::from_millis(900);
/// Of a refusal, as much as is needed to know why.
const REFUSAL: usize = 8192;

pub struct Ask {
    pub provider: Provider,
    pub turns: Vec<Turn>,
    pub run: u64,
    pub stop: Arc<AtomicBool>,
}

fn model(p: Provider) -> &'static str {
    match p {
        Provider::Gemini => "gemini-3.8-flash",
        Provider::Claude => "claude-haiku-5-5",
        Provider::OpenAi => "gpt-6-luna",
        Provider::ClaudeCode => "sonnet",
    }
}

/// Passes an answer on in pieces that are worth a drawing each.
pub struct Out<F: FnMut(String)> {
    pass: F,
    waiting: String,
    sent: Instant,
    /// Something of the answer has come.
    pub any: bool,
}

impl<F: FnMut(String)> Out<F> {
    pub fn new(pass: F) -> Self {
        Out { pass, waiting: String::new(), sent: Instant::now(), any: false }
    }

    pub fn add(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.waiting.push_str(text);
        if !self.any || self.sent.elapsed() >= PASS_ON {
            self.flush();
        }
        self.any = true;
    }

    pub fn flush(&mut self) {
        if !self.waiting.is_empty() {
            self.sent = Instant::now();
            (self.pass)(std::mem::take(&mut self.waiting));
        }
    }
}

/// Asks on a thread of its own; `News` tells how it goes.
pub fn send(ask: Ask, tx: EventSender) {
    net::spawn("ai-chat", move || {
        let run = ask.run;
        let mut out = Out::new(|text| {
            tx.send(AppEvent::Chat(News::Piece { run, text }));
        });
        let turns = recent(&ask.turns);
        let res = match ask.provider {
            Provider::ClaudeCode => cli::ask(turns, SYSTEM, model(ask.provider), &ask.stop, &mut out),
            p => with_key(p, turns, &ask.stop, &mut out),
        };
        out.flush();
        let trouble = match res {
            // The user ended it: whatever went wrong then is no news.
            _ if ask.stop.load(Ordering::Relaxed) => None,
            Err(t) => Some(t),
            Ok(()) => (!out.any).then_some(Trouble::Empty),
        };
        tx.send(AppEvent::Chat(News::Done { run, trouble }));
    });
}

/// The last messages, from one of the user's on.
fn recent(turns: &[Turn]) -> &[Turn] {
    let from = turns.len().saturating_sub(MEMORY);
    let from = from + turns[from..].iter().position(|t| t.mine).unwrap_or(0);
    &turns[from..]
}

fn with_key<F: FnMut(String)>(p: Provider, turns: &[Turn], stop: &AtomicBool, out: &mut Out<F>) -> Result<(), Trouble> {
    let key = keys::read(p).ok_or(Trouble::NoKey)?;
    let net = Net::new().map_err(|_| Trouble::Offline)?;
    let spare = if p == Provider::Gemini { GEMINI_SPARE } else { model(p) };
    for (i, model) in [model(p), spare, model(p)].into_iter().enumerate() {
        if i > 0 {
            std::thread::sleep(TRY_AGAIN);
        }
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        match once(&net, p, model, &key, turns, stop, out) {
            // Only a busy service is asked again, and never in the middle of an answer.
            Err(Trouble::Busy) if !out.any => {}
            res => return res,
        }
    }
    Err(Trouble::Busy)
}

fn once<F: FnMut(String)>(net: &Net, p: Provider, model: &str, key: &str, turns: &[Turn], stop: &AtomicBool, out: &mut Out<F>) -> Result<(), Trouble> {
    let (url, body) = request(p, model, turns);
    let mut lines = Lines::default();
    let mut raw = Vec::new();
    let mut trouble = None;
    let status = net
        .post(&url, &headers(p, key), &body.to_string(), &|| stop.load(Ordering::Relaxed), &mut |ok, bytes| {
            if !ok {
                raw.extend_from_slice(&bytes[..bytes.len().min(REFUSAL.saturating_sub(raw.len()))]);
                return;
            }
            lines.push(bytes, |line| {
                let Some(v) = line.strip_prefix("data:").and_then(|d| serde_json::from_str::<Value>(d.trim()).ok()) else { return };
                match piece(p, &v) {
                    Ok(t) => out.add(&t),
                    Err(t) => trouble = Some(t),
                }
            });
        })
        .map_err(|e| {
            crate::log::debug(&format!("ai chat: {}", e.code()));
            // Given up waiting: the service is there, but not answering.
            if e.code() == E_ABORT { Trouble::Busy } else { Trouble::Offline }
        })?;
    if !(200..300).contains(&status) {
        return Err(refusal(status, &String::from_utf8_lossy(&raw), key));
    }
    trouble.map_or(Ok(()), Err)
}

fn headers(p: Provider, key: &str) -> Vec<(&'static str, String)> {
    match p {
        Provider::Gemini => vec![("x-goog-api-key", key.into())],
        Provider::Claude => vec![("x-api-key", key.into()), ("anthropic-version", "2023-06-01".into())],
        _ => vec![("Authorization", format!("Bearer {key}"))],
    }
}

/// Tries `key`, and keeps it when it is accepted.
pub fn check(p: Provider, key: String, tx: EventSender) {
    net::spawn("ai-key", move || {
        let url = match p {
            Provider::Gemini => "https://generativelanguage.googleapis.com/v1beta/models",
            Provider::Claude => "https://api.anthropic.com/v1/models",
            _ => "https://api.openai.com/v1/models",
        };
        let trouble = match Net::new().and_then(|n| n.answer(url, &headers(p, &key))) {
            Err(_) => Some(Trouble::Offline),
            Ok((s, _)) if (200..300).contains(&s) => keys::write(p, &key).err().map(|e| Trouble::Other(e.message())),
            Ok((s, body)) => Some(refusal(s, &body, &key)),
        };
        tx.send(AppEvent::Chat(News::Checked { provider: p, trouble }));
    });
}

/// What went wrong, from the service's answer; the key never shows in it.
fn refusal(status: u32, body: &str, key: &str) -> Trouble {
    let low = body.to_ascii_lowercase();
    let has = |s: &str| low.contains(s);
    match status {
        401 | 403 => Trouble::Key,
        400 if has("api key") || has("api_key") => Trouble::Key,
        _ if has("insufficient_quota") || has("credit balance") || has("perday") => Trouble::Quota,
        429 => Trouble::Rate,
        404 => Trouble::Model,
        500.. => Trouble::Busy,
        _ => {
            let said = serde_json::from_str::<Value>(body).ok().and_then(|v| v["error"]["message"].as_str().map(String::from));
            let said = said.unwrap_or_else(|| format!("HTTP {status}"));
            Trouble::Other(said.replace(key, "\u{2026}").chars().take(200).collect())
        }
    }
}

/// The next words in a line of the answer.
fn piece(p: Provider, v: &Value) -> Result<String, Trouble> {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let kind = v["type"].as_str().unwrap_or_default();
    if v["error"].is_object() || kind == "error" || kind == "response.failed" {
        return Err(Trouble::Busy);
    }
    match p {
        Provider::Gemini => {
            let c = &v["candidates"][0];
            let parts = c["content"]["parts"].as_array().map(Vec::as_slice).unwrap_or_default();
            let said: String = parts.iter().filter(|t| t["thought"] != true).filter_map(|t| t["text"].as_str()).collect();
            let blocked = v["promptFeedback"]["blockReason"].is_string() || matches!(c["finishReason"].as_str(), Some("SAFETY" | "PROHIBITED_CONTENT" | "BLOCKLIST"));
            if blocked && said.is_empty() { Err(Trouble::Blocked) } else { Ok(said) }
        }
        Provider::Claude if kind == "message_delta" && v["delta"]["stop_reason"] == "refusal" => Err(Trouble::Blocked),
        Provider::Claude if kind == "content_block_delta" => Ok(text(&v["delta"]["text"])),
        Provider::OpenAi if kind == "response.output_text.delta" || kind == "response.refusal.delta" => Ok(text(&v["delta"])),
        _ => Ok(String::new()),
    }
}

/// A message's words, with its text files, and those no longer at hand by name.
pub fn words(t: &Turn) -> String {
    let mut s = t.text.clone();
    for f in &t.files {
        match &f.data {
            None => s.push_str(&format!("\n\n[Attached earlier: {}]", f.name)),
            Some(d) if f.is_text() => s.push_str(&format!("\n\nFile {}:\n```\n{}\n```", f.name, String::from_utf8_lossy(d))),
            _ => {}
        }
    }
    s.trim().to_string()
}

fn request(p: Provider, model: &str, turns: &[Turn]) -> (String, Value) {
    let turns = turns.iter().filter(|t| !t.text.trim().is_empty() || !t.files.is_empty());
    let messages: Vec<Value> = turns
        .map(|t| {
            let mut parts: Vec<Value> = t.files.iter().filter(|f| !f.is_text()).filter_map(|f| Some(attached(p, f, &base64(f.data.as_ref()?)))).collect();
            let said = words(t);
            if !said.is_empty() {
                parts.push(match p {
                    Provider::Gemini => json!({ "text": said }),
                    Provider::OpenAi => json!({ "type": if t.mine { "input_text" } else { "output_text" }, "text": said }),
                    _ => json!({ "type": "text", "text": said }),
                });
            }
            match p {
                Provider::Gemini => json!({ "role": if t.mine { "user" } else { "model" }, "parts": parts }),
                _ => json!({ "role": if t.mine { "user" } else { "assistant" }, "content": parts }),
            }
        })
        .collect();
    match p {
        Provider::Gemini => (
            format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:streamGenerateContent?alt=sse"),
            json!({ "systemInstruction": { "parts": [{ "text": SYSTEM }] }, "contents": messages }),
        ),
        Provider::OpenAi => (
            "https://api.openai.com/v1/responses".into(),
            json!({ "model": model, "stream": true, "store": false, "instructions": SYSTEM, "input": messages }),
        ),
        _ => (
            "https://api.anthropic.com/v1/messages".into(),
            json!({ "model": model, "max_tokens": MAX_TOKENS, "stream": true, "system": SYSTEM, "messages": messages }),
        ),
    }
}

fn attached(p: Provider, f: &File, data: &str) -> Value {
    let picture = f.mime.starts_with("image/");
    let link = || format!("data:{};base64,{data}", f.mime);
    match p {
        Provider::Gemini => json!({ "inlineData": { "mimeType": f.mime, "data": data } }),
        Provider::OpenAi if picture => json!({ "type": "input_image", "image_url": link() }),
        Provider::OpenAi => json!({ "type": "input_file", "filename": f.name, "file_data": link() }),
        _ => json!({ "type": if picture { "image" } else { "document" }, "source": { "type": "base64", "media_type": f.mime, "data": data } }),
    }
}

pub fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let at = |i: usize| u32::from(*c.get(i).unwrap_or(&0));
        let n = (at(0) << 16) | (at(1) << 8) | at(2);
        for i in 0..4 {
            out.push(if i <= c.len() { LETTERS[((n >> (18 - 6 * i)) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

/// Puts lines together again: a piece may end anywhere, even inside a letter.
#[derive(Default)]
struct Lines(Vec<u8>);

impl Lines {
    fn push(&mut self, bytes: &[u8], mut line: impl FnMut(&str)) {
        self.0.extend_from_slice(bytes);
        while let Some(end) = self.0.iter().position(|b| *b == b'\n') {
            let whole: Vec<u8> = self.0.drain(..=end).collect();
            line(String::from_utf8_lossy(&whole).trim_end());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(mine: bool, text: &str) -> Turn {
        Turn { mine, text: text.into(), files: Vec::new() }
    }

    #[test]
    fn base64_is_as_everyone_writes_it() {
        assert_eq!(["", "f", "fo", "foo", "foob"].map(|s| base64(s.as_bytes())), ["", "Zg==", "Zm8=", "Zm9v", "Zm9vYg=="]);
        assert_eq!(base64(&[0xFF, 0xFE, 0xFD]), "//79");
    }

    #[test]
    fn a_letter_split_between_two_pieces_stays_whole() {
        let (mut l, mut got) = (Lines::default(), Vec::new());
        let all = "data: ş\r\n\ndata: x".as_bytes();
        l.push(&all[..7], |s| got.push(s.to_string()));
        l.push(&all[7..], |s| got.push(s.to_string()));
        assert_eq!(got, ["data: ş", ""]);
    }

    #[test]
    fn the_answer_comes_whole_however_it_is_passed_on() {
        let mut got = Vec::new();
        let mut out = Out::new(|s| got.push(s));
        "one two three".split_inclusive(' ').for_each(|w| out.add(w));
        out.flush();
        assert_eq!((got.concat().as_str(), got[0].as_str()), ("one two three", "one "), "the first words don't wait");
    }

    #[test]
    fn each_service_is_asked_in_its_own_words() {
        let png = File { name: "a.png".into(), mime: "image/png".into(), data: Some(Arc::new(vec![1])) };
        let turns = [Turn { files: vec![png], ..turn(true, "Look") }, turn(false, "Nice"), turn(false, " "), turn(true, "And?")];
        let (url, g) = request(Provider::Gemini, "m", &turns);
        assert!(url.ends_with("/models/m:streamGenerateContent?alt=sse"));
        assert_eq!(g["contents"].as_array().unwrap().len(), 3, "an empty message is left out");
        assert_eq!(g["contents"][0]["parts"][0]["inlineData"]["data"], "AQ==");
        assert_eq!(g["contents"][1]["role"], "model");
        let (_, c) = request(Provider::Claude, "m", &turns);
        assert_eq!(c["messages"][0]["content"][0]["source"]["media_type"], "image/png");
        assert_eq!(c["messages"][0]["content"][1]["text"], "Look");
        let (_, o) = request(Provider::OpenAi, "m", &turns);
        assert_eq!(o["store"], false);
        assert_eq!((&o["input"][0]["content"][1]["type"], &o["input"][1]["content"][0]["type"]), (&json!("input_text"), &json!("output_text")));
    }

    #[test]
    fn the_words_are_found_in_each_services_answer() {
        let get = |p, s: &str| piece(p, &serde_json::from_str(s).unwrap());
        assert_eq!(get(Provider::Gemini, r#"{"candidates":[{"content":{"parts":[{"text":"hmm","thought":true},{"text":"Hi"}]}}]}"#), Ok("Hi".into()));
        assert_eq!(get(Provider::Gemini, r#"{"promptFeedback":{"blockReason":"SAFETY"}}"#), Err(Trouble::Blocked));
        assert_eq!(get(Provider::Claude, r#"{"type":"content_block_delta","delta":{"type":"text_delta","text":"Hi"}}"#), Ok("Hi".into()));
        assert_eq!(get(Provider::Claude, r#"{"type":"error","error":{"type":"overloaded_error"}}"#), Err(Trouble::Busy));
        assert_eq!(get(Provider::OpenAi, r#"{"type":"response.output_text.delta","delta":"Hi"}"#), Ok("Hi".into()));
        assert_eq!(get(Provider::OpenAi, r#"{"type":"response.created"}"#), Ok(String::new()));
    }

    #[test]
    fn a_refusal_says_why_and_never_the_key() {
        assert_eq!(refusal(401, "", "k"), Trouble::Key);
        assert_eq!(refusal(400, r#"{"error":{"message":"API key not valid"}}"#, "k"), Trouble::Key);
        assert_eq!(refusal(429, r#"{"error":{"code":"insufficient_quota"}}"#, "k"), Trouble::Quota);
        assert_eq!((refusal(429, "", "k"), refusal(503, "", "k"), refusal(404, "", "k")), (Trouble::Rate, Trouble::Busy, Trouble::Model));
        assert_eq!(refusal(400, r#"{"error":{"message":"bad sk-1 here"}}"#, "sk-1"), Trouble::Other("bad \u{2026} here".into()));
    }

    #[test]
    fn what_goes_along_begins_with_the_user() {
        let long: Vec<Turn> = (0..MEMORY + 3).map(|i| turn(i % 2 == 0, "x")).collect();
        let r = recent(&long);
        assert!(r[0].mine && r.len() <= MEMORY && r.len() >= MEMORY - 1);
        assert!(recent(&[]).is_empty());
    }

    #[test]
    fn files_no_longer_at_hand_are_named() {
        let t = Turn { files: vec![File { name: "a.pdf".into(), mime: "application/pdf".into(), data: None }], ..turn(true, "Sum it up") };
        assert_eq!(words(&t), "Sum it up\n\n[Attached earlier: a.pdf]");
    }

    #[test]
    #[ignore = "asks Gemini with the key the app keeps on this PC"]
    fn live_gemini_answers() {
        let (mut got, mut pieces) = (String::new(), 0);
        let mut out = Out::new(|s| {
            got.push_str(&s);
            pieces += 1;
        });
        let res = with_key(Provider::Gemini, &[turn(true, "Count from 1 to 40, separated by spaces.")], &AtomicBool::new(false), &mut out);
        out.flush();
        assert_eq!(res, Ok(()));
        assert!(got.contains("39 40") && pieces > 1, "{pieces}: {got}");
    }

    #[test]
    #[ignore = "asks the real services with a key that isn't one"]
    fn live_a_wrong_key_is_refused() {
        for p in [Provider::Gemini, Provider::Claude, Provider::OpenAi] {
            let net = Net::new().unwrap();
            let mut out = Out::new(|_| {});
            let got = once(&net, p, model(p), "not-a-key", &[turn(true, "Hi")], &AtomicBool::new(false), &mut out);
            assert_eq!(got, Err(Trouble::Key), "{p:?}");
        }
    }
}
