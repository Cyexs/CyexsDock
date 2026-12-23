//! The chat as it shows in the AI tab: the line to ask in under the
//! assistants, the talk itself, earlier chats, and choosing who to ask.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::DirectWrite::IDWriteTextLayout;
use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_SHIFT};

use super::markdown::{self, Block, Look, lay_out, lay_out_code, places, size_of};
use super::{Chat, File, MOST_FILES, News, Provider, Trouble, Turn, api, keep, keys, title};
use crate::calendar::panel::on_accent;
use crate::clipboard::imaging::to_png;
use crate::clipboard::panel::{now_unix_ms, relative_time, tick_ms};
use crate::clipboard::watch::{self, Captured, Payload};
use crate::config::{Config, Rgba, data_dir};
use crate::controls::system;
use crate::events::AppEvent;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::panels::Ctx;
use crate::popups::PopupKind;
use crate::settings::edit::{save_key, toml_string};
use crate::ui::brand::Brands;
use crate::ui::field::Field;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::ui::textbox::{TextBox, held};
use crate::{kept, log};

/// The line to ask in, under the assistants, and its room.
pub const BAR_H: f32 = 36.0;
pub const BAR_ROOM: f32 = BAR_H + 8.0;
/// How much higher than other tabs a chat is.
pub const TALL: f32 = 190.0;

const HEAD_H: f32 = 30.0;
const GAP: f32 = 8.0;
const TEXT: f32 = 13.5;
const CODE: f32 = 12.0;
/// The box to write in grows up to this much text.
const MOST_WRITTEN: f32 = 92.0;
const BUTTON: f32 = 30.0;
const CHIP_H: f32 = 24.0;
/// Between two messages, and between the parts of one.
const TURN_GAP: f32 = 16.0;
const PART_GAP: f32 = 8.0;
const BUBBLE_PAD: f32 = 11.0;
const CODE_HEAD: f32 = 24.0;
const ROW_H: f32 = 40.0;
const WHEEL_STEP: f32 = 60.0;
const DOTS_MS: u32 = 60;
/// How long "copied" and what couldn't be attached show.
const SAID_MS: u64 = 2500;
const MAX_KEY: usize = 400;
const CTRL_V: char = '\u{16}';
const ESC: char = '\u{1b}';
const WARN: Rgba = Rgba(0xFF, 0xB4, 0x54, 0xFF);

const GLYPH_BACK: char = '\u{E76B}';
const GLYPH_DOWN: char = '\u{E70D}';
const GLYPH_NEW: char = '\u{E710}';
const GLYPH_CHATS: char = '\u{E81C}';
const GLYPH_CLOSE: char = '\u{E711}';
const GLYPH_ATTACH: char = '\u{E723}';
const GLYPH_SEND: char = '\u{E74A}';
const GLYPH_STOP: char = '\u{E71A}';
const GLYPH_COPY: char = '\u{E8C8}';
const GLYPH_DONE: char = '\u{E73E}';
const GLYPH_DELETE: char = '\u{E74D}';
const GLYPH_WARN: char = '\u{E7BA}';
const GLYPH_FILE: char = '\u{E8A5}';
const GLYPH_PICTURE: char = '\u{E8B9}';

/// What the empty chat offers to do with the clipboard's text: the button,
/// and what is asked.
const OFFERS: [(&str, &str); 3] = [
    (k!("Explain what I copied"), k!("Explain this briefly:")),
    (k!("Translate what I copied"), k!("Translate this into my language:")),
    (k!("Correct what I copied"), k!("Correct the spelling and grammar, and give only the corrected text:")),
];

