//! The cat on the closed island: it looks around, blinks, scratches itself
//! now and then, sleeps while nobody is there, and likes being petted. It is
//! drawn only while something of it moves.

mod draw;

pub use draw::draw;

use serde::Deserialize;

use crate::calendar::dates::Day;

/// The room it takes on the closed island (DIP).
pub const WIDTH: f32 = 28.0;
/// Asleep after this long without the mouse or the keyboard.
const SLEEP_AFTER_MS: u32 = 10 * 60_000;
/// Clicks this close together make it angry, then dizzy.
const CLICKS_MS: u64 = 1500;
/// Hearts after the pointer has rested on it this long.
const HEARTS_MS: u64 = 2000;
const FRAME_MS: u64 = 33;
const LOOK_MS: f32 = 450.0;
const BLINK_MS: f32 = 200.0;
/// Asleep, or without motion: how often to look whether that has changed.
const STILL_MS: u64 = 5000;
/// Where in a reaction it stands when Windows' animations are off.
const STILL_AT: f32 = 600.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Colour {
    #[default]
    White,
    Black,
    Ginger,
    Tabby,
    Grey,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Hat {
    /// By the season: a witch's in October, Santa's in December, a fez on
    /// the days of Ramazan and Kurban Bayramı.
    #[default]
    Auto,
    None,
    Witch,
    Santa,
    Bayram,
}

impl Hat {
    /// The one to draw on day `d`.
    pub fn on(self, d: Day) -> Hat {
        match (self, d.month) {
            (Hat::Auto, _) if crate::calendar::holidays::feast(d) => Hat::Bayram,
            (Hat::Auto, 10) => Hat::Witch,
            (Hat::Auto, 12) => Hat::Santa,
            (Hat::Auto, _) => Hat::None,
            (chosen, _) => chosen,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Act {
    Pet,
    Angry,
    Dizzy,
    Hearts,
    Scratch,
}

impl Act {
    fn ms(self) -> u64 {
        match self {
            Act::Pet | Act::Angry => 2200,
            Act::Dizzy => 1400,
            Act::Hearts => 1800,
            Act::Scratch => 1600,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Eye {
    Round,
    Wide,
    Line,
    Happy,
    Closed,
    Angry,
    Heart,
    /// Turned this far.
    Spiral(f32),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mote {
    Heart,
    Claw,
    Z,
}

/// How it looks at one moment. Lengths are in units of the head's radius.
#[derive(Clone, PartialEq, Debug)]
pub struct Pose {
    yaw: f32,
    pitch: f32,
    tilt: f32,
    /// How far the eyes are open.
    open: f32,
    wide: f32,
    high: f32,
    x: f32,
    y: f32,
    blush: f32,
    /// How red with anger.
    red: f32,
    /// -1: ears flat.
    ear: f32,
    /// The right ear's flick.
    twitch: f32,
    /// How far the paw is on its way across the face.
    paw: f32,
    eye: Eye,
    frown: bool,
    /// What floats around it: where, how big and how solid.
    motes: Vec<(Mote, f32, f32, f32, f32)>,
}

impl Default for Pose {
    fn default() -> Self {
        Pose {
            yaw: 0.0, pitch: 0.0, tilt: 0.0, open: 1.0, wide: 1.0, high: 1.0, x: 0.0, y: 0.0, blush: 0.0, red: 0.0, ear: 0.0, twitch: 0.0, paw: 0.0,
            eye: Eye::Round, frown: false, motes: Vec::new(),
        }
    }
}

#[derive(Clone, Copy)]
enum Ease {
    Out,
    InOut,
    /// Past its end and back.
    Back,
}

impl Ease {
    fn at(self, t: f32) -> f32 {
        match self {
            Ease::Out => 1.0 - (1.0 - t).powi(3),
            Ease::InOut if t < 0.5 => 4.0 * t * t * t,
            Ease::InOut => 1.0 - (2.0 - 2.0 * t).powi(3) / 2.0,
            Ease::Back => 1.0 + 2.7 * (t - 1.0).powi(3) + 1.7 * (t - 1.0).powi(2),
        }
    }
}

use Ease::{Back, InOut, Out};

/// Where a value that starts at 0 is after `t` ms: each key is where it goes
/// and how long that takes.
fn track(mut t: f32, keys: &[(f32, f32, Ease)]) -> f32 {
    let mut from = 0.0;
    for &(to, ms, ease) in keys {
        if t < ms {
            return from + (to - from) * ease.at(t.max(0.0) / ms);
        }
        t -= ms;
        from = to;
    }
    from
}

/// Hearts rising one after the other from `start` ms on.
fn hearts(t: f32, start: f32, n: usize) -> Vec<(Mote, f32, f32, f32, f32)> {
    const LIFE: f32 = 1300.0;
    const FROM: [f32; 4] = [0.3, -0.4, 0.55, -0.1];
    (0..n)
        .filter_map(|i| {
            let k = (t - start - i as f32 * 140.0) / LIFE;
            let solid = if k < 0.2 { k / 0.2 } else { 1.0 - (k - 0.2) / 0.8 };
            (0.0..1.0).contains(&k).then_some((Mote::Heart, FROM[i % FROM.len()] * (1.0 + 0.5 * k), -0.75 - 0.5 * k, 0.24, solid))
        })
        .collect()
}

/// A reaction `t` ms after it began.
fn acting(act: Act, t: f32) -> Pose {
    let p = Pose::default();
    match act {
        Act::Pet => Pose {
            eye: Eye::Happy,
            tilt: track(t, &[(-0.2, 260.0, Out), (-0.2, 1300.0, Out), (0.0, 380.0, InOut)]),
            ear: track(t, &[(-0.35, 220.0, Out), (-0.35, 1500.0, Out), (0.0, 260.0, Out)]),
            blush: track(t, &[(1.0, 250.0, Out), (1.0, 1300.0, Out), (0.0, 400.0, InOut)]),
            high: 1.0 + track(t, &[(-0.07, 200.0, Out), (0.02, 300.0, InOut), (-0.04, 400.0, InOut), (0.0, 400.0, Back)]),
            wide: 1.0 + track(t, &[(0.05, 200.0, Out), (-0.01, 300.0, InOut), (0.03, 400.0, InOut), (0.0, 400.0, Back)]),
            motes: hearts(t, 350.0, 1),
            ..p
        },
        Act::Angry => Pose {
            eye: Eye::Angry,
            frown: true,
            ear: track(t, &[(-1.0, 140.0, Out), (-1.0, 1750.0, Out), (0.0, 260.0, Out)]),
            x: track(t, &[(0.07, 45.0, Out), (-0.07, 60.0, InOut), (0.06, 60.0, InOut), (-0.04, 60.0, InOut), (0.0, 80.0, Out)]),
            high: 1.0 + track(t, &[(-0.1, 120.0, Out), (0.0, 300.0, Back)]),
            red: track(t, &[(1.0, 150.0, Out), (1.0, 1700.0, Out), (0.0, 300.0, InOut)]),
            ..p
        },
        Act::Dizzy => Pose {
            eye: Eye::Spiral(t * 0.009),
            tilt: track(t, &[(4.0 * std::f32::consts::PI, 1300.0, InOut)]),
            yaw: (t * 0.009).sin() * 0.25,
            ..p
        },
        Act::Hearts => Pose {
            eye: Eye::Heart,
            blush: track(t, &[(1.0, 300.0, Out), (1.0, 1200.0, Out), (0.0, 300.0, InOut)]),
            y: track(t, &[(-0.1, 160.0, Out), (0.0, 300.0, Back)]),
            motes: hearts(t, 0.0, 4),
            ..p
        },
        // The ear flicks, the head shakes, then the paw goes over the face twice.
        Act::Scratch => Pose {
            eye: if t < 350.0 { Eye::Line } else if t < 1400.0 { Eye::Wide } else { Eye::Round },
            twitch: track(t, &[(0.45, 60.0, Out), (-0.1, 90.0, InOut), (0.3, 70.0, InOut), (0.0, 120.0, Out)]),
            yaw: track(t, &[(-0.4, 60.0, Out), (0.4, 90.0, InOut), (-0.25, 80.0, InOut), (0.0, 120.0, Out)]),
            paw: track(t - 380.0, &[(1.0, 170.0, InOut), (0.0, 120.0, Out), (1.0, 170.0, InOut), (0.0, 220.0, Out)]),
            motes: [550.0, 840.0]
                .iter()
                .map(|from| (t - from) / 700.0)
                .filter(|k| (0.0..1.0).contains(k))
                .map(|k| (Mote::Claw, 0.3, 0.0, 0.5 * (k * 4.0).min(1.0), 1.0 - k))
                .collect(),
            ..p
        },
    }
}

fn asleep() -> Pose {
    Pose { eye: Eye::Closed, pitch: -0.18, tilt: 0.12, motes: vec![(Mote::Z, 0.85, -0.6, 0.16, 0.9), (Mote::Z, 1.1, -0.95, 0.12, 0.6)], ..Pose::default() }
}

/// Times are in ms, as `GetTickCount64` counts them.
#[derive(Default)]
pub struct Cat {
    /// For what comes by chance.
    seed: u64,
    act: Option<(Act, u64)>,
    /// Where it looks: from, to and since when.
    look: ((f32, f32), (f32, f32), u64),
    blink: u64,
    next_look: u64,
    next_blink: u64,
    next_scratch: u64,
    hovered: Option<u64>,
    clicks: Vec<u64>,
    /// Asleep, or not to move.
    still: bool,
}

impl Cat {
    /// By chance between `from` and `to`.
    fn chance(&mut self, from: f32, to: f32) -> f32 {
        // xorshift: never 0 once it isn't.
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        from + (to - from) * (self.seed % 10_000) as f32 / 10_000.0
    }

    /// How it looks now. `away`: how long nobody touched the PC; `motion`:
    /// Windows' animations are on.
    pub fn now(&mut self, now: u64, away: u32, motion: bool) -> Pose {
        if self.seed == 0 {
            self.seed = now | 1;
            self.plan(now);
        }
        self.act = self.act.filter(|(a, at)| now < at + a.ms());
        if self.act.is_none() && away >= SLEEP_AFTER_MS {
            self.still = true;
            return asleep();
        }
        if std::mem::replace(&mut self.still, !motion) && motion {
            // Woken: nothing of what was missed is caught up.
            self.plan(now);
        }
        if let Some((act, at)) = self.act {
            return acting(act, if motion { (now - at) as f32 } else { STILL_AT });
        }
        if !motion {
            return Pose::default();
        }
        if now >= self.next_scratch && self.hovered.is_none() {
            self.start(Act::Scratch, now);
            return acting(Act::Scratch, 0.0);
        }
        if now >= self.next_look {
            let at = self.looking(now);
            let to = if self.chance(0.0, 1.0) < 0.35 { (0.0, 0.0) } else { (self.chance(-0.5, 0.5), self.chance(-0.22, 0.18)) };
            self.look = (at, to, now);
            self.next_look = now + self.chance(3000.0, 9000.0) as u64;
        }
        if now >= self.next_blink {
            self.blink = now;
            self.next_blink = now + self.chance(3000.0, 7000.0) as u64;
        }
        let (yaw, pitch) = self.looking(now);
        let since = now.saturating_sub(self.blink) as f32;
        let open = 1.0 + if self.blink == 0 { 0.0 } else { track(since, &[(-0.94, 70.0, InOut), (0.0, BLINK_MS - 70.0, Out)]) };
        Pose { yaw, pitch, open, ..Pose::default() }
    }

    fn plan(&mut self, now: u64) {
        self.next_look = now + self.chance(1000.0, 4000.0) as u64;
        self.next_blink = now + self.chance(1500.0, 4000.0) as u64;
        self.next_scratch = now + self.chance(30_000.0, 90_000.0) as u64;
    }

    fn looking(&self, now: u64) -> (f32, f32) {
        let (from, to, since) = self.look;
        let k = InOut.at((now.saturating_sub(since) as f32 / LOOK_MS).min(1.0));
        (from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k)
    }

    fn start(&mut self, act: Act, now: u64) {
        self.act = Some((act, now));
        self.next_scratch = now + self.chance(30_000.0, 90_000.0) as u64;
    }

    /// When it has to be drawn again: at the next frame while it moves, else
    /// when it next does something.
    pub fn next_ms(&self, now: u64) -> u32 {
        let next = if self.still {
            self.act.map_or(now + STILL_MS, |(a, at)| at + a.ms())
        } else if self.act.is_some() || now < self.look.2 + LOOK_MS as u64 || now < self.blink + BLINK_MS as u64 {
            now + FRAME_MS
        } else {
            self.next_look.min(self.next_blink).min(self.next_scratch)
        };
        next.saturating_sub(now).max(FRAME_MS) as u32
    }

    /// Clicked: petted once, angry the second time in a row, then dizzy.
    pub fn click(&mut self, now: u64) {
        self.clicks.retain(|t| now - t < CLICKS_MS);
        self.clicks.push(now);
        let act = match self.clicks.len() {
            1 => Act::Pet,
            2 => Act::Angry,
            _ => Act::Dizzy,
        };
        self.start(act, now);
    }

    /// The pointer is on it, or not any more. True: it has to be drawn.
    pub fn hover(&mut self, on: bool, now: u64) -> bool {
        if !on {
            self.hovered = None;
            return false;
        }
        let since = *self.hovered.get_or_insert(now);
        // Once for each time the pointer comes.
        if since == u64::MAX || now - since < HEARTS_MS || self.act.is_some() {
            return false;
        }
        self.hovered = Some(u64::MAX);
        self.start(Act::Hearts, now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: u64 = 1_000_000;

    #[test]
    fn a_track_goes_through_its_keys_and_stays_at_the_last() {
        let keys = [(1.0, 100.0, Out), (0.0, 100.0, InOut)];
        assert_eq!((track(-5.0, &keys), track(0.0, &keys), track(100.0, &keys), track(150.0, &keys), track(900.0, &keys)), (0.0, 0.0, 1.0, 0.5, 0.0));
        for e in [Out, InOut, Back] {
            assert!((e.at(0.0)).abs() < 1e-5 && (e.at(1.0) - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn every_reaction_ends_as_it_began() {
        for act in [Act::Pet, Act::Angry, Act::Dizzy, Act::Hearts, Act::Scratch] {
            let p = acting(act, act.ms() as f32);
            let turn = p.tilt.rem_euclid(2.0 * std::f32::consts::PI);
            let calm = [turn.min(2.0 * std::f32::consts::PI - turn), p.x, p.y, p.ear, p.twitch, p.paw, p.blush, p.red, p.high - 1.0, p.wide - 1.0];
            assert!(calm.iter().all(|v| v.abs() < 0.01), "{act:?}: {calm:?}");
            assert!(p.motes.is_empty(), "{act:?}");
        }
    }

    #[test]
    fn clicks_in_a_row_pet_it_then_anger_it_then_make_it_dizzy() {
        let mut c = Cat::default();
        c.now(T, 0, true);
        let mut acts = Vec::new();
        for at in [0, 400, 800, 5000] {
            c.click(T + at);
            acts.push(c.act.unwrap().0);
        }
        assert_eq!(acts, [Act::Pet, Act::Angry, Act::Dizzy, Act::Pet]);
        assert_eq!(c.now(T + 5000 + 3000, 0, true).eye, Eye::Round, "over");
    }

    #[test]
    fn the_pointer_resting_on_it_brings_hearts_once() {
        let mut c = Cat::default();
        c.now(T, 0, true);
        assert!(!c.hover(true, T) && !c.hover(true, T + 1900));
        assert!(c.hover(true, T + 2000));
        c.now(T + 9000, 0, true);
        assert!(!c.hover(true, T + 9000), "not again while it stays");
        c.hover(false, T + 9100);
        assert!(!c.hover(true, T + 9200) && c.hover(true, T + 11_200));
    }

    #[test]
    fn it_is_drawn_seldom_and_hardly_ever_while_it_sleeps() {
        let mut c = Cat::default();
        let (mut at, mut drawn) = (T, 0);
        while at < T + 60_000 {
            c.now(at, 0, true);
            at += u64::from(c.next_ms(at));
            drawn += 1;
        }
        assert!((30..480).contains(&drawn), "{drawn} times in a minute");
        assert_eq!(c.now(at, SLEEP_AFTER_MS, true).eye, Eye::Closed);
        assert_eq!(u64::from(c.next_ms(at)), STILL_MS);
        // Awake after hours: one thing at a time, not all it has missed.
        c.now(at + 9_000_000, 0, true);
        assert!(c.act.is_none() && u64::from(c.next_ms(at + 9_000_000)) >= 1000);
        c.now(at + 9_000_100, 0, false);
        assert_eq!(u64::from(c.next_ms(at + 9_000_100)), STILL_MS, "Windows' animations are off");
    }

    #[test]
    fn the_hat_goes_with_the_season_unless_one_is_chosen() {
        let on = |h: Hat, month, day| h.on(Day { year: 2026, month, day });
        assert_eq!([on(Hat::Auto, 10, 5), on(Hat::Auto, 12, 24), on(Hat::Auto, 7, 1), on(Hat::Auto, 3, 21), on(Hat::Auto, 3, 19)], [Hat::Witch, Hat::Santa, Hat::None, Hat::Bayram, Hat::None]);
        assert_eq!((on(Hat::None, 12, 24), on(Hat::Witch, 7, 1)), (Hat::None, Hat::Witch));
    }

    #[test]
    #[ignore = "pictures to look at"]
    fn look_cat() {
        use crate::layout::RectF;
        let looks = [
            Pose::default(),
            Pose { yaw: 0.45, pitch: 0.1, ..Pose::default() },
            Pose { yaw: -0.45, pitch: -0.15, open: 0.4, ..Pose::default() },
            acting(Act::Pet, 900.0),
            acting(Act::Angry, 600.0),
            acting(Act::Dizzy, 1390.0),
            acting(Act::Hearts, 600.0),
            acting(Act::Scratch, 760.0),
            asleep(),
        ];
        let colours = [Colour::White, Colour::Black, Colour::Ginger, Colour::Tabby, Colour::Grey];
        let hats = [Hat::None, Hat::Witch, Hat::Santa, Hat::Bayram, Hat::None];
        for (name, size) in [("cat-big", 80.0), ("cat-real", 30.0)] {
            crate::ui::painter::shot::take(name, (looks.len() as f32 * size) as u32, (colours.len() as f32 * size) as u32, |p| {
                for (y, (c, h)) in colours.iter().zip(hats).enumerate() {
                    for (x, pose) in looks.iter().enumerate() {
                        draw(p, RectF { x: x as f32 * size, y: y as f32 * size, w: size, h: size }, pose, *c, h);
                    }
                }
            });
        }
    }
}
