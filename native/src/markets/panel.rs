//! The Markets tab: eight prices, and a box that converts all of them at once.

use std::path::PathBuf;

use super::{Amount, Quote, Quotes, SHOWN, money, read_amount};
use crate::config::{Rgba, data_dir};
use crate::events::AppEvent;
use crate::i18n::{tr, trf};
use crate::kept;
use crate::layout::RectF;
use crate::log;
use crate::panels::{Ctx, Panel, PanelId};
use crate::ui::field::Field;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::widgets::timer::now_ms;

const COLUMNS: usize = 4;
const GAP: f32 = 8.0;
const RADIUS: f32 = 14.0;
const FOOT_H: f32 = 32.0;
const SIGN: f32 = 22.0;
/// Older than this, they are asked for again on opening the tab.
const FRESH_MS: u64 = 10 * 60_000;
const RETRY_MS: u64 = 30_000;
const UP: Rgba = Rgba(0x6F, 0xDB, 0x8F, 0xFF);
const DOWN: Rgba = Rgba(0xFF, 0x7D, 0x74, 0xFF);

const GLYPH_CONVERT: char = '\u{E8AB}';

#[derive(Clone, Debug, PartialEq)]
pub enum MarketAction {
    Write,
}

#[derive(Default)]
pub struct MarketPanel {
    quotes: Quotes,
    file: Option<PathBuf>,
    field: Field,
    asked: Option<u64>,
    waiting: bool,
    failed: bool,
}

fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

/// The price as it is, or what the amount comes to.
fn value(q: Quote, amount: Option<Amount>) -> String {
    match amount {
        None => format!("{} ₺", money(q.price)),
        Some(Amount::Of(n)) => format!("{} ₺", money(n * q.price)),
        Some(Amount::Lira(n)) => money(n / q.price),
    }
}

fn change_words(change: f64) -> (String, Option<Rgba>) {
    let words = format!("%{:.2}", change.abs()).replace('.', ",");
    match change {
        c if c >= 0.005 => (format!("▲ {words}"), Some(UP)),
        c if c <= -0.005 => (format!("▼ {words}"), Some(DOWN)),
        _ => (words, None),
    }
}

impl MarketPanel {
    pub fn new() -> Self {
        let file = data_dir().join("markets.json");
        Self { quotes: kept::load(&file), file: Some(file), ..Self::default() }
    }

    fn draw_tile(&self, p: &mut Painter, r: RectF, i: usize, amount: Option<Amount>) {
        let theme = p.theme.clone();
        let (_, sign, name) = SHOWN[i];
        p.round_rect(r, RADIUS, faint(theme.text, 0x12));
        let inner = RectF { x: r.x + 10.0, y: r.y + 8.0, w: r.w - 20.0, h: r.h - 14.0 };
        let (cx, cy) = (inner.x + SIGN / 2.0, inner.y + SIGN / 2.0);
        p.circle(cx, cy, SIGN / 2.0, faint(theme.accent, 0x30));
        let st = TextStyle { size: 12.0, weight: 700, color: theme.accent, align: Align::Center, ..TextStyle::default() };
        p.text(sign, RectF { w: SIGN, h: SIGN, ..inner }, &st);
        let q = self.quotes.all.get(i).copied().flatten();
        if let Some(q) = q {
            let (words, colour) = change_words(q.change);
            let st = TextStyle { size: 10.5, weight: 600, color: colour.unwrap_or(theme.subtext), align: Align::Right, ..TextStyle::default() };
            p.text(&words, RectF { x: inner.x + SIGN, w: inner.w - SIGN, h: SIGN, ..inner }, &st);
        }
        let text = q.map_or("–".to_string(), |q| value(q, amount));
        // A long sum gets smaller rather than cut.
        let big = TextStyle { size: 16.0, weight: 600, color: theme.text, ..TextStyle::default() };
        let k = (inner.w / p.text_width(&text, &big).max(1.0)).clamp(0.65, 1.0);
        let bottom = inner.y + inner.h;
        p.text(&text, RectF { y: bottom - 22.0, h: 22.0, ..inner }, &TextStyle { size: 16.0 * k, ..big });
        p.text(tr(name), RectF { y: (inner.y + SIGN + bottom - 22.0) / 2.0 - 8.0, h: 17.0, ..inner }, &TextStyle { size: 11.0, color: theme.subtext, ..TextStyle::default() });
    }