#[derive(Clone, Debug, PartialEq)]
pub enum ChatAction {
    /// From the line under the assistants into the chat.
    Open,
    Back,
    Close,
    New,
    Chats,
    OpenChat(usize),
    DeleteChat(usize),
    Setup,
    Pick(Provider),
    GetKey,
    SaveKey,
    RemoveKey(Provider),
    KeyField,
    Send,
    Stop,
    Again,
    Offer(usize),
    Attach,
    Unattach(usize),
    Copy(usize),
    CopyCode(usize, usize),
    Link(String),
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Page {
    /// The assistants' tiles, with the line to ask in under them.
    #[default]
    Tiles,
    Talk,
    Chats,
    Setup,
}

enum Drawn {
    Words { lines: IDWriteTextLayout, mark: Option<String>, quote: bool, size: f32, links: Vec<(RectF, String)>, code: Vec<RectF> },
    Code { lines: IDWriteTextLayout, lang: String, text: String },
    Rule,
}

/// A part of a message, placed from the message's corner.
struct Part {
    r: RectF,
    drawn: Drawn,
}

/// A message laid out: again only when it has grown or the width changed.
#[derive(Default)]
struct Laid {
    of: Option<(usize, f32)>,
    parts: Vec<Part>,
    w: f32,
    h: f32,
}

pub struct Talk {
    page: Page,
    provider: Provider,
    ready: [bool; 4],
    turns: Vec<Turn>,
    laid: Vec<Laid>,
    chats: Vec<Chat>,
    /// Which of `chats` this one is.
    at: Option<usize>,
    kept_in: Option<PathBuf>,
    /// The answer on its way, and how to end it.
    run: Option<(u64, Arc<AtomicBool>)>,
    runs: u64,
    trouble: Option<Trouble>,
    text: TextBox,
    files: Vec<File>,
    /// Something to say for a moment, over the box.
    said: Option<(String, u64)>,
    copied: Option<(ChatAction, u64)>,
    key: Field,
    checking: bool,
    scroll: f32,
    /// Follows the answer down as it grows.
    follow: bool,
    written_in: RectF,
    over_box: bool,
    dropping: bool,
    open: bool,
    popups: Vec<PopupKind>,
    brands: Brands,
}

impl Default for Talk {
    fn default() -> Self {
        Talk {
            page: Page::Tiles,
            provider: Provider::Gemini,
            ready: [false; 4],
            turns: Vec::new(),
            laid: Vec::new(),
            chats: Vec::new(),
            at: None,
            kept_in: None,
            run: None,
            runs: 0,
            trouble: None,
            text: TextBox::default(),
            files: Vec::new(),
            said: None,
            copied: None,
            key: Field::with_room(MAX_KEY),
            checking: false,
            scroll: 0.0,
            follow: true,
            written_in: RectF::default(),
            over_box: false,
            dropping: false,
            open: false,
            popups: Vec::new(),
            brands: Brands::default(),
        }
    }
}

fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

fn style(size: f32, weight: u16, color: Rgba) -> TextStyle {
    TextStyle { size, weight, color, ..TextStyle::default() }
}

fn index(p: Provider) -> usize {
    Provider::ALL.iter().position(|x| *x == p).unwrap_or(0)
}

/// The part of `r` that shows in `view`, for clicks.
fn seen(r: RectF, view: RectF) -> Option<RectF> {
    let (top, bottom) = (r.y.max(view.y), (r.y + r.h).min(view.y + view.h));
    (bottom - top > 2.0).then_some(RectF { y: top, h: bottom - top, ..r })
}

fn hit(hits: &mut Vec<HitRegion>, rect: RectF, a: ChatAction) {
    hits.push(HitRegion { rect, action: Action::Chat(a), drag: false });
}

/// Something moves only when Windows' animations are on.
fn dots(p: &mut Painter, x: f32, y: f32) {
    let c = p.theme.subtext;
    let t = tick_ms() as f32 / 1000.0;
    for i in 0..3 {
        let wave = if crate::ui::hover::animations_on() { ((t * 5.0 - i as f32 * 0.9).sin() + 1.0) / 2.0 } else { 0.6 };
        p.circle(x + 5.0 + i as f32 * 12.0, y - 2.0 * wave, 3.2, faint(c, (0x50 as f32 + 0xA0 as f32 * wave) as u8));
    }
}

/// A round button with a glyph.
fn round(p: &mut Painter, hits: &mut Vec<HitRegion>, r: RectF, glyph: char, color: Rgba, a: ChatAction) {
    p.icon(glyph, r, 13.0, color);
    p.light_as(r, r.h / 2.0);
    hit(hits, r, a);
}

/// A button as wide as its words; returns its width.
fn pill(p: &mut Painter, hits: &mut Vec<HitRegion>, x: f32, y: f32, words: &str, strong: bool, a: ChatAction) -> f32 {
    let (text, accent) = (p.theme.text, p.theme.accent);
    let st = TextStyle { align: Align::Center, ..style(12.0, 600, if strong { on_accent(accent) } else { text }) };
    let w = p.text_width(words, &st).ceil() + 26.0;
    let r = RectF { x, y, w, h: 28.0 };
    p.round_rect(r, 14.0, if strong { accent } else { faint(text, 0x1C) });
    p.text(words, r, &st);
    hit(hits, r, a);
    w
}

/// The user's words, as wide as they need.
fn lay_out_mine(p: &Painter, t: &Turn, w: f32) -> Laid {
    let room = w * 0.8 - 2.0 * BUBBLE_PAD;
    let mut laid = Laid { w: 0.0, ..Laid::default() };
    if !t.text.is_empty()
        && let Some(lines) = p.lines(&t.text, room, &style(TEXT, 400, p.theme.text))
    {
        let (tw, th) = size_of(&lines);
        laid.w = tw.min(room).ceil() + 1.0;
        laid.parts.push(Part { r: RectF { x: 0.0, y: 0.0, w: laid.w, h: th }, drawn: Drawn::Words { lines, mark: None, quote: false, size: TEXT, links: Vec::new(), code: Vec::new() } });
        laid.h = th;
    }
    if !t.files.is_empty() {
        let y = if laid.h > 0.0 { laid.h + 6.0 } else { 0.0 };
        laid.h = y + CHIP_H;
        laid.w = laid.w.max(files_width(p, &t.files).min(room));
    }
    laid
}

fn lay_out_answer(p: &Painter, text: &str, w: f32) -> Laid {
    let mut laid = Laid { w, ..Laid::default() };
    let color = p.theme.text;
    let mut after_item = false;
    for b in markdown::blocks(text) {
        let is_item = matches!(&b, Block::Text { mark: Some(_), .. });
        let gap = if laid.parts.is_empty() { 0.0 } else if is_item && after_item { 3.0 } else { PART_GAP };
        after_item = is_item;
        let y = laid.h + gap;
        let (r, drawn) = match b {
            Block::Text { rich, head, mark, depth, quote } => {
                let size = match head {
                    0 => TEXT,
                    1 => 18.0,
                    2 => 16.0,
                    _ => 14.5,
                };
                let set_in = depth as f32 * 18.0 + if mark.is_some() { 20.0 } else if quote { 14.0 } else { 0.0 };
                let st = style(size, if head > 0 { 650 } else { 400 }, color);
                let Some(lines) = lay_out(p, &rich, w - set_in, &st) else { continue };
                let mut links = Vec::new();
                let mut code = Vec::new();
                for (at, look) in &rich.looks {
                    match look {
                        Look::Link(url) => links.extend(places(&lines, &rich.text, at).into_iter().map(|r| (r, url.clone()))),
                        Look::Code => code.extend(places(&lines, &rich.text, at)),
                        _ => {}
                    }
                }
                let h = size_of(&lines).1;
                (RectF { x: set_in, y, w: w - set_in, h }, Drawn::Words { lines, mark, quote, size, links, code })
            }
            Block::Code { lang, text } => {
                let Some(lines) = lay_out_code(p, &text, w - 24.0, CODE) else { continue };
                let h = size_of(&lines).1 + CODE_HEAD + 12.0;
                (RectF { x: 0.0, y, w, h }, Drawn::Code { lines, lang, text })
            }
            Block::Rule => (RectF { x: 0.0, y, w, h: 1.0 }, Drawn::Rule),
        };
        laid.h = r.y + r.h;
        laid.parts.push(Part { r, drawn });
    }
    laid
}

fn chip_width(p: &Painter, name: &str) -> f32 {
    (p.text_width(name, &style(11.5, 500, p.theme.text)).ceil() + 47.0).min(180.0)
}

fn files_width(p: &Painter, files: &[File]) -> f32 {
    files.iter().map(|f| chip_width(p, &f.name) + 6.0).sum::<f32>() - 6.0
}

impl Talk {
    pub fn showing(&self) -> bool {
        self.page != Page::Tiles
    }

    /// The room it wants beyond that of other tabs.
    pub fn extra_height(&self, cfg: &Config) -> f32 {
        match (cfg.ai.chat, self.page) {
            (false, _) => 0.0,
            (_, Page::Tiles) => BAR_ROOM,
            _ => TALL,
        }
    }

    pub fn on_open(&mut self, ctx: &mut Ctx) {
        self.open = true;
        if !ctx.cfg.ai.chat {
            self.page = Page::Tiles;
            return;
        }
        if self.kept_in.is_none() {
            self.load(data_dir().join("chats.json"));
        }
        self.look_for_keys(&ctx.cfg.ai.provider);
        self.tell_drops();
    }

    pub fn on_close(&mut self) {
        self.open = false;
        self.text.keys.release();
        self.key.release();
        self.dropping = false;
        self.tell_drops();
    }

    /// Files dropped on the island come here only while a chat shows.
    fn tell_drops(&self) {
        crate::shelf::drop::set_chat(self.open && self.page == Page::Talk);
    }

    fn load(&mut self, file: PathBuf) {
        self.chats = kept::load(&file);
        self.kept_in = Some(file);
    }

    /// Who can be asked, and who is: the chosen one, else the first ready.
    fn look_for_keys(&mut self, chosen: &str) {
        self.ready = Provider::ALL.map(Provider::ready);
        let first = Provider::ALL.into_iter().find(|p| self.ready[index(*p)]);
        self.provider = Provider::from_id(chosen).or(first).unwrap_or(Provider::Gemini);
    }

    fn go_to(&mut self, page: Page) {
        self.page = page;
        self.scroll = 0.0;
        self.follow = true;
        self.said = None;
        self.key.release();
        if page != Page::Talk {
            self.text.keys.release();
        }
        self.tell_drops();
    }

    /// The talk, ready to write in; without a key, first the place for one.
    fn go_to_talk(&mut self, hwnd: HWND) {
        if self.ready[index(self.provider)] {
            self.go_to(Page::Talk);
            self.text.keys.focus(hwnd);
        } else {
            self.go_to(Page::Setup);
            if self.provider != Provider::ClaudeCode {
                self.key.focus(hwnd);
            }
        }
    }

    fn save(&mut self) {
        if self.turns.is_empty() {
            return;
        }
        let chat = Chat { title: title(&self.turns), at_ms: now_unix_ms(), turns: self.turns.clone() };
        keep(&mut self.chats, self.at, chat);
        self.at = Some(0);
        self.write_chats();
    }

