//! How the cat looks. Its shapes and the way the head turns are those of the
//! 1.x cat (src/mascot/catEngine.ts), which is derived from Coucou's bot
//! engine; no Coucou artwork is used. That engine's licence:
//!
//!
//! Copyright (c) 2026 Louis Raillé
//!
//! Permission is hereby granted, free of charge, to any person obtaining a copy
//! of this software and associated documentation files (the "Software"), to deal
//! in the Software without restriction, including without limitation the rights
//! to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
//! copies of the Software, and to permit persons to whom the Software is
//! furnished to do so, subject to the following conditions:
//!
//! The above copyright notice and this permission notice shall be included in all
//! copies or substantial portions of the Software.
//!
//! THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
//! IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
//! FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
//! AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
//! LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
//! OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
//! SOFTWARE.

use std::f32::consts::PI;

use windows::Foundation::Numerics::{Matrix3x2, Vector2};

use super::{Colour, Eye, Hat, Mote, Pose};
use crate::config::Rgba;
use crate::layout::RectF;
use crate::ui::painter::Painter;

/// The cat from ear tip to chin, and the head's half axes, in units of its
/// radius.
const HEIGHT: f32 = 2.38;
const RX: f32 = 1.1;
const RY: f32 = 0.9;
/// How much of the height it is given it fills: hearts and hats need room.
const FILL: f32 = 0.78;
/// Hats sit this far up the head.
const CROWN: f32 = 1.15;
const HEART: Rgba = Rgba(0xFF, 0x4D, 0x6D, 0xFF);

struct Fur {
    top: Rgba,
    bottom: Rgba,
    ear: Rgba,
    cheek: Rgba,
    ink: Rgba,
    pupil: Option<Rgba>,
    mouth: Rgba,
    stripes: Option<Rgba>,
    muzzle: Option<Rgba>,
    rim: Option<Rgba>,
}

const fn hex(c: u32) -> Rgba {
    Rgba((c >> 16) as u8, (c >> 8) as u8, c as u8, 0xFF)
}

const fn see_through(c: u32, a: u8) -> Rgba {
    Rgba((c >> 16) as u8, (c >> 8) as u8, c as u8, a)
}

fn fur(c: Colour) -> Fur {
    let plain = |top, bottom, ear, cheek, ink, mouth| Fur { top: hex(top), bottom: hex(bottom), ear: hex(ear), cheek: hex(cheek), ink: hex(ink), pupil: None, mouth: hex(mouth), stripes: None, muzzle: None, rim: None };
    match c {
        Colour::White => plain(0xFFFFFF, 0xD9DAE0, 0xF6A9BA, 0xFF8CA5, 0x16110F, 0x2A1F1C),
        Colour::Black => Fur { pupil: Some(hex(0x0E0F08)), rim: Some(see_through(0xFFFFFF, 0x47)), ..plain(0x4A4A52, 0x141418, 0xB9707F, 0xEB6E8C, 0xD6E25E, 0xC9C9D2) },
        Colour::Ginger => Fur { stripes: Some(see_through(0xBE5F19, 0x8C)), muzzle: Some(hex(0xFFF3E2)), ..plain(0xFFC978, 0xE58A35, 0xF5A89C, 0xFF786E, 0x1C120B, 0x4A2A18) },
        Colour::Tabby => Fur { stripes: Some(see_through(0x3C3026, 0xBF)), muzzle: Some(hex(0xEFE8DE)), ..plain(0xABA091, 0x75695D, 0xE3A1A8, 0xF0828C, 0x15100C, 0x3A2E26) },
        Colour::Grey => plain(0xC3C8D1, 0x868C98, 0xEEA8B7, 0xFF87A0, 0x14161B, 0x2B2D33),
    }
}

fn at(x: f32, y: f32) -> Vector2 {
    Vector2 { x, y }
}

fn shift(x: f32, y: f32) -> Matrix3x2 {
    Matrix3x2 { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, m31: x, m32: y }
}

fn grow(x: f32, y: f32) -> Matrix3x2 {
    Matrix3x2 { m11: x, m12: 0.0, m21: 0.0, m22: y, m31: 0.0, m32: 0.0 }
}

fn turn(a: f32) -> Matrix3x2 {
    let (s, c) = a.sin_cos();
    Matrix3x2 { m11: c, m12: s, m21: -s, m22: c, m31: 0.0, m32: 0.0 }
}

