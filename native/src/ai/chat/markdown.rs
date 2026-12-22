//! The Markdown assistants write, as blocks of text, and those laid out by
//! DirectWrite. An answer still arriving may stop anywhere: what isn't closed
//! yet counts as closed at the end.

use std::ops::Range;

use windows::Win32::Graphics::DirectWrite::{DWRITE_FONT_STYLE_ITALIC, DWRITE_FONT_WEIGHT, DWRITE_HIT_TEST_METRICS, DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE, IDWriteTextLayout};
use windows::core::w;

use crate::layout::RectF;
use crate::ui::edit::to_utf16;
use crate::ui::painter::{Painter, TextStyle};

#[derive(Clone, Debug, PartialEq)]
pub enum Look {
    Bold,
    Italic,
    Struck,
    Code,
    Link(String),
}

/// Words, and how parts of them look.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rich {
    pub text: String,
    pub looks: Vec<(Range<usize>, Look)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    /// `mark`: a list's bullet or number; `depth`: how far it is set in.
    Text { rich: Rich, head: u8, mark: Option<String>, depth: usize, quote: bool },
    Code { lang: String, text: String },
    Rule,
}

/// The end of what `open` begins in `s` (without the mark itself).
fn closed(s: &str, mark: &str) -> Option<usize> {
    s.find(mark).filter(|i| *i > 0)
}

fn word_before(out: &Rich) -> bool {
    out.text.chars().next_back().is_some_and(char::is_alphanumeric)
}

/// `inner`, looking like `look`, added to `out`.
fn within(out: &mut Rich, inner: &str, look: Look) {
    let from = out.text.len();
    if look == Look::Code { out.text.push_str(inner) } else { inline(inner, out) }
    out.looks.push((from..out.text.len(), look));
}