    fn write_chats(&self) {
        if let Some(f) = &self.kept_in
            && let Err(e) = kept::save(f, &self.chats)
        {
            log::debug(&format!("keeping the chats failed: {e}"));
        }
    }

    fn send(&mut self, ctx: &Ctx) {
        let text = self.text.text().trim().to_string();
        if self.run.is_some() || (text.is_empty() && self.files.is_empty()) {
            return;
        }
        self.text.set("");
        self.turns.push(Turn { mine: true, text, files: std::mem::take(&mut self.files) });
        self.ask(ctx);
    }

    fn ask(&mut self, ctx: &Ctx) {
        self.runs += 1;
        let stop = Arc::new(AtomicBool::new(false));
        self.run = Some((self.runs, stop.clone()));
        self.trouble = None;
        self.follow = true;
        let turns = self.turns.clone();
        self.save();
        self.turns.push(Turn::default());
        api::send(api::Ask { provider: self.provider, turns, run: self.runs, stop }, ctx.tx.clone());
    }

    /// The answer is over: whole, stopped or failed.
    fn finish(&mut self) {
        self.run = None;
        if self.turns.last().is_some_and(|t| !t.mine && t.text.trim().is_empty()) {
            self.turns.pop();
        }
        self.save();
    }

    fn stop(&mut self) {
        if let Some((_, stop)) = &self.run {
            stop.store(true, Ordering::Relaxed);
            self.finish();
        }
    }

    fn again(&mut self, ctx: &Ctx) {
        if self.run.is_some() {
            return;
        }
        while self.turns.last().is_some_and(|t| !t.mine) {
            self.turns.pop();
        }
        if !self.turns.is_empty() {
            self.ask(ctx);
        }
    }

    fn start_new(&mut self) {
        self.stop();
        self.turns.clear();
        self.at = None;
        self.trouble = None;
        self.scroll = 0.0;
    }

    fn say(&mut self, words: String) {
        self.said = Some((words, tick_ms()));
    }

    fn attach(&mut self, f: Result<File, &'static str>) {
        match f {
            Ok(_) if self.files.len() >= MOST_FILES => self.say(trf("At most {} files", &[&MOST_FILES])),
            Ok(f) => self.files.push(f),
            Err(why) => self.say(tr(why).into()),
        }
    }

    fn copy(&mut self, text: &str, what: ChatAction, hwnd: HWND) {
        match watch::write(hwnd, Payload::Text(&text.replace('\n', "\r\n"))) {
            Ok(()) => self.copied = Some((what, tick_ms())),
            Err(e) => log::debug(&format!("copying an answer failed: {e}")),
        }
    }

    fn save_provider(&mut self, p: Provider) {
        self.provider = p;
        self.trouble = None;
        match save_key("ai", "provider", &toml_string(p.id())) {
            Ok(_) => crate::settings::window::reread(),
            Err(e) => log::debug(&e),
        }
    }

    fn try_key(&mut self, ctx: &Ctx) {
        let key = self.key.text.trim().to_string();
        if !key.is_empty() && !self.checking {
            self.checking = true;
            self.trouble = None;
            api::check(self.provider, key, ctx.tx.clone());
        }
    }

    pub fn on_action(&mut self, a: &ChatAction, ctx: &mut Ctx) -> bool {
        match a {
            ChatAction::Open => self.go_to_talk(ctx.hwnd),
            ChatAction::Back => {
                self.trouble = self.trouble.take().filter(|_| self.page == Page::Talk);
                match self.page {
                    Page::Chats | Page::Setup if self.ready[index(self.provider)] => self.go_to_talk(ctx.hwnd),
                    _ => self.go_to(Page::Tiles),
                }
            }
            ChatAction::Close => ctx.tx.send(AppEvent::CloseIsland),
            ChatAction::New => {
                self.start_new();
                self.go_to_talk(ctx.hwnd);
            }
            ChatAction::Chats => self.go_to(Page::Chats),
            ChatAction::OpenChat(i) => {
                if let Some(turns) = self.chats.get(*i).map(|c| c.turns.clone()) {
                    // The one still being answered stays as it is.
                    if self.at != Some(*i) {
                        // Ending it may keep it, first in the list.
                        let was = self.run.is_some() && self.at.is_none_or(|a| a > *i);
                        self.start_new();
                        self.at = Some(i + usize::from(was));
                        self.turns = turns;
                    }
                    self.go_to_talk(ctx.hwnd);
                }
            }
            ChatAction::DeleteChat(i) => {
                if *i < self.chats.len() {
                    if self.at == Some(*i) {
                        self.stop();
                        self.turns.clear();
                        self.trouble = None;
                        // Ending it put it first.
                        self.chats.remove(self.at.take().unwrap_or(*i));
                    } else {
                        self.chats.remove(*i);
                        self.at = self.at.map(|a| a - usize::from(a > *i));
                    }
                    self.write_chats();
                }
            }
            ChatAction::Setup => self.go_to(Page::Setup),
            ChatAction::Pick(p) => {
                self.save_provider(*p);
                self.key.text.clear();
                self.go_to_talk(ctx.hwnd);
            }
            ChatAction::GetKey => system::open(self.provider.key_page()),
            ChatAction::KeyField => self.key.focus(ctx.hwnd),
            ChatAction::SaveKey => self.try_key(ctx),
            ChatAction::RemoveKey(p) => {
                if let Err(e) = keys::remove(*p) {
                    log::debug(&format!("removing a key failed: {}", e.code()));
                }
                self.ready[index(*p)] = p.ready();
            }
            ChatAction::Send => self.send(ctx),
            ChatAction::Stop => self.stop(),
            ChatAction::Again => self.again(ctx),
            ChatAction::Offer(i) => match watch::read_text(ctx.hwnd).filter(|t| !t.trim().is_empty()) {
                Some(t) => {
                    self.text.set(&format!("{}\n\n{}", tr(OFFERS[*i].1), t.replace("\r\n", "\n").trim()));
                    self.send(ctx);
                }
                None => self.say(tr("There is no text on the clipboard").into()),
            },
            ChatAction::Attach => crate::tools::choose::choose_any(ctx.tx.clone(), |f| AppEvent::Chat(News::Files(f))),
            ChatAction::Unattach(i) => {
                if *i < self.files.len() {
                    self.files.remove(*i);
                }
            }
            ChatAction::Copy(i) => {
                if let Some(t) = self.turns.get(*i).map(|t| t.text.clone()) {
                    self.copy(&t, a.clone(), ctx.hwnd);
                }
            }
            ChatAction::CopyCode(i, n) => {
                if let Some(Drawn::Code { text, .. }) = self.laid.get(*i).and_then(|l| l.parts.get(*n)).map(|p| &p.drawn) {
                    let text = text.clone();
                    self.copy(&text, a.clone(), ctx.hwnd);
                }
            }
            ChatAction::Link(url) => system::open(url),
        }
        true
    }