fn alpha(c: Rgba, a: f32) -> Rgba {
    Rgba(c.0, c.1, c.2, (f32::from(c.3) * a.clamp(0.0, 1.0)) as u8)
}

/// Part of an ellipse, from angle `a` to `b` (0 is right, PI/2 down).
fn arc(x: f32, y: f32, rx: f32, ry: f32, a: f32, b: f32) -> Vec<Vector2> {
    const STEPS: usize = 24;
    (0..=STEPS).map(|i| a + (b - a) * i as f32 / STEPS as f32).map(|t| at(x + t.cos() * rx, y + t.sin() * ry)).collect()
}

fn oval(x: f32, y: f32, rx: f32, ry: f32) -> Vec<Vector2> {
    arc(x, y, rx, ry, 0.0, 2.0 * PI)
}

/// Lines and curves through control points: `(control, end)`, each starting
/// where the one before ended.
fn curves(start: (f32, f32), parts: &[((f32, f32), (f32, f32))]) -> Vec<Vector2> {
    const STEPS: usize = 10;
    let mut from = start;
    let mut out = vec![at(from.0, from.1)];
    for &(c, to) in parts {
        out.extend((1..=STEPS).map(|i| i as f32 / STEPS as f32).map(|t| {
            let (a, b, d) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
            at(a * from.0 + b * c.0 + d * to.0, a * from.1 + b * c.1 + d * to.1)
        }));
        from = to;
    }
    out
}

fn heart(s: f32) -> Vec<Vector2> {
    (0..=32)
        .map(|i| i as f32 / 32.0 * 2.0 * PI)
        .map(|t| at(s * 0.06 * 0.65 * 16.0 * t.sin().powi(3), -s * 0.04 * (13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos())))
        .collect()
}

/// A place on the round head, and how much it is turned away there.
struct Spot {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    /// Seen at all when above 0.
    seen: f32,
}

impl Pose {
    fn spot(&self, yaw: f32, pitch: f32) -> Spot {
        let (a, p) = (yaw + self.yaw, pitch + self.pitch);
        Spot { x: a.sin() * p.cos() * RX, y: -p.sin() * RY, w: a.cos().max(0.18), h: p.cos().max(0.18), seen: a.cos() * p.cos() }
    }
}

/// Draws it in the middle of `r`, its chin near the bottom.
pub fn draw(p: &mut Painter, r: RectF, pose: &Pose, colour: Colour, hat: Hat) {
    let fur = fur(colour);
    let size = r.h * FILL;
    let unit = size / HEIGHT;
    // The least a line may be, in units: thinner ones vanish.
    let thin = 0.6 / unit;
    let place = grow(unit, unit) * shift(r.x + r.w / 2.0, r.y + r.h - size / 2.0 - (r.h - size) * 0.25);
    // The head is below the middle, as the ears stick up. It is squeezed
    // from the chin.
    let head = shift(0.0, -RY) * grow(pose.wide, pose.high) * shift(0.0, RY) * turn(pose.tilt) * shift(pose.x, 0.28 + pose.y) * place;
    p.moved(head, |p| {
        ears(p, pose, &fur, thin);
        face(p, pose, &fur, thin);
        hat_on(p, pose, hat, thin);
        if pose.paw > 0.01 {
            paw(p, pose.paw, &fur, thin);
        }
    });
    p.moved(shift(0.0, 0.28) * place, |p| motes(p, pose, thin));
}

fn furry(p: &mut Painter, pts: &[Vector2], fur: &Fur) {
    p.fill_polygon(pts, fur.bottom);
    p.fill_fading(pts, fur.top, at(0.77, -1.17), at(-0.88, 0.81));
}