fn is_link(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

/// Reads the marks inside a line into `out`.
fn inline(s: &str, out: &mut Rich) {
    let mut i = 0;
    while let Some(c) = s[i..].chars().next() {
        let rest = &s[i..];
        let next = rest[c.len_utf8()..].chars().next();
        match c {
            '\\' if next.is_some_and(|n| n.is_ascii_punctuation()) => {
                out.text.extend(next);
                i += 2;
                continue;
            }
            '`' => {
                let ticks = rest.len() - rest.trim_start_matches('`').len();
                let inner = &rest[ticks..];
                if let Some(end) = closed(inner, &rest[..ticks]) {
                    within(out, inner[..end].trim(), Look::Code);
                    i += 2 * ticks + end;
                    continue;
                }
            }
            '*' | '~' | '_' => {
                let double = [("**", Look::Bold), ("__", Look::Bold), ("~~", Look::Struck)].into_iter().find(|(m, _)| rest.starts_with(m));
                if let Some((mark, look)) = double.filter(|(m, _)| *m != "__" || !word_before(out)) {
                    let inner = &rest[2..];
                    if inner.starts_with(|c: char| !c.is_whitespace() && c != '*') {
                        // Not closed: still being written.
                        let end = closed(inner, mark).unwrap_or(inner.len());
                        within(out, &inner[..end], look);
                        i += (2 + end + 2).min(rest.len());
                        continue;
                    }
                } else if double_free(rest) && c != '~' && !(c == '_' && word_before(out)) && next.is_some_and(|n| !n.is_whitespace()) {
                    let inner = &rest[1..];
                    let end = inner.match_indices(c).map(|(e, _)| e).find(|e| {
                        let after = inner[e + 1..].chars().next();
                        !inner[..*e].ends_with([' ', c]) && after != Some(c) && !(c == '_' && after.is_some_and(char::is_alphanumeric))
                    });
                    if let Some(end) = end.filter(|e| *e > 0) {
                        within(out, &inner[..end], Look::Italic);
                        i += end + 2;
                        continue;
                    }
                }
            }
            '[' => {
                let parts = rest[1..].split_once("](").and_then(|(name, after)| Some((name, after.split_once(')')?.0)));
                if let Some((name, url)) = parts.filter(|(n, u)| !n.contains('[') && is_link(u)) {
                    within(out, name, Look::Link(url.split_whitespace().next().unwrap_or(url).into()));
                    i += name.len() + url.len() + 4;
                    continue;
                }
            }
            'h' if is_link(rest) && !word_before(out) => {
                let end = rest.find(|c: char| c.is_whitespace() || "<>\"`".contains(c)).unwrap_or(rest.len());
                let url = rest[..end].trim_end_matches(['.', ',', ')', ';', ':', '!', '?', '*']);
                let from = out.text.len();
                out.text.push_str(url);
                out.looks.push((from..out.text.len(), Look::Link(url.into())));
                i += url.len();
                continue;
            }
            _ => {}
        }
        out.text.push(c);
        i += c.len_utf8();
    }
}

/// One mark, not two.
fn double_free(s: &str) -> bool {
    let mut c = s.chars();
    c.next() != c.next()
}

fn rich(s: &str) -> Rich {
    let mut r = Rich::default();
    inline(s, &mut r);
    r
}

/// "- text" or "3. text": the mark, and what follows.
fn item(line: &str) -> Option<(String, &str)> {
    if let Some(rest) = ["- ", "* ", "+ "].iter().find_map(|m| line.strip_prefix(m)) {
        return Some(("\u{2022}".into(), rest.trim_start()));
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let rest = line[digits..].strip_prefix(['.', ')'])?;
    (1..=3).contains(&digits).then(|| rest.strip_prefix(' ')).flatten().map(|r| (format!("{}.", &line[..digits]), r.trim_start()))
}

/// A table as evenly spaced text.
fn table(rows: &[&str]) -> String {
    let cells: Vec<Vec<String>> = rows
        .iter()
        .map(|r| r.trim().trim_matches('|').split('|').map(|c| rich(c.trim()).text).collect::<Vec<_>>())
        .filter(|r| !r.iter().all(|c| !c.is_empty() && c.chars().all(|c| c == '-' || c == ':')))
        .collect();
    let wide = |i: usize| cells.iter().filter_map(|r| r.get(i)).map(|c| c.chars().count()).max().unwrap_or(0);
    let line = |r: &Vec<String>| r.iter().enumerate().map(|(i, c)| format!("{c:<w$}", w = wide(i))).collect::<Vec<_>>().join("  ").trim_end().to_string();
    cells.iter().map(line).collect::<Vec<_>>().join("\n")
}

pub fn blocks(s: &str) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    // The paragraph or list item being read: its lines are joined at the end.
    let mut open: Option<(String, Option<String>, usize, bool)> = None;
    let close = |open: &mut Option<(String, Option<String>, usize, bool)>, out: &mut Vec<Block>| {
        if let Some((text, mark, depth, quote)) = open.take() {
            out.push(Block::Text { rich: rich(&text), head: 0, mark, depth, quote });
        }
    };
    let mut lines = s.lines().peekable();
    while let Some(line) = lines.next() {
        let t = line.trim();
        let depth = ((line.len() - line.trim_start().len()) / 2).min(3);
        if let Some(lang) = t.strip_prefix("```") {
            close(&mut open, &mut out);
            let set_in = line.len() - line.trim_start().len();
            let mut code: Vec<&str> = Vec::new();
            for l in lines.by_ref().take_while(|l| l.trim() != "```") {
                code.push(l.get(set_in..).filter(|_| l[..set_in].trim().is_empty()).unwrap_or(l));
            }
            out.push(Block::Code { lang: lang.trim().into(), text: code.join("\n") });
        } else if t.is_empty() {
            close(&mut open, &mut out);
        } else if t.len() >= 3 && ["-", "*", "_"].iter().any(|m| t.replace(' ', "").replace(m, "").is_empty()) {
            close(&mut open, &mut out);
            out.push(Block::Rule);
        } else if let Some(h) = Some(t.bytes().take_while(|b| *b == b'#').count()).filter(|h| (1..=6).contains(h) && t[*h..].starts_with(' ')) {
            close(&mut open, &mut out);
            out.push(Block::Text { rich: rich(t[h..].trim()), head: h as u8, mark: None, depth: 0, quote: false });
        } else if t.starts_with('|') && t.len() > 1 {
            close(&mut open, &mut out);
            let mut rows = vec![t];
            while let Some(r) = lines.next_if(|l| l.trim().starts_with('|')) {
                rows.push(r.trim());
            }
            out.push(Block::Code { lang: String::new(), text: table(&rows) });
        } else if let Some(q) = t.strip_prefix('>') {
            let q = q.trim();
            match &mut open {
                Some((text, _, _, true)) => *text = format!("{text}\n{q}"),
                _ => {
                    close(&mut open, &mut out);
                    open = Some((q.into(), None, 0, true));
                }
            }
        } else if let Some((mark, rest)) = item(t) {
            close(&mut open, &mut out);
            open = Some((rest.into(), Some(mark), depth, false));
        } else if let Some((text, _, _, _)) = &mut open {
            *text = format!("{text}\n{t}");
        } else {
            // Set in under a list: still belongs to its item.
            open = Some((t.into(), None, if matches!(out.last(), Some(Block::Text { mark: Some(_), .. } | Block::Code { .. })) { depth } else { 0 }, false));
        }
    }
    close(&mut open, &mut out);
    out
}

/// `text`'s part `r` as DirectWrite counts it.
fn range(text: &str, r: &Range<usize>) -> DWRITE_TEXT_RANGE {
    let from = to_utf16(text, r.start);
    DWRITE_TEXT_RANGE { startPosition: from, length: to_utf16(text, r.end) - from }
}

pub fn size_of(lines: &IDWriteTextLayout) -> (f32, f32) {
    let mut m = DWRITE_TEXT_METRICS::default();
    let _ = unsafe { lines.GetMetrics(&mut m) };
    (m.widthIncludingTrailingWhitespace, m.height)
}

/// Where the part `r` of `text` shows, from the lines' corner.
pub fn places(lines: &IDWriteTextLayout, text: &str, r: &Range<usize>) -> Vec<RectF> {
    let r = range(text, r);
    let mut found = [DWRITE_HIT_TEST_METRICS::default(); 16];
    let mut n = 0;
    let _ = unsafe { lines.HitTestTextRange(r.startPosition, r.length, 0.0, 0.0, Some(&mut found), &mut n) };
    found.iter().take(n as usize).map(|m| RectF { x: m.left, y: m.top, w: m.width, h: m.height }).collect()
}

/// `rich` in lines `w` wide.
pub fn lay_out(p: &Painter, rich: &Rich, w: f32, st: &TextStyle) -> Option<IDWriteTextLayout> {
    let lines = p.lines(&rich.text, w, st)?;
    for (at, look) in &rich.looks {
        let r = range(&rich.text, at);
        unsafe {
            let _ = match look {
                Look::Bold => lines.SetFontWeight(DWRITE_FONT_WEIGHT(650), r),
                Look::Italic => lines.SetFontStyle(DWRITE_FONT_STYLE_ITALIC, r),
                Look::Struck => lines.SetStrikethrough(true, r),
                Look::Link(_) => lines.SetUnderline(true, r),
                Look::Code => lines.SetFontFamilyName(w!("Consolas"), r).and_then(|_| lines.SetFontSize(st.size - 0.5, r)),
            };
        }
    }
    Some(lines)
}

/// Code in lines `w` wide.
pub fn lay_out_code(p: &Painter, text: &str, w: f32, size: f32) -> Option<IDWriteTextLayout> {
    let whole = Rich { text: text.into(), looks: vec![(0..text.len(), Look::Code)] };
    lay_out(p, &whole, w, &TextStyle { size, ..TextStyle::default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn looks(s: &str) -> (String, Vec<(String, Look)>) {
        let r = rich(s);
        let l = r.looks.iter().map(|(at, l)| (r.text[at.clone()].to_string(), l.clone())).collect();
        (r.text, l)
    }

    #[test]
    fn marks_inside_a_line_become_looks() {
        assert_eq!(looks("a **b** and `c*d*`"), ("a b and c*d*".into(), vec![("b".into(), Look::Bold), ("c*d*".into(), Look::Code)]));
        assert_eq!(looks("**a *b* ş**"), ("a b ş".into(), vec![("b".into(), Look::Italic), ("a b ş".into(), Look::Bold)]));
        assert_eq!(looks("~~x~~").1, [("x".into(), Look::Struck)]);
        assert_eq!(looks("see [this](https://a.b/c) now"), ("see this now".into(), vec![("this".into(), Look::Link("https://a.b/c".into()))]));
        assert_eq!(looks("go to https://a.b/c.").1, [("https://a.b/c".into(), Look::Link("https://a.b/c".into()))]);
    }

    #[test]
    fn what_only_looks_like_a_mark_stays() {
        for s in ["2 * 3 * 4", "snake_case_name", "a_b", "5 ** 2", "[x] done", "`open", "~", "*", "**", "_", "[a](javascript:x)", "[a](", "\\"] {
            assert_eq!(looks(s), (s.into(), vec![]), "{s}");
        }
        assert_eq!(looks(r"\*not\*").0, "*not*");
    }

    #[test]
    fn an_answer_that_is_still_arriving_reads_well_wherever_it_stops() {
        assert_eq!(looks("so **impor"), ("so impor".into(), vec![("impor".into(), Look::Bold)]));
        assert_eq!(blocks("```rust\nfn a"), [Block::Code { lang: "rust".into(), text: "fn a".into() }]);
        let all = "# Baş\n\n1. **bir** `iki`\n   ```c\n   x\n   ```\n- [ş](https://a.b) *ü*\n\n| a | b |\n|---|:-:|\n| ğ | __c__ |\n> alıntı\n---\nson ~~x~~ \\* 🙂";
        for (i, _) in all.char_indices() {
            for b in blocks(&all[..i]) {
                if let Block::Text { rich, .. } = b {
                    assert!(rich.looks.iter().all(|(r, _)| rich.text.get(r.clone()).is_some()));
                }
            }
        }
    }

    #[test]
    fn blocks_are_told_apart() {
        let text = |s: &str, head, mark: Option<&str>, depth, quote| Block::Text { rich: rich(s), head, mark: mark.map(String::from), depth, quote };
        assert_eq!(
            blocks("## Title\nfirst\nsecond\n\n- one\n  - two\n10) ten\n> said\n> so\n***\nend"),
            [
                text("Title", 2, None, 0, false),
                text("first\nsecond", 0, None, 0, false),
                text("one", 0, Some("\u{2022}"), 0, false),
                text("two", 0, Some("\u{2022}"), 1, false),
                text("ten", 0, Some("10."), 0, false),
                text("said\nso", 0, None, 0, true),
                Block::Rule,
                text("end", 0, None, 0, false),
            ]
        );
        assert_eq!(blocks("2026. yıl"), [text("2026. yıl", 0, None, 0, false)], "a year is no list");
    }

    #[test]
    fn code_keeps_its_lines_and_a_table_its_columns() {
        assert_eq!(blocks("- a\n  ```\n  x\n    y\n  ```")[1], Block::Code { lang: String::new(), text: "x\n  y".into() });
        assert_eq!(blocks("| a | bbb |\n|---|---|\n| cc | **d** |"), [Block::Code { lang: String::new(), text: "a   bbb\ncc  d".into() }]);
    }
}