    pub fn on_news(&mut self, n: &News, ctx: &mut Ctx) -> bool {
        let mine = |run: &u64| self.run.as_ref().is_some_and(|(r, _)| r == run);
        match n {
            News::Piece { run, text } if mine(run) => {
                if let Some(t) = self.turns.last_mut().filter(|t| !t.mine) {
                    t.text.push_str(text);
                }
                self.open && self.page == Page::Talk
            }
            News::Done { run, trouble } if mine(run) => {
                self.trouble = trouble.clone();
                self.finish();
                if !self.open && self.trouble.is_none() {
                    self.popups.push(PopupKind::Answer { title: title(&self.turns) });
                }
                self.open
            }
            News::Checked { provider, trouble } => {
                self.checking = false;
                self.ready[index(*provider)] = provider.ready();
                self.trouble = trouble.clone();
                if trouble.is_none() {
                    self.key.text.clear();
                    if self.open && self.page == Page::Setup {
                        self.go_to_talk(ctx.hwnd);
                    }
                }
                self.open
            }
            News::Files(files) => {
                self.dropping = false;
                for f in files {
                    self.attach(File::read(Path::new(f)));
                }
                if self.open && self.page == Page::Talk {
                    self.text.keys.focus(ctx.hwnd);
                }
                true
            }
            News::Over(over) => {
                self.dropping = *over;
                true
            }
            _ => false,
        }
    }

    pub fn on_char(&mut self, c: char, ctx: &mut Ctx) -> bool {
        match self.page {
            Page::Setup if self.key.active() => match c {
                ESC => self.key.release(),
                '\r' => self.try_key(ctx),
                CTRL_V => {
                    if let Some(t) = watch::read_text(ctx.hwnd) {
                        self.key.paste(&t);
                    }
                }
                c => self.key.type_char(c),
            },
            Page::Talk if self.text.keys.active() => match c {
                // The one thing that closes it from the keyboard.
                ESC => {
                    self.text.keys.release();
                    ctx.tx.send(AppEvent::CloseIsland);
                }
                '\r' if !held(VK_SHIFT) => self.send(ctx),
                CTRL_V => self.paste(ctx.hwnd),
                c => self.text.on_char(c, ctx.hwnd),
            },
            _ => return false,
        }
        true
    }

    /// Text goes in the box; files and pictures are attached.
    fn paste(&mut self, hwnd: HWND) {
        match watch::read(hwnd, false, true, &[]) {
            Some((Captured::Files(files), ..)) => files.iter().for_each(|f| self.attach(File::read(Path::new(f)))),
            Some((Captured::Image(bytes), ..)) => match to_png(&bytes) {
                Ok(png) => self.attach(Ok(File { name: tr("Picture").into(), mime: "image/png".into(), data: Some(Arc::new(png)) })),
                Err(e) => log::debug(&format!("pasting a picture failed: {e}")),
            },
            _ => self.text.on_char(CTRL_V, hwnd),
        }
    }

    pub fn on_key(&mut self, key: VIRTUAL_KEY) -> bool {
        self.page == Page::Talk && self.text.keys.active() && self.text.on_key(key)
    }

    pub fn on_press(&mut self, x: f32, y: f32, ctx: &mut Ctx) -> bool {
        if self.page != Page::Talk || !self.text.press(x, y) {
            return false;
        }
        self.text.keys.focus(ctx.hwnd);
        true
    }

    pub fn on_press_move(&mut self, x: f32, y: f32) {
        self.text.drag(x, y);
    }

    pub fn on_hover(&mut self, x: f32, y: f32) {
        self.over_box = self.page == Page::Talk && self.written_in.contains(x, y);
    }

    pub fn set_scroll(&mut self, v: f32) {
        // Going up to read lets the answer grow without taking one along;
        // drawing finds out whether this was the end again.
        self.follow = false;
        self.scroll = v;
    }

    pub fn on_wheel(&mut self, delta: i32) {
        if self.over_box {
            self.text.on_wheel(delta);
        } else {
            self.set_scroll(self.scroll - delta as f32 / 120.0 * WHEEL_STEP);
        }
    }

    /// Once written in, or while it answers, it stays until the user closes
    /// it: clicking into another window doesn't.
    pub fn holds_open(&self) -> bool {
        self.showing() && (self.text.keys.active() || self.key.active() || self.run.is_some() || !self.text.text().is_empty())
    }

    pub fn take_popups(&mut self) -> Vec<PopupKind> {
        std::mem::take(&mut self.popups)
    }

    pub fn tick_ms(&self) -> Option<u32> {
        let waits = self.run.is_some() && self.turns.last().is_some_and(|t| t.text.is_empty());
        if (waits && self.page == Page::Talk || self.checking) && crate::ui::hover::animations_on() {
            return Some(DOTS_MS);
        }
        (self.said.is_some() || self.copied.is_some()).then_some(300)
    }

    // --- Drawing ---------------------------------------------------------

    /// The line under the assistants: a click goes into the chat.
    pub fn draw_bar(&mut self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        p.round_rect(r, r.h / 2.0, faint(theme.text, 0x16));
        p.round_rect_stroke(r, r.h / 2.0, 1.0, faint(theme.text, 0x14));
        self.brands.draw(p, self.provider.brand(), RectF { x: r.x + 13.0, y: r.y + (r.h - 16.0) / 2.0, w: 16.0, h: 16.0 });
        let words = match (&self.run, self.turns.is_empty()) {
            (Some(_), _) => tr("Answering\u{2026}").to_string(),
            (None, false) => trf("Go on: {}", &[&title(&self.turns)]),
            _ => trf("Ask {}\u{2026}", &[&self.provider.name()]),
        };
        p.text(&words, RectF { x: r.x + 39.0, w: r.w - 90.0, ..r }, &style(13.0, 400, theme.subtext));
        let go = RectF { x: r.x + r.w - 32.0, y: r.y + (r.h - 26.0) / 2.0, w: 26.0, h: 26.0 };
        p.circle(go.x + 13.0, go.y + 13.0, 13.0, theme.accent);
        p.icon(GLYPH_SEND, go, 12.0, on_accent(theme.accent));
        hit(hits, r, ChatAction::Open);
    }

    pub fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let now = tick_ms();
        self.said = self.said.take().filter(|(_, t)| now.saturating_sub(*t) < SAID_MS);
        self.copied = self.copied.take().filter(|(_, t)| now.saturating_sub(*t) < SAID_MS);
        let head = RectF { h: HEAD_H, ..area };
        self.draw_head(p, head, hits);
        let below = RectF { y: area.y + HEAD_H + GAP, h: area.h - HEAD_H - GAP, ..area };
        match self.page {
            Page::Chats => self.draw_chats(p, below, hits),
            Page::Setup => self.draw_setup(p, below, hits),
            _ => self.draw_talk(p, below, hits),
        }
        if self.dropping {
            let accent = p.theme.accent;
            p.round_rect(area, 16.0, faint(p.theme.tint, 0xE0));
            p.round_rect(area, 16.0, faint(accent, 0x22));
            p.round_rect_stroke(area, 16.0, 1.5, accent);
            let words = TextStyle { align: Align::Center, ..style(15.0, 600, p.theme.text) };
            p.text(tr("Drop to attach"), area, &words);
        }
    }