fn ears(p: &mut Painter, pose: &Pose, fur: &Fur, thin: f32) {
    // The far one first: the near one overlaps it.
    for side in if pose.yaw >= 0.0 { [-1.0, 1.0] } else { [1.0, -1.0] } {
        let a: f32 = side * 0.56 + pose.yaw * 0.9;
        let w = 0.9 * (0.55 + 0.45 * a.cos().max(0.0));
        let h = 0.84 * (1.0 - pose.pitch * 0.35) * (1.0 + pose.ear * 0.25);
        let lean = side * (0.22 - pose.ear * 0.75) + pose.yaw * 0.25 + if side > 0.0 { pose.twitch } else { 0.0 };
        let ear = |w: f32, h: f32| {
            let tip = side * w * 0.08;
            let r = 0.1;
            curves((-w / 2.0, h * 0.35), &[((-w / 2.0, 0.1), (-w / 2.0 + 0.02, 0.0)), ((tip - w * 0.3, -h * 0.55), (tip - r, -h * 0.86)), ((tip, -h * 1.04), (tip + r, -h * 0.86)), ((tip + w * 0.3, -h * 0.55), (w / 2.0 - 0.02, 0.0)), ((w / 2.0, 0.1), (w / 2.0, h * 0.35))])
        };
        p.moved(turn(lean) * shift(a.sin() * RX * 0.8, -RY * 0.7 + pose.pitch * RY * 0.3), |p| {
            let outer = ear(w, h);
            furry(p, &outer, fur);
            if let Some(rim) = fur.rim {
                p.stroke(&outer, thin.max(0.035), rim);
            }
            let inner: Vec<_> = ear(w * 0.52, h * 0.66).iter().map(|v| at(v.x + pose.yaw.sin() * w * 0.12, v.y - h * 0.02)).collect();
            p.fill_polygon(&inner, alpha(fur.ear, a.cos() * 1.6 - 0.1));
        });
    }
}

/// The head's outline: rounder than an ellipse, with fuller cheeks.
fn head_shape() -> Vec<Vector2> {
    let bent = |v: f32| v.signum() * v.abs().powf(2.0 / 2.35);
    (0..=64)
        .map(|i| i as f32 / 64.0 * 2.0 * PI)
        .map(|a| {
            let (s, c) = a.sin_cos();
            at(RX * bent(c) * if s > 0.0 { 1.0 + 0.04 * (PI * s).sin() } else { 1.0 }, RY * bent(s))
        })
        .collect()
}

fn face(p: &mut Painter, pose: &Pose, fur: &Fur, thin: f32) {
    let head = head_shape();
    furry(p, &head, fur);
    if pose.red > 0.01 {
        p.fill_fading(&head, alpha(Rgba(0xF4, 0x50, 0x5E, 0x60), pose.red), at(0.0, RY), at(0.0, -RY));
    }
    // Light from the upper right, moving a little as the head turns.
    p.glow(RX * 0.34 - pose.yaw.sin() * RX * 0.25, -RY * 0.48, 0.5, Rgba(0xFF, 0xFF, 0xFF, 0x60));
    if let Some(rim) = fur.rim {
        p.stroke(&head, thin.max(0.035), rim);
    }
    if let Some(c) = fur.muzzle {
        for side in [-1.0, 1.0] {
            let s = pose.spot(side * 0.17, -0.3);
            p.fill_polygon(&oval(s.x, s.y, 0.28 * s.w, 0.22 * s.h), c);
        }
    }
    if let Some(c) = fur.stripes {
        let mut stripe = |from: (f32, f32), to: (f32, f32), w: f32| {
            let (a, b) = (pose.spot(from.0, from.1), pose.spot(to.0, to.1));
            if a.seen > 0.05 && b.seen > 0.05 {
                p.stroke(&[at(a.x, a.y), at(b.x, b.y)], w * a.w, c);
            }
        };
        for a in [-0.2, 0.0, 0.2] {
            stripe((a, 0.95), (a * 0.8, 0.62), if a == 0.0 { 0.11 } else { 0.085 });
        }
        for side in [-1.0, 1.0] {
            for y in [-0.08, -0.26] {
                stripe((side * 1.2, y + 0.03), (side * 1.0, y), 0.075);
            }
        }
    }
    for side in [-1.0, 1.0] {
        let s = pose.spot(side * 0.72, -0.24);
        if s.seen > 0.3 {
            p.glow(s.x, s.y, 0.2, alpha(fur.cheek, 0.45 + 0.45 * pose.blush));
        }
        let s = pose.spot(side * 0.44, -0.02);
        p.moved(grow(s.w, s.h) * shift(s.x, s.y), |p| eye(p, pose, fur, side));
    }
    let s = pose.spot(0.0, -0.27);
    p.moved(grow(s.w, s.h) * shift(s.x, s.y), |p| {
        let w = thin.max(0.06);
        if pose.frown {
            return p.stroke(&arc(0.0, 0.11, 0.11, 0.11, PI * 1.2, PI * 1.8), w, fur.mouth);
        }
        for x in [-0.1, 0.1] {
            p.stroke(&arc(x, 0.0, 0.1, 0.1, PI * 0.05, PI * 0.95), w, fur.mouth);
        }
    });
}

