//! Asking Claude Code, when it is installed: the user's own sign-in there,
//! no key here. It is given no tools and none of its settings.

use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::Value;

use super::api::{Out, words};
use super::{Trouble, Turn};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn find() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(r".local\bin"));
    let path = std::env::var_os("PATH").unwrap_or_default();
    home.into_iter().chain(std::env::split_paths(&path)).filter(|d| d.is_absolute()).map(|d| d.join("claude.exe")).find(|f| f.is_file())
}

/// The chat as one text: Claude Code is asked anew each time.
fn prompt(turns: &[Turn]) -> String {
    let Some((last, before)) = turns.split_last() else { return String::new() };
    let before: Vec<String> = before.iter().filter(|t| !t.text.trim().is_empty()).map(|t| format!("{}: {}", if t.mine { "User" } else { "Assistant" }, words(t))).collect();
    if before.is_empty() {
        return words(last);
    }
    format!("Conversation so far:\n\n{}\n\nReply to the user's latest message:\n{}", before.join("\n\n"), words(last))
}

enum Said {
    Text(String),
    Failed(Trouble),
    Nothing,
}

fn line(s: &str) -> Said {
    let Ok(v) = serde_json::from_str::<Value>(s) else { return Said::Nothing };
    let e = &v["event"];
    if e["type"] == "content_block_delta" && e["delta"]["type"] == "text_delta" {
        return Said::Text(e["delta"]["text"].as_str().unwrap_or_default().into());
    }
    if v["type"] == "result" && v["is_error"] == true {
        let why = v["result"].as_str().unwrap_or_default();
        let low = why.to_ascii_lowercase();
        return Said::Failed(if low.contains("limit") {
            Trouble::Quota
        } else if low.contains("authenticat") || low.contains("/login") {
            Trouble::SignIn
        } else if why.is_empty() {
            Trouble::Empty
        } else {
            Trouble::Other(why.chars().take(200).collect())
        });
    }
    Said::Nothing
}

pub fn ask<F: FnMut(String)>(turns: &[Turn], system: &str, model: &str, stop: &AtomicBool, out: &mut Out<F>) -> Result<(), Trouble> {
    if turns.iter().any(|t| t.files.iter().any(|f| f.data.is_some() && !f.is_text())) {
        return Err(Trouble::TextOnly);
    }
    let exe = find().ok_or(Trouble::NoKey)?;
    let mut child = Command::new(exe)
        .args(["-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages", "--model", model])
        .args(["--tools", "", "--no-session-persistence", "--setting-sources", "local", "--strict-mcp-config", "--disable-slash-commands", "--system-prompt", system])
        .current_dir(std::env::temp_dir())
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| Trouble::Other(e.to_string()))?;
    let (stdin, stdout) = (child.stdin.take(), child.stdout.take());
    let over = AtomicBool::new(false);
    std::thread::scope(|s| {
        // Stopped by the user: it is ended, which ends the reading below too.
        s.spawn(|| {
            while !over.load(Ordering::Relaxed) {
                if stop.load(Ordering::Relaxed) {
                    let _ = child.kill();
                    break;
                }
                std::thread::sleep(Duration::from_millis(60));
            }
            let _ = child.wait();
        });
        if let Some(mut i) = stdin {
            let _ = i.write_all(prompt(turns).as_bytes());
        }
        let mut res = Ok(());
        for l in stdout.into_iter().flat_map(|o| BufReader::new(o).lines()) {
            let Ok(l) = l else { break };
            match line(&l) {
                Said::Text(t) => out.add(&t),
                Said::Failed(t) => res = Err(t),
                Said::Nothing => {}
            }
        }
        over.store(true, Ordering::Relaxed);
        res
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(mine: bool, text: &str) -> Turn {
        Turn { mine, text: text.into(), ..Turn::default() }
    }

    #[test]
    fn the_chat_so_far_goes_along() {
        assert_eq!(prompt(&[turn(true, "Hi")]), "Hi");
        assert_eq!(prompt(&[turn(true, "Hi"), turn(false, "Hello"), turn(true, "Why?")]), "Conversation so far:\n\nUser: Hi\n\nAssistant: Hello\n\nReply to the user's latest message:\nWhy?");
    }

    #[test]
    fn its_lines_are_understood() {
        assert!(matches!(line(r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Hi"}}}"#), Said::Text(t) if t == "Hi"));
        assert!(matches!(line(r#"{"type":"result","is_error":true,"result":"You've hit your limit"}"#), Said::Failed(Trouble::Quota)));
        assert!(matches!(line(r#"{"type":"result","is_error":true,"result":"Failed to authenticate: OAuth session expired"}"#), Said::Failed(Trouble::SignIn)));
        assert!(matches!(line(r#"{"type":"result","is_error":false,"result":"Hi"}"#), Said::Nothing));
        assert!(matches!(line("warning"), Said::Nothing));
    }

    #[test]
    #[ignore = "asks the Claude Code on this PC"]
    fn live_claude_code_answers() {
        let mut got = String::new();
        let mut out = Out::new(|s| got.push_str(&s));
        let res = ask(&[turn(true, "Reply with the single word: pong")], "Be brief.", "sonnet", &AtomicBool::new(false), &mut out);
        out.flush();
        assert_eq!(res, Ok(()));
        assert!(got.to_lowercase().contains("pong"), "{got}");
    }
}