    fn draw_head(&mut self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let b = |x: f32| RectF { x, y: r.y, w: HEAD_H, h: HEAD_H };
        round(p, hits, b(r.x), GLYPH_BACK, theme.text, ChatAction::Back);
        let x = r.x + HEAD_H + 6.0;
        let end = r.x + r.w - HEAD_H;
        round(p, hits, b(end), GLYPH_CLOSE, theme.subtext, ChatAction::Close);
        let name = style(13.0, 600, theme.text);
        match self.page {
            Page::Chats => p.text(tr("Chats"), RectF { x, w: 200.0, ..r }, &name),
            Page::Setup => p.text(tr("Who to ask"), RectF { x, w: 300.0, ..r }, &name),
            _ => {
                let w = p.text_width(self.provider.name(), &name).ceil() + 58.0;
                let who = RectF { x, w, ..r };
                p.round_rect(who, HEAD_H / 2.0, faint(theme.text, 0x16));
                self.brands.draw(p, self.provider.brand(), RectF { x: x + 10.0, y: r.y + 7.0, w: 16.0, h: 16.0 });
                p.text(self.provider.name(), RectF { x: x + 33.0, w: w - 50.0, ..r }, &name);
                p.icon(GLYPH_DOWN, RectF { x: x + w - 24.0, w: 16.0, ..r }, 8.5, theme.subtext);
                hit(hits, who, ChatAction::Setup);
                round(p, hits, b(end - HEAD_H - 2.0), GLYPH_NEW, theme.text, ChatAction::New);
                round(p, hits, b(end - 2.0 * (HEAD_H + 2.0)), GLYPH_CHATS, theme.text, ChatAction::Chats);
                let room = RectF { x: x + w + 12.0, w: end - 2.0 * (HEAD_H + 2.0) - x - w - 24.0, ..r };
                p.text(&title(&self.turns), room, &TextStyle { align: Align::Center, ..style(12.0, 400, theme.subtext) });
            }
        }
    }

    fn draw_talk(&mut self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let boxed = self.draw_box(p, r, hits);
        let view = RectF { h: r.h - boxed - GAP, ..r };
        if self.turns.is_empty() {
            self.draw_welcome(p, view, hits);
        } else {
            self.draw_turns(p, view, hits);
        }
        if let Some((words, _)) = &self.said {
            let st = TextStyle { align: Align::Center, ..style(12.0, 600, p.theme.text) };
            let w = (p.text_width(words, &st).ceil() + 28.0).min(view.w);
            let r = RectF { x: view.x + (view.w - w) / 2.0, y: view.y + view.h - 30.0, w, h: 26.0 };
            p.round_rect(r, 13.0, p.theme.tint);
            p.round_rect(r, 13.0, faint(p.theme.text, 0x24));
            p.text(words, r, &st);
        }
    }

    /// The box to write in, at the bottom of `r`; returns its height.
    fn draw_box(&mut self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) -> f32 {
        let theme = p.theme.clone();
        let tw = r.w - 2.0 * (BUTTON + 12.0);
        let written = p.lines(self.text.text(), tw, &style(TEXT, 400, theme.text)).map_or(18.0, |l| size_of(&l).1.max(18.0));
        let th = written.min(MOST_WRITTEN);
        let files = if self.files.is_empty() { 0.0 } else { CHIP_H + 8.0 };
        let h = th + 22.0 + files;
        let b = RectF { y: r.y + r.h - h, h, ..r };
        let radius = 20.0;
        p.round_rect(b, radius, faint(theme.text, if self.text.keys.active() { 0x1E } else { 0x16 }));
        p.round_rect_stroke(b, radius, 1.0, if self.text.keys.active() { faint(theme.accent, 0x70) } else { faint(theme.text, 0x14) });
        if files > 0.0 {
            self.draw_files(p, &self.files.clone(), b.x + 12.0, b.y + 9.0, b.w - 24.0, Some(hits));
        }
        let foot = b.y + b.h - BUTTON - 5.0;
        round(p, hits, RectF { x: b.x + 6.0, y: foot, w: BUTTON, h: BUTTON }, GLYPH_ATTACH, theme.subtext, ChatAction::Attach);
        self.written_in = RectF { x: b.x + BUTTON + 12.0, y: b.y + 11.0 + files, w: tw, h: th };
        let hint = trf("Ask {}\u{2026}", &[&self.provider.name()]);
        if self.text.text().is_empty() && self.text.keys.active() {
            p.text(&hint, self.written_in, &style(TEXT, 400, theme.subtext));
        }
        self.text.draw(p, self.written_in, &hint, TEXT);
        let go = RectF { x: b.x + b.w - BUTTON - 5.0, y: foot, w: BUTTON, h: BUTTON };
        let has = !self.text.text().trim().is_empty() || !self.files.is_empty();
        let (glyph, action, on) = if self.run.is_some() { (GLYPH_STOP, ChatAction::Stop, true) } else { (GLYPH_SEND, ChatAction::Send, has) };
        p.circle(go.x + BUTTON / 2.0, go.y + BUTTON / 2.0, BUTTON / 2.0, if on { theme.accent } else { faint(theme.text, 0x1C) });
        p.icon(glyph, go, 13.0, if on { on_accent(theme.accent) } else { theme.subtext });
        if on {
            p.light_as(go, BUTTON / 2.0);
            hit(hits, go, action);
        }
        h
    }

    /// Files as chips, with a cross each where `hits` is given.
    fn draw_files(&self, p: &mut Painter, files: &[File], x: f32, y: f32, w: f32, mut hits: Option<&mut Vec<HitRegion>>) {
        let theme = p.theme.clone();
        let k = (w / files_width(p, files)).min(1.0);
        let mut at = x;
        for (i, f) in files.iter().enumerate() {
            let cw = chip_width(p, &f.name) * k;
            let r = RectF { x: at, y, w: cw, h: CHIP_H };
            p.round_rect(r, 8.0, faint(theme.text, 0x20));
            p.icon(if f.mime.starts_with("image/") { GLYPH_PICTURE } else { GLYPH_FILE }, RectF { x: at + 5.0, w: 18.0, ..r }, 11.0, theme.accent);
            let cross = if hits.is_some() { 18.0 } else { 6.0 };
            p.text(&f.name, RectF { x: at + 25.0, w: cw - 25.0 - cross, ..r }, &style(11.5, 500, theme.text));
            if let Some(hits) = &mut hits {
                p.icon(GLYPH_CLOSE, RectF { x: at + cw - 19.0, w: 16.0, ..r }, 8.0, theme.subtext);
                hit(hits, r, ChatAction::Unattach(i));
            }
            at += cw + 6.0 * k;
        }
    }

    fn draw_welcome(&mut self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let cy = r.y + r.h / 2.0;
        p.glow(r.x + r.w / 2.0, cy - 50.0, 70.0, faint(theme.accent, 0x30));
        self.brands.draw(p, self.provider.brand(), RectF { x: r.x + r.w / 2.0 - 18.0, y: cy - 68.0, w: 36.0, h: 36.0 });
        let mid = TextStyle { align: Align::Center, ..style(19.0, 650, theme.text) };
        p.text(tr("What's on your mind?"), RectF { y: cy - 18.0, h: 28.0, ..r }, &mid);
        let st = style(12.0, 600, theme.text);
        let widths: Vec<f32> = OFFERS.iter().map(|(name, _)| p.text_width(tr(name), &st).ceil() + 26.0).collect();
        let one_row = widths.iter().sum::<f32>() + 16.0 <= r.w;
        let mut x = r.x + (r.w - widths.iter().sum::<f32>() - 16.0) / 2.0;
        let mut y = cy + 24.0;
        for (i, (name, _)) in OFFERS.iter().enumerate() {
            // Long words: one under another.
            let at = if one_row { x } else { r.x + (r.w - widths[i]) / 2.0 };
            pill(p, hits, at, y, tr(name), false, ChatAction::Offer(i));
            x += widths[i] + 8.0;
            y += if one_row { 0.0 } else { 34.0 };
        }
    }