fn eye(p: &mut Painter, pose: &Pose, fur: &Fur, side: f32) {
    let (w, h) = (0.27, 0.29);
    let mut round = |k: f32, lid: Option<f32>| {
        let (w, h) = (w * k, (h * k * pose.open).max(w * 0.22));
        let mut pts = oval(0.0, 0.0, w / 2.0, h / 2.0);
        if let Some(slant) = lid {
            // A lid hangs over it, low at the nose.
            pts.iter_mut().for_each(|v| v.y = v.y.max(-h * 0.05 - v.x / w * slant));
        }
        p.fill_polygon(&pts, fur.ink);
        if let Some(c) = fur.pupil.filter(|_| h > w * 0.5) {
            p.fill_polygon(&oval(0.0, h * 0.03, w * 0.2, h * if lid.is_some() { 0.25 } else { 0.4 }), c);
        }
        if pose.open > 0.6 && lid.is_none() {
            p.circle(w * 0.17, -h * 0.2, w * 0.17, Rgba(0xFF, 0xFF, 0xFF, 0xF2));
        }
    };
    match pose.eye {
        Eye::Round => round(1.0, None),
        Eye::Wide => round(1.14, None),
        Eye::Angry => round(1.1, Some(side * h * 0.64)),
        Eye::Line => p.stroke(&[at(-w * 0.55, side * 0.03), at(w * 0.55, -side * 0.03)], w * 0.36, fur.ink),
        Eye::Happy => p.stroke(&arc(0.0, h * 0.22, w * 0.62, w * 0.62, PI * 1.15, PI * 1.85), w * 0.38, fur.ink),
        Eye::Closed => p.stroke(&arc(0.0, -h * 0.12, w * 0.6, w * 0.6, PI * 0.18, PI * 0.82), w * 0.3, fur.ink),
        Eye::Heart => p.fill_polygon(&heart(w * 1.15), HEART),
        Eye::Spiral(by) => {
            let pts: Vec<_> = (0..70).map(|i| i as f32 * 0.2).map(|a| (w * (0.05 + a * 0.045), a + by * side)).map(|(r, a)| at(a.cos() * r, a.sin() * r)).collect();
            p.stroke(&pts, w * 0.18, fur.ink);
        }
    }
}

fn paw(p: &mut Painter, k: f32, fur: &Fur, thin: f32) {
    const R: f32 = 0.3;
    p.moved(turn(-0.6) * shift(1.25 - 1.1 * k, -0.35 + 0.9 * k), |p| {
        let pts = oval(0.0, 0.0, R, R * 0.85);
        p.fill_polygon(&pts, fur.bottom);
        p.fill_fading(&pts, fur.top, at(R, -R), at(-R, R));
        p.stroke(&pts, thin.max(0.03), fur.rim.unwrap_or(Rgba(0, 0, 0, 0x30)));
        p.fill_polygon(&oval(0.0, R * 0.2, R * 0.36, R * 0.28), fur.ear);
        for b in [-1.0f32, 0.0, 1.0] {
            p.circle(b * R * 0.4, -R * 0.38 + b.abs() * R * 0.1, R * 0.14, fur.ear);
        }
    });
}

fn hat_on(p: &mut Painter, pose: &Pose, hat: Hat, thin: f32) {
    let s = pose.spot(0.0, CROWN);
    // How much the hat points at us: brims get rounder, heights shorter.
    let z = pose.yaw.cos() * (CROWN + pose.pitch).cos();
    let flat = z.abs().clamp(0.14, 0.6);
    let tall = (1.0 - (z * z).min(0.75)).sqrt();
    p.moved(turn(s.x.atan2(-s.y)) * shift(s.x, s.y), |p| match hat {
        Hat::Auto | Hat::None => {}
        Hat::Witch => witch(p, flat, tall, thin),
        Hat::Santa => santa(p, flat, tall, pose.yaw),
        Hat::Bayram => fez(p, flat, tall, pose.yaw, thin),
    });
}