    fn draw_foot(&self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let w = (r.w * 0.52).round();
        let f = RectF { w, ..r };
        p.round_rect(f, f.h / 2.0, faint(theme.text, if self.field.active() { 0x2A } else { 0x17 }));
        p.icon(GLYPH_CONVERT, RectF { x: f.x + 11.0, w: 14.0, ..f }, 12.0, theme.accent);
        self.field.draw(p, RectF { x: f.x + 33.0, w: f.w - 47.0, ..f }, tr("Convert: 100, or 5000 TL"), 12.5);
        hits.push(HitRegion { rect: f, action: Action::Market(MarketAction::Write), drag: false });
        let note = match () {
            _ if self.waiting && self.quotes.all.is_empty() => tr("Looking…").to_string(),
            _ if self.failed => tr("The prices couldn't be fetched").to_string(),
            // "2026-12-22 16:15:02": the time, and the day when it isn't today's.
            _ => match self.quotes.at.split_once(' ') {
                Some((day, time)) => {
                    let time = time.get(..5).unwrap_or(time);
                    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
                    trf("As of {}", &[&if day == today { time.to_string() } else { format!("{day} {time}") }])
                }
                None => String::new(),
            },
        };
        let st = TextStyle { size: 11.5, color: theme.subtext, align: Align::Right, ..TextStyle::default() };
        p.text(&note, RectF { x: f.x + w + 10.0, w: r.w - w - 16.0, ..r }, &st);
    }
}

impl Panel for MarketPanel {
    fn id(&self) -> PanelId {
        PanelId::Markets
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        let now = now_ms();
        let keep = if self.failed { RETRY_MS } else { FRESH_MS };
        if self.asked.is_none_or(|t| now.saturating_sub(t) >= keep) {
            self.asked = Some(now);
            self.waiting = true;
            super::fetch(ctx.tx.clone());
        }
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.field.text.clear();
        self.field.release();
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let rows = SHOWN.len().div_ceil(COLUMNS) as f32;
        let w = (area.w - (COLUMNS - 1) as f32 * GAP) / COLUMNS as f32;
        let h = (area.h - FOOT_H - rows * GAP) / rows;
        let amount = read_amount(&self.field.text);
        for i in 0..SHOWN.len() {
            let (col, row) = ((i % COLUMNS) as f32, (i / COLUMNS) as f32);
            self.draw_tile(p, RectF { x: area.x + col * (w + GAP), y: area.y + row * (h + GAP), w, h }, i, amount);
        }
        self.draw_foot(p, RectF { y: area.y + area.h - FOOT_H, h: FOOT_H, ..area }, hits);
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Market(MarketAction::Write) = a else { return false };
        self.field.focus(ctx.hwnd);
        true
    }

    fn on_event(&mut self, e: &AppEvent, _ctx: &mut Ctx) -> bool {
        let AppEvent::Markets(answer) = e else { return false };
        self.waiting = false;
        // Without an answer the last prices stay, with their time.
        self.failed = answer.is_none();
        if let Some(q) = answer {
            self.quotes = q.clone();
            if let Some(Err(e)) = self.file.as_ref().map(|f| kept::save(f, q)) {
                log::debug(&format!("keeping the prices failed: {e}"));
            }
        }
        true
    }

    fn on_char(&mut self, c: char, _ctx: &mut Ctx) -> bool {
        if !self.field.active() {
            return false;
        }
        match c {
            '\r' => self.field.release(),
            '\u{1b}' => {
                self.field.text.clear();
                self.field.release();
            }
            c => self.field.type_char(c),
        }
        true
    }

    fn holds_open(&self) -> bool {
        self.field.has_keyboard()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_amount_converts_both_ways() {
        let usd = Quote { price: 50.0, change: 0.0 };
        assert_eq!(value(usd, None), "50,00 ₺");
        assert_eq!(value(usd, Some(Amount::Of(100.0))), "5.000 ₺");
        assert_eq!(value(usd, Some(Amount::Lira(100.0))), "2,00");
    }

    #[test]
    fn a_change_too_small_to_see_has_no_arrow() {
        assert_eq!(change_words(-1.14), ("▼ %1,14".into(), Some(DOWN)));
        assert_eq!(change_words(0.001), ("%0,00".into(), None));
    }

    #[test]
    #[ignore = "a picture for the README"]
    fn picture_markets() {
        use crate::ui::painter::shot;
        let q = |price, change| Some(Quote { price, change });
        let at = chrono::Local::now().format("%Y-%m-%d 16:15:02").to_string();
        let all = vec![q(51.469, 0.05), q(55.0775, 0.0), q(65.87, 0.17), q(67.66, -2.69), q(5915.63, -1.14), q(9839.0, -0.79), q(19667.0, -0.78), q(40230.0, -0.78)];
        let mut m = MarketPanel { quotes: Quotes { all, at }, ..Default::default() };
        shot::tab(PanelId::Markets, |p, area, hits| m.draw(p, area, hits));
        m.field.text = "250".into();
        shot::tab_as("tab-markets-sum", PanelId::Markets, |p, area, hits| m.draw(p, area, hits));
    }
}