    fn draw_turns(&mut self, p: &mut Painter, view: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let w = view.w - 10.0;
        self.laid.resize_with(self.turns.len(), Laid::default);
        for (t, l) in self.turns.iter().zip(&mut self.laid) {
            // Another text of the same length is another chat, laid out anew by
            // `of` being its address too.
            let of = Some((t.text.as_ptr() as usize ^ t.text.len(), w));
            if l.of != of {
                *l = Laid { of, ..if t.mine { lay_out_mine(p, t, w) } else { lay_out_answer(p, &t.text, w) } };
            }
        }
        let last = self.turns.len() - 1;
        let running = self.run.is_some();
        let height = |i: usize, t: &Turn, l: &Laid| match () {
            _ if t.mine => l.h + 2.0 * BUBBLE_PAD - 4.0,
            _ if i == last && running => l.h.max(20.0),
            // The button to copy it.
            _ => l.h + 28.0,
        };
        let tops: Vec<f32> = self.turns.iter().zip(&self.laid).enumerate().scan(4.0, |y, (i, (t, l))| {
            let top = *y;
            *y += height(i, t, l) + TURN_GAP;
            Some(top)
        }).collect();
        let mut all = tops[last] + height(last, &self.turns[last], &self.laid[last]) + 6.0;
        let trouble_at = all + 4.0;
        if self.trouble.is_some() {
            all += 50.0;
        }
        let most = (all - view.h).max(0.0);
        self.scroll = if self.follow { most } else { self.scroll.clamp(0.0, most) };
        self.follow = most - self.scroll < 4.0;
        crate::ui::scroll::report(view, self.scroll, all, false, WHEEL_STEP);

        p.push_clip(view);
        for (i, (t, l)) in self.turns.iter().zip(&self.laid).enumerate() {
            let y = view.y + tops[i] - self.scroll;
            let h = height(i, t, l);
            if y + h < view.y || y > view.y + view.h {
                continue;
            }
            if t.mine {
                let bw = l.w + 2.0 * BUBBLE_PAD;
                let b = RectF { x: view.x + w - bw, y, w: bw, h };
                p.round_rect(b, 15.0, faint(theme.accent, 0x33));
                for part in &l.parts {
                    if let Drawn::Words { lines, .. } = &part.drawn {
                        p.draw_lines(lines, b.x + BUBBLE_PAD, y + BUBBLE_PAD - 2.0, theme.text);
                    }
                }
                if !t.files.is_empty() {
                    self.draw_files(p, &t.files, b.x + BUBBLE_PAD, y + h - BUBBLE_PAD + 2.0 - CHIP_H, l.w, None);
                }
                continue;
            }
            for (n, part) in l.parts.iter().enumerate() {
                let r = RectF { x: view.x + part.r.x, y: y + part.r.y, ..part.r };
                if r.y + r.h >= view.y && r.y <= view.y + view.h {
                    let copied = self.copied.as_ref().is_some_and(|(a, _)| *a == ChatAction::CopyCode(i, n));
                    draw_part(p, part, r, view, copied, ChatAction::CopyCode(i, n), hits);
                }
            }
            if i == last && running {
                if t.text.is_empty() {
                    dots(p, view.x + 2.0, y + 11.0);
                }
            } else {
                let copied = self.copied.as_ref().is_some_and(|(a, _)| *a == ChatAction::Copy(i));
                let b = RectF { x: view.x - 5.0, y: y + l.h + 4.0, w: 24.0, h: 24.0 };
                p.icon(if copied { GLYPH_DONE } else { GLYPH_COPY }, b, 12.0, if copied { theme.accent } else { theme.subtext });
                if let Some(s) = seen(b, view) {
                    hit(hits, s, ChatAction::Copy(i));
                }
            }
        }
        if let Some(t) = &self.trouble {
            let r = RectF { x: view.x, y: view.y + trouble_at - self.scroll, w, h: 42.0 };
            let (words, action) = match t {
                Trouble::NoKey | Trouble::Key | Trouble::SignIn => (tr("Set up"), ChatAction::Setup),
                _ => (tr("Try again"), ChatAction::Again),
            };
            draw_trouble(p, r, t, Some((words, action)), view, hits);
        }
        p.pop_clip();
    }

    fn draw_chats(&mut self, p: &mut Painter, view: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        if self.chats.is_empty() {
            p.text(tr("Your chats will be here"), view, &TextStyle { align: Align::Center, ..style(13.0, 400, theme.subtext) });
            return;
        }
        let all = self.chats.len() as f32 * (ROW_H + 4.0) - 4.0;
        self.scroll = self.scroll.clamp(0.0, (all - view.h).max(0.0));
        crate::ui::scroll::report(view, self.scroll, all, false, ROW_H + 4.0);
        let now = now_unix_ms();
        p.push_clip(view);
        for (i, c) in self.chats.iter().enumerate() {
            let r = RectF { y: view.y + i as f32 * (ROW_H + 4.0) - self.scroll, h: ROW_H, w: view.w - 10.0, ..view };
            let Some(s) = seen(r, view) else { continue };
            let on = self.at == Some(i);
            p.round_rect(r, 12.0, faint(theme.text, if on { 0x20 } else { 0x0E }));
            p.text(&c.title, RectF { x: r.x + 14.0, w: r.w - 110.0, ..r }, &style(13.0, if on { 600 } else { 400 }, theme.text));
            let when = TextStyle { align: Align::Right, ..style(11.5, 400, theme.subtext) };
            p.text(&relative_time(now, c.at_ms), RectF { x: r.x + r.w - 94.0, w: 52.0, ..r }, &when);
            let bin = RectF { x: r.x + r.w - 36.0, w: 32.0, ..s };
            p.icon(GLYPH_DELETE, RectF { y: r.y, h: r.h, ..bin }, 12.0, theme.subtext);
            hit(hits, RectF { w: r.w - 38.0, ..s }, ChatAction::OpenChat(i));
            hit(hits, bin, ChatAction::DeleteChat(i));
        }
        p.pop_clip();
    }

