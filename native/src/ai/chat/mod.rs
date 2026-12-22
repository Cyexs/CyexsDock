//! The chat in the AI tab: the user's own key (or Claude Code on this PC),
//! asked directly, with nobody in between.

pub mod api;
pub mod cli;
pub mod keys;
pub mod markdown;
pub mod view;

use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::ui::brand::Brand;

/// Chats kept, and how long a title gets.
const MOST: usize = 30;
const TITLE: usize = 40;
/// Files with one message; pictures and PDFs, and text files, up to these sizes.
pub const MOST_FILES: usize = 5;
const MOST_BYTES: u64 = 10 * 1024 * 1024;
const MOST_TEXT: u64 = 200 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Provider {
    Gemini,
    Claude,
    OpenAi,
    /// Claude Code, installed and signed in on this PC: needs no key.
    ClaudeCode,
}

impl Provider {
    pub const ALL: [Provider; 4] = [Provider::Gemini, Provider::Claude, Provider::OpenAi, Provider::ClaudeCode];

    /// In the config, and the name its key is kept under.
    pub fn id(self) -> &'static str {
        match self {
            Provider::Gemini => "gemini",
            Provider::Claude => "anthropic",
            Provider::OpenAi => "openai",
            Provider::ClaudeCode => "claude-code",
        }
    }

    pub fn from_id(id: &str) -> Option<Provider> {
        Provider::ALL.into_iter().find(|p| p.id() == id)
    }

    pub fn name(self) -> &'static str {
        match self {
            Provider::Gemini => "Gemini",
            Provider::Claude => "Claude",
            Provider::OpenAi => "ChatGPT",
            Provider::ClaudeCode => "Claude Code",
        }
    }

    pub fn brand(self) -> Brand {
        match self {
            Provider::Gemini => Brand::Gemini,
            Provider::Claude | Provider::ClaudeCode => Brand::Claude,
            Provider::OpenAi => Brand::ChatGpt,
        }
    }

    /// Where the user makes a key.
    pub fn key_page(self) -> &'static str {
        match self {
            Provider::Gemini => "https://aistudio.google.com/apikey",
            Provider::Claude | Provider::ClaudeCode => "https://platform.claude.com/settings/keys",
            Provider::OpenAi => "https://platform.openai.com/api-keys",
        }
    }

    /// Whether it can be asked right now.
    pub fn ready(self) -> bool {
        match self {
            Provider::ClaudeCode => cli::find().is_some(),
            p => keys::read(p).is_some(),
        }
    }
}

/// A file that goes with a message. Only its name is kept on disk.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct File {
    pub name: String,
    pub mime: String,
    #[serde(skip)]
    pub data: Option<Arc<Vec<u8>>>,
}

impl File {
    pub fn is_text(&self) -> bool {
        self.mime == "text/plain"
    }