fn witch(p: &mut Painter, flat: f32, tall: f32, thin: f32) {
    let (bw, cw, h) = (0.74, 0.34, 0.92 * tall);
    let (brim, rim) = (hex(0x4E2491), Rgba(0xFF, 0xFF, 0xFF, 0x47));
    let edge = thin.max(0.035);
    p.fill_polygon(&oval(0.0, 0.0, bw, bw * flat), brim);
    p.stroke(&oval(0.0, 0.0, bw, bw * flat), edge, rim);
    let cone = curves((-cw, 0.0), &[
        ((-cw * 0.35, -h * 0.55), (-cw * 0.05, -h * 0.9)),
        ((cw * 0.3, -h * 1.06), (cw * 0.95, -h * 0.9)),
        ((cw * 0.3, -h * 0.8), (cw * 0.32, -h * 0.62)),
        ((cw * 0.45, -h * 0.25), (cw, 0.0)),
    ]);
    p.fill_polygon(&cone, hex(0x5A2AA3));
    p.fill_fading(&cone, hex(0x9A62E6), at(cw, -h), at(-cw, 0.0));
    p.stroke(&cone, edge, rim);
    let (low, high) = (-h * 0.13, -h * 0.27);
    p.fill_polygon(&[at(-cw * 0.86, low), at(-cw * 0.72, high), at(cw * 0.54, high), at(cw * 0.72, low)], hex(0xF29A2E));
    // The brim's near half is in front.
    p.fill_polygon(&arc(0.0, 0.0, bw, bw * flat, 0.0, PI), brim);
    p.stroke(&arc(0.0, 0.0, bw, bw * flat, 0.0, PI), edge, rim);
}

fn santa(p: &mut Painter, flat: f32, tall: f32, yaw: f32) {
    let (bw, h) = (0.5, 0.95 * tall);
    let tip = (0.6 * yaw.cos(), -h * 0.6);
    let cap = curves((-bw * 0.9, 0.0), &[((-bw * 0.55, -h * 1.08), tip), ((bw * 0.25, -h * 0.55), (bw * 0.9, 0.0))]);
    p.fill_polygon(&cap, hex(0xB3161B));
    p.fill_fading(&cap, hex(0xF0473F), at(bw, -h), at(-bw, 0.0));
    let (white, shade) = (hex(0xFFFFFF), Rgba(0, 0, 0, 0x2E));
    for (down, c) in [(0.04, shade), (0.0, white)] {
        for i in 0..=6 {
            let (s, x) = (i as f32 / 6.0 * PI).sin_cos();
            p.circle(x * bw, s * bw * flat + down, 0.12, c);
        }
    }
    p.circle(tip.0, tip.1 + 0.03, 0.17, shade);
    p.circle(tip.0, tip.1, 0.16, white);
}

fn fez(p: &mut Painter, flat: f32, tall: f32, yaw: f32, thin: f32) {
    let (low, top, h) = (0.33, 0.27, 0.56 * tall);
    let side = top * 1.12 * yaw.cos();
    let tassel = |p: &mut Painter| {
        // Gold on its edge too: black alone vanishes on the island.
        let gold = hex(0xE3B341);
        p.stroke(&curves((0.0, -h - top * flat * 0.3), &[((side, -h - top * flat), (side, -h * 0.45))]), thin.max(0.06), gold);
        let end = oval(side, -h * 0.3, 0.07, 0.14);
        p.fill_polygon(&end, hex(0x141414));
        p.stroke(&end, thin.max(0.03), gold);
    };
    let behind = yaw.sin() > 0.2;
    if behind {
        tassel(p);
    }
    let mut body = arc(0.0, 0.0, low, low * flat, 0.0, PI);
    body.extend(arc(0.0, -h, top, top * flat, PI, 0.0));
    p.fill_polygon(&body, hex(0xA3161A));
    p.fill_fading(&body, hex(0xE8433A), at(low, 0.0), at(-low, 0.0));
    p.fill_polygon(&oval(0.0, -h, top, top * flat), hex(0xB81D22));
    if !behind {
        tassel(p);
    }
}

fn motes(p: &mut Painter, pose: &Pose, thin: f32) {
    for &(kind, x, y, size, solid) in &pose.motes {
        p.moved(shift(x, y), |p| match kind {
            Mote::Heart => p.fill_polygon(&heart(size), alpha(HEART, solid)),
            Mote::Claw => {
                for o in [-0.14, 0.0, 0.14] {
                    p.stroke(&[at(o + size * 0.25, -size / 2.0), at(o - size * 0.25, size / 2.0)], thin.max(0.05), alpha(hex(0xFFFFFF), 0.9 * solid));
                }
            }
            Mote::Z => p.stroke(&[at(-size, -size), at(size, -size), at(-size, size), at(size, size)], thin.max(0.07), alpha(hex(0xD1DBEB), solid)),
        });
    }
}