    fn draw_setup(&mut self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let shown: Vec<Provider> = Provider::ALL.into_iter().filter(|x| *x != Provider::ClaudeCode || self.ready[index(*x)]).collect();
        let (cw, ch) = ((r.w - GAP) / 2.0, 58.0);
        for (i, who) in shown.iter().enumerate() {
            let c = RectF { x: r.x + (i % 2) as f32 * (cw + GAP), y: r.y + (i / 2) as f32 * (ch + GAP), w: cw, h: ch };
            let on = *who == self.provider;
            let ready = self.ready[index(*who)];
            p.round_rect(c, 15.0, faint(theme.text, 0x12));
            if on {
                p.round_rect(c, 15.0, faint(theme.accent, 0x20));
                p.round_rect_stroke(c, 15.0, 1.25, theme.accent);
            }
            self.brands.draw(p, who.brand(), RectF { x: c.x + 15.0, y: c.y + (ch - 26.0) / 2.0, w: 26.0, h: 26.0 });
            let room = RectF { x: c.x + 54.0, w: cw - 94.0, ..c };
            p.text(who.name(), RectF { y: c.y + 11.0, h: 18.0, ..room }, &style(13.5, 600, theme.text));
            let state = match (who, ready) {
                (Provider::ClaudeCode, _) => tr("Your own sign-in, no key"),
                (_, true) => tr("Ready"),
                (Provider::Gemini, _) => tr("Needs a key, free to start"),
                _ => tr("Needs a key"),
            };
            p.text(state, RectF { y: c.y + 30.0, h: 16.0, ..room }, &style(11.5, 400, if ready { theme.accent } else { theme.subtext }));
            hit(hits, c, ChatAction::Pick(*who));
            if ready && *who != Provider::ClaudeCode {
                // Above the card's own, so it is found first.
                round(p, hits, RectF { x: c.x + cw - 38.0, y: c.y + (ch - 30.0) / 2.0, w: 30.0, h: 30.0 }, GLYPH_DELETE, theme.subtext, ChatAction::RemoveKey(*who));
            }
        }
        let mut y = r.y + shown.len().div_ceil(2) as f32 * (ch + GAP) + 8.0;
        let ready = self.ready[index(self.provider)];
        if !ready && self.provider != Provider::ClaudeCode {
            p.text(&trf("Your {} key", &[&self.provider.name()]), RectF { y, h: 18.0, ..r }, &style(12.5, 600, theme.text));
            y += 24.0;
            let f = RectF { y, h: 34.0, ..r };
            p.round_rect(f, 17.0, faint(theme.text, if self.key.active() { 0x24 } else { 0x16 }));
            if self.key.active() {
                p.round_rect_stroke(f, 17.0, 1.0, faint(theme.accent, 0x70));
            }
            let within = RectF { x: f.x + 15.0, w: f.w - 30.0, ..f };
            // Never readable on the screen.
            if self.key.text.is_empty() {
                p.text(tr("Paste the key here"), within, &style(13.0, 400, theme.subtext));
            } else {
                p.text(&"\u{2022}".repeat(self.key.text.chars().count().min(64)), within, &style(13.0, 400, theme.text));
            }
            hit(hits, f, ChatAction::KeyField);
            y += 44.0;
            let x = r.x + pill(p, hits, r.x, y, if self.checking { tr("Checking\u{2026}") } else { tr("Save") }, true, ChatAction::SaveKey) + 8.0;
            pill(p, hits, x, y, tr("Get a key"), false, ChatAction::GetKey);
            y += 38.0;
        }
        if let Some(t) = &self.trouble {
            draw_trouble(p, RectF { y, h: 36.0, ..r }, t, None, r, hits);
            y += 44.0;
        }
        let words = tr("Keys stay in Windows' Credential Manager. What you ask goes straight to the service you choose.");
        if let Some(l) = p.lines(words, r.w, &style(11.5, 400, theme.subtext)).filter(|l| y + size_of(l).1 <= r.y + r.h) {
            p.draw_lines(&l, r.x, y, theme.subtext);
        }
    }
}

impl Drop for Talk {
    fn drop(&mut self) {
        self.stop();
        crate::shelf::drop::set_chat(false);
    }
}

fn draw_trouble(p: &mut Painter, r: RectF, t: &Trouble, button: Option<(&str, ChatAction)>, view: RectF, hits: &mut Vec<HitRegion>) {
    p.round_rect(r, 13.0, faint(WARN, 0x1E));
    p.icon(GLYPH_WARN, RectF { x: r.x + 10.0, w: 20.0, ..r }, 13.0, WARN);
    let mut room = r.w - 50.0;
    if let Some((words, a)) = button {
        let st = TextStyle { align: Align::Center, ..style(12.0, 600, p.theme.text) };
        let w = p.text_width(words, &st).ceil() + 24.0;
        let b = RectF { x: r.x + r.w - w - 8.0, y: r.y + (r.h - 26.0) / 2.0, w, h: 26.0 };
        p.round_rect(b, 13.0, faint(p.theme.text, 0x24));
        p.text(words, b, &st);
        if let Some(s) = seen(b, view) {
            hit(hits, s, a);
        }
        room -= w + 8.0;
    }
    let color = p.theme.text;
    p.text(&t.words(), RectF { x: r.x + 38.0, w: room, ..r }, &style(12.5, 500, color));
}