    pub fn read(path: &Path) -> Result<File, &'static str> {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let ending = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        let mime = match ending.as_str() {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "webp" => "image/webp",
            "gif" => "image/gif",
            "pdf" => "application/pdf",
            _ => "text/plain",
        };
        let most = if mime == "text/plain" { MOST_TEXT } else { MOST_BYTES };
        let meta = std::fs::metadata(path).map_err(|_| k!("This file can't be read"))?;
        if !meta.is_file() {
            return Err(k!("Folders can't be attached"));
        }
        if meta.len() > most {
            return Err(k!("This file is too large"));
        }
        let data = std::fs::read(path).map_err(|_| k!("This file can't be read"))?;
        // Anything that isn't text would only confuse the assistant.
        if mime == "text/plain" && (data.contains(&0) || std::str::from_utf8(&data).is_err()) {
            return Err(k!("This kind of file can't be attached"));
        }
        Ok(File { name, mime: mime.into(), data: Some(Arc::new(data)) })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Turn {
    /// The user's; else the assistant's.
    pub mine: bool,
    pub text: String,
    pub files: Vec<File>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chat {
    pub title: String,
    pub at_ms: i64,
    pub turns: Vec<Turn>,
}

/// What a chat is called: how it began.
pub fn title(turns: &[Turn]) -> String {
    let Some(first) = turns.iter().find(|t| t.mine) else { return String::new() };
    let line = first.text.lines().map(str::trim).find(|l| !l.is_empty()).or(first.files.first().map(|f| f.name.as_str())).unwrap_or_default();
    if line.chars().count() <= TITLE {
        return line.into();
    }
    let cut: String = line.chars().take(TITLE - 1).collect();
    format!("{}\u{2026}", cut.trim_end())
}

/// `chat` put first among `all`, in place of what was number `was`.
pub fn keep(all: &mut Vec<Chat>, was: Option<usize>, chat: Chat) {
    if let Some(i) = was.filter(|i| *i < all.len()) {
        all.remove(i);
    }
    all.insert(0, chat);
    all.truncate(MOST);
}

/// Why there is no answer.
#[derive(Clone, Debug, PartialEq)]
pub enum Trouble {
    NoKey,
    Key,
    Quota,
    Rate,
    Model,
    Busy,
    Offline,
    Blocked,
    Empty,
    /// Claude Code's own sign-in has run out.
    SignIn,
    /// Claude Code is only given text.
    TextOnly,
    Other(String),
}

impl Trouble {
    pub fn words(&self) -> String {
        use crate::i18n::tr;
        match self {
            Trouble::NoKey => tr("A key is needed first"),
            Trouble::Key => tr("The key wasn't accepted"),
            Trouble::Quota => tr("This account's limit is used up"),
            Trouble::Rate => tr("Too many questions at once. Try again in a minute."),
            Trouble::Model => tr("This model isn't open to your account"),
            Trouble::Busy => tr("The service is busy. Try again in a moment."),
            Trouble::Offline => tr("No connection"),
            Trouble::Blocked => tr("The assistant declined to answer this"),
            Trouble::Empty => tr("No answer came"),
            Trouble::SignIn => tr("Claude Code needs signing in again: run claude in a terminal"),
            Trouble::TextOnly => tr("Claude Code takes only text files here"),
            Trouble::Other(s) => return s.clone(),
        }
        .into()
    }
}

/// From the threads that ask, and from the file dialog and drops.
#[derive(Clone, Debug)]
pub enum News {
    Piece { run: u64, text: String },
    Done { run: u64, trouble: Option<Trouble> },
    /// A new key was tried; an accepted one has been kept.
    Checked { provider: Provider, trouble: Option<Trouble> },
    Files(Vec<String>),
    /// Files are held over the chat, or no longer.
    Over(bool),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mine(text: &str) -> Turn {
        Turn { mine: true, text: text.into(), ..Turn::default() }
    }

    #[test]
    fn a_chat_is_called_what_it_began_with() {
        assert_eq!(title(&[mine("\n  Hello there\nmore")]), "Hello there");
        assert_eq!(title(&[mine(&"ü".repeat(60))]).chars().count(), TITLE);
        assert_eq!(title(&[Turn { files: vec![File { name: "a.pdf".into(), ..File::default() }], ..mine("") }]), "a.pdf");
        assert_eq!(title(&[]), "");
    }

    #[test]
    fn the_newest_chat_is_first_and_the_oldest_goes() {
        let chat = |t: &str| Chat { title: t.into(), ..Chat::default() };
        let mut all = Vec::new();
        (0..MOST + 3).for_each(|i| keep(&mut all, None, chat(&i.to_string())));
        assert_eq!((all.len(), all[0].title.as_str()), (MOST, "32"));
        keep(&mut all, Some(5), chat("again"));
        assert_eq!((all.len(), all[0].title.as_str(), all[1].title.as_str()), (MOST, "again", "32"));
    }

    #[test]
    fn only_what_an_assistant_can_read_is_attached() {
        let dir = std::env::temp_dir().join(format!("cyexsdock-attach-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let put = |n: &str, b: &[u8]| {
            let p = dir.join(n);
            std::fs::write(&p, b).unwrap();
            p
        };
        assert!(File::read(&put("a.txt", b"hi")).unwrap().is_text());
        assert_eq!(File::read(&put("a.PNG", b"\x89PNG")).unwrap().mime, "image/png");
        assert!(File::read(&put("a.bin", b"MZ\0\0")).is_err());
        assert!(File::read(&put("big.txt", &vec![b'a'; MOST_TEXT as usize + 1])).is_err());
        assert!(File::read(&dir).is_err());
        // The contents never reach the disk again.
        let kept = serde_json::to_string(&File::read(&dir.join("a.txt")).unwrap()).unwrap();
        assert!(!kept.contains("data"), "{kept}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