fn draw_part(p: &mut Painter, part: &Part, r: RectF, view: RectF, copied: bool, copy: ChatAction, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    match &part.drawn {
        Drawn::Words { lines, mark, quote, size, links, code } => {
            if let Some(m) = mark {
                p.text(m, RectF { x: r.x - 28.0, y: r.y, w: 22.0, h: size * 1.4 }, &TextStyle { align: Align::Right, ellipsis: false, ..style(*size, 600, theme.accent) });
            }
            if *quote {
                p.round_rect(RectF { x: r.x - 14.0, w: 3.0, ..r }, 1.5, theme.accent);
            }
            for c in code {
                p.round_rect(RectF { x: r.x + c.x - 2.0, y: r.y + c.y + 1.0, w: c.w + 4.0, h: c.h - 2.0 }, 4.0, faint(theme.text, 0x1C));
            }
            p.draw_lines(lines, r.x, r.y, if *quote { theme.subtext } else { theme.text });
            for (at, url) in links {
                if let Some(s) = seen(RectF { x: r.x + at.x, y: r.y + at.y, ..*at }, view) {
                    hit(hits, s, ChatAction::Link(url.clone()));
                }
            }
        }
        Drawn::Code { lines, lang, .. } => {
            p.round_rect(r, 12.0, Rgba(0, 0, 0, 0x48));
            p.round_rect_stroke(r, 12.0, 1.0, faint(theme.text, 0x12));
            p.text(lang, RectF { x: r.x + 12.0, h: CODE_HEAD, w: 200.0, ..r }, &style(11.0, 500, theme.subtext));
            let b = RectF { x: r.x + r.w - 32.0, y: r.y + 1.0, w: 28.0, h: CODE_HEAD - 2.0 };
            p.icon(if copied { GLYPH_DONE } else { GLYPH_COPY }, b, 11.5, if copied { theme.accent } else { theme.subtext });
            if let Some(s) = seen(b, view) {
                hit(hits, s, copy);
            }
            p.draw_lines(lines, r.x + 12.0, r.y + CODE_HEAD, theme.text);
        }
        Drawn::Rule => p.round_rect(r, 0.5, faint(theme.text, 0x30)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::painter::shot;

    const AREA: RectF = RectF { x: 12.0, y: 12.0, w: 592.0, h: 392.0 };

    fn turn(mine: bool, text: &str) -> Turn {
        Turn { mine, text: text.into(), files: Vec::new() }
    }

    fn talk(name: &str) -> Talk {
        let mut t = Talk::default();
        (t.page, t.ready) = (Page::Talk, [true; 4]);
        t.load(kept::test_file(name));
        t
    }

    fn drawn(t: &mut Talk) -> Vec<HitRegion> {
        let mut hits = Vec::new();
        // Each picture is drawn on a device of its own.
        t.brands = Brands::default();
        shot::drawn(&shot::device(), (616, 416), 1.0, (0, 0), Rgba(0, 0, 0, 0), |p| t.draw(p, AREA, &mut hits));
        hits
    }

    fn with(sender: impl FnOnce(&mut Ctx)) {
        let (tx, _rx) = crate::events::EventSender::new(HWND::default());
        let cfg = Config::default();
        let _queue = crate::ui_thread().unwrap();
        let dev = crate::render::device::RenderDevice::new().unwrap();
        sender(&mut Ctx { cfg: &cfg, tx: &tx, hwnd: HWND::default(), dev: &dev });
    }

    /// As if the user had asked `text`, without anyone being asked.
    fn asked(t: &mut Talk, text: &str) -> u64 {
        t.turns.push(turn(true, text));
        t.runs += 1;
        t.run = Some((t.runs, Arc::default()));
        t.save();
        t.turns.push(Turn::default());
        t.runs
    }

    #[test]
    fn an_answer_arrives_in_pieces_and_is_kept() {
        let mut t = talk("chat-pieces");
        let run = asked(&mut t, "Hi");
        with(|ctx| {
            t.on_news(&News::Piece { run, text: "Hel".into() }, ctx);
            t.on_news(&News::Piece { run: run + 1, text: "other".into() }, ctx);
            t.on_news(&News::Piece { run, text: "lo".into() }, ctx);
            t.on_news(&News::Done { run, trouble: None }, ctx);
        });
        assert_eq!(t.turns[1].text, "Hello");
        assert!(matches!(t.take_popups()[..], [PopupKind::Answer { .. }]), "it was closed meanwhile");
        let again = talk("chat-pieces");
        assert_eq!((again.chats.len(), again.chats[0].turns.len()), (1, 2));
    }

    #[test]
    fn stopping_keeps_what_there_is_and_ends_the_asking() {
        let mut t = talk("chat-stop");
        asked(&mut t, "Hi");
        let flag = t.run.as_ref().unwrap().1.clone();
        t.stop();
        assert!(flag.load(Ordering::Relaxed));
        assert_eq!(t.turns.len(), 1, "no empty answer is left");
        with(|ctx| assert!(!t.on_news(&News::Piece { run: 1, text: "late".into() }, ctx)));
        assert_eq!(t.turns.len(), 1);
    }

    #[test]
    fn opening_and_deleting_chats_keeps_track_of_the_open_one() {
        let mut t = talk("chat-list");
        for name in ["a", "b", "c"] {
            t.start_new();
            t.turns = vec![turn(true, name), turn(false, "yes")];
            t.save();
        }
        let names = |t: &Talk| t.chats.iter().map(|c| c.title.clone()).collect::<Vec<_>>();
        assert_eq!(names(&t), ["c", "b", "a"]);
        with(|ctx| {
            t.on_action(&ChatAction::OpenChat(2), ctx);
            assert_eq!((t.turns[0].text.as_str(), t.at), ("a", Some(2)));
            t.on_action(&ChatAction::DeleteChat(0), ctx);
            assert_eq!((names(&t), t.at), (vec!["b".to_string(), "a".into()], Some(1)));
            t.on_action(&ChatAction::DeleteChat(1), ctx);
            assert_eq!((names(&t), t.at, t.turns.len()), (vec!["b".to_string()], None, 0));
            // Another chat opened in the middle of an answer: both are kept.
            asked(&mut t, "d");
            t.on_action(&ChatAction::OpenChat(1), ctx);
            assert_eq!((names(&t), t.at, t.turns[0].text.as_str()), (vec!["d".to_string(), "b".into()], Some(1), "b"));
        });
    }

    #[test]
    fn it_stays_open_while_in_use_and_only_then() {
        let mut t = talk("chat-hold");
        assert!(!t.holds_open(), "looking doesn't keep it open");
        t.text.set("draft");
        assert!(t.holds_open());
        t.text.set("");
        asked(&mut t, "Hi");
        assert!(t.holds_open());
        t.page = Page::Tiles;
        assert!(!t.holds_open());
    }

    #[test]
    fn a_long_answer_is_followed_until_one_scrolls_up() {
        let mut t = talk("chat-follow");
        asked(&mut t, "Hi");
        t.turns[1].text = "line\n\n".repeat(60);
        drawn(&mut t);
        let end = t.scroll;
        assert!(end > 500.0);
        t.turns[1].text.push_str(&"more\n\n".repeat(20));
        drawn(&mut t);
        assert!(t.scroll > end);
        t.set_scroll(100.0);
        t.turns[1].text.push_str("still more");
        drawn(&mut t);
        assert_eq!(t.scroll, 100.0);
        t.set_scroll(1e6);
        drawn(&mut t);
        assert!(t.follow, "back at the end");
    }

    #[test]
    fn links_and_code_can_be_clicked() {
        let mut t = talk("chat-hits");
        t.turns = vec![turn(true, "Hi"), turn(false, "[a](https://a.b)\n\n```\nx\n```")];
        let hits = drawn(&mut t);
        let has = |a: ChatAction| hits.iter().any(|h| h.action == Action::Chat(a.clone()));
        assert!(has(ChatAction::Link("https://a.b".into())) && has(ChatAction::CopyCode(1, 1)) && has(ChatAction::Copy(1)));
        assert!(hits.iter().all(|h| h.rect.y >= AREA.y - 0.01 && h.rect.y + h.rect.h <= AREA.y + AREA.h + 0.01));
    }

    #[test]
    #[ignore = "pictures to look at"]
    fn picture_chat() {
        let shot = |t: &mut Talk, name: &str| {
            t.brands = Brands::default();
            shot::take(name, 616, 416, |p| t.draw(p, AREA, &mut Vec::new()))
        };
        let mut t = talk("chat-picture");
        shot(&mut t, "chat-1-new");
        let (question, script) = ("Bu senaryoyu çekerken nelere dikkat etmeliyim?", || File { name: "senaryo.pdf".into(), mime: "application/pdf".into(), data: None });
        t.text.set(question);
        t.files = vec![script()];
        shot(&mut t, "chat-typed");
        t.text.set("");
        t.files.clear();
        asked(&mut t, question);
        t.turns[0].files = vec![script()];
        shot(&mut t, "chat-thinking");
        t.stop();
        let answer = "Elbette. **Deneme bölümü** çekerken üç şeye bak:\n\n1. **Işık**: pencereyi karşına al, `f/2.8` yeter\n2. **Ses**: telefon yerine yaka mikrofonu\n   - odada yankı varsa perdeyi kapat\n3. *İlk üç saniye*\n\n### Kısa bir komut\n\n```powershell\nGet-ChildItem *.mp4 | Rename-Item -NewName { $_.Name -replace ' ', '-' }\n```\n\n> En iyi kamera yanındakidir.\n\nDaha fazlası için [rehbere](https://example.com) bak.";
        t.turns = vec![Turn { files: vec![script()], ..turn(true, question) }, turn(false, answer)];
        t.text.set("Bir de kurgu için");
        shot(&mut t, "chat-2-answer");
        t.set_scroll(0.0);
        shot(&mut t, "chat-3-top");
        t.text.set("");
        t.files = vec![File { name: "ekran.png".into(), mime: "image/png".into(), data: None }];
        asked(&mut t, "Peki ya müzik?");
        t.follow = true;
        shot(&mut t, "chat-4-waits");
        t.stop();
        t.trouble = Some(Trouble::Busy);
        t.follow = true;
        shot(&mut t, "chat-5-trouble");
        t.page = Page::Chats;
        shot(&mut t, "chat-6-chats");
        t.page = Page::Setup;
        t.trouble = None;
        t.ready = [false, true, false, true];
        t.key = Field::typed("AIzaSomething");
        shot(&mut t, "chat-7-setup");
    }
}
