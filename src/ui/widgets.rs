//! Pieces several screens draw: solid buttons and cards, the hint row,
//! bars and page dots, icons, sunbursts, confetti, the toast and the volume.
// Drawing takes a position, a size and colours.
#![allow(clippy::too_many_arguments)]

use super::app::Ctx;
use super::canvas::{self as cv, alpha, rgb, Canvas};
use super::text::{Face, Text};
use raylib_sys::Color;
use wordbook::i18n::t;

pub const HINT_Y: f32 = 452.0;

/// Grows past 1 and settles, for things popping in.
pub fn pop(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.7 * t * t * t + 1.7 * t * t
}

/// Eases out: fast, then settling.
pub fn ease(t: f32) -> f32 {
    let t = 1.0 - t.clamp(0.0, 1.0);
    1.0 - t * t * t
}

/// A solid block with its darker edge `depth` below.
pub fn block(c: &Canvas, x: f32, y: f32, w: f32, h: f32, r: f32, fill: Color, edge: Color, depth: f32) {
    c.fill(x, y + depth, w, h, r, edge);
    c.fill(x, y, w, h, r, fill);
}

/// A white card with a 2-pixel rim and a solid edge underneath; purple when
/// focused.
pub fn card(c: &Canvas, x: f32, y: f32, w: f32, h: f32, r: f32, focused: bool) {
    let (rim, edge) = if focused { (cv::PURPLE, cv::PURPLE_DARK) } else { (cv::LINE, cv::LINE) };
    outlined(c, x, y, w, h, r, cv::WHITE, rim, edge, if focused { 5.0 } else { 4.0 });
}

/// A block with a rim of `rim` around `fill`.
pub fn outlined(c: &Canvas, x: f32, y: f32, w: f32, h: f32, r: f32, fill: Color, rim: Color, edge: Color, depth: f32) {
    c.fill(x, y + depth, w, h, r, edge);
    c.fill(x, y, w, h, r, rim);
    c.fill(x + 2.0, y + 2.0, w - 4.0, h - 4.0, (r - 2.0).max(0.0), fill);
}

/// A button glyph, centered on `cy`; returns its width.
pub fn glyph(ctx: &Ctx, c: &Canvas, letter: &str, x: f32, cy: f32) -> f32 {
    let color = match letter {
        "A" => cv::GREEN,
        "B" => cv::CORAL,
        "X" => cv::BLUE,
        "Y" => cv::YELLOW,
        _ => rgb(0xcfcaf5),
    };
    let single = letter.chars().count() == 1;
    let size = if single { 11.0 } else { 10.0 };
    let w = if single { 18.0 } else { ctx.text.measure(Face::Bold, letter, size) + 12.0 };
    c.fill(x, cy - 9.0, w, 18.0, 9.0, color);
    let ink = if matches!(letter, "A" | "B" | "X") { cv::WHITE } else { cv::INK };
    c.text_center(&ctx.text, Face::Bold, letter, x + w / 2.0, cy, size, ink);
    w
}

/// The bottom row of button hints, on white or, with `on_color`, over a
/// coloured screen.
pub fn hints(ctx: &Ctx, c: &Canvas, items: &[(&str, &str)], on_color: bool) {
    if !on_color {
        c.fill(0.0, HINT_Y, cv::W, cv::H - HINT_Y, 0.0, cv::WHITE);
        c.fill(0.0, HINT_Y, cv::W, 2.0, 0.0, cv::LINE);
    }
    let label = if on_color { alpha(cv::WHITE, 0.85) } else { cv::MUTED };
    let mut x = 14.0;
    let cy = HINT_Y + 15.0;
    for (letter, text) in items {
        x += glyph(ctx, c, letter, x, cy) + 6.0;
        x += c.text_mid(&ctx.text, Face::Body, text, x, cy, 13.0, label) + 16.0;
    }
}

/// A rounded bar on the light surface, filled to `frac`.
pub fn bar(c: &Canvas, x: f32, y: f32, w: f32, h: f32, frac: f32, color: Color) {
    c.fill(x, y, w, h, h / 2.0, cv::SURFACE);
    let f = frac.clamp(0.0, 1.0);
    if f > 0.0 {
        let fw = (w * f).max(h);
        c.fill(x, y, fw, h, h / 2.0, color);
        if h >= 12.0 && fw > 20.0 {
            c.fill(x + 8.0, y + 3.0, fw - 16.0, 4.0, 2.0, alpha(cv::WHITE, 0.35));
        }
    }
}

/// Page dots, the current one long and purple; `at` may sit between pages.
pub fn dots(c: &Canvas, n: usize, at: f32, cy: f32) {
    let widths: Vec<f32> = (0..n).map(|i| 10.0 + 20.0 * (1.0 - (at - i as f32).abs()).max(0.0)).collect();
    let total: f32 = widths.iter().sum::<f32>() + 8.0 * (n as f32 - 1.0);
    let mut x = (cv::W - total) / 2.0;
    for (i, w) in widths.iter().enumerate() {
        let on = (1.0 - (at - i as f32).abs()).max(0.0);
        let color = if on > 0.5 { cv::PURPLE } else { cv::LINE };
        c.fill(x, cy - 5.0, *w, 10.0, 5.0, color);
        x += w + 8.0;
    }
}

pub fn star(c: &Canvas, cx: f32, cy: f32, r: f32, color: Color) {
    let point = |k: i32, radius: f32| {
        let a = (k as f32 * 36.0 - 90.0).to_radians();
        (cx + radius * a.cos(), cy + radius * a.sin())
    };
    for k in 0..5 {
        let (left, right) = (point(k * 2 - 1, r * 0.45), point(k * 2 + 1, r * 0.45));
        c.triangle(left, point(k * 2, r), right, color);
        c.triangle((cx, cy), left, right, color);
    }
}

pub fn check(c: &Canvas, cx: f32, cy: f32, s: f32, color: Color) {
    let w = s * 0.16;
    c.line(cx - s * 0.32, cy, cx - s * 0.08, cy + s * 0.24, w, color);
    c.line(cx - s * 0.08, cy + s * 0.24, cx + s * 0.34, cy - s * 0.24, w, color);
}

pub fn cross(c: &Canvas, cx: f32, cy: f32, s: f32, color: Color) {
    let (d, w) = (s * 0.3, s * 0.12);
    c.line(cx - d, cy - d, cx + d, cy + d, w, color);
    c.line(cx - d, cy + d, cx + d, cy - d, w, color);
}

/// A chevron pointing right.
pub fn chevron(c: &Canvas, cx: f32, cy: f32, s: f32, thick: f32, color: Color) {
    c.line(cx - s * 0.2, cy - s * 0.4, cx + s * 0.2, cy, thick, color);
    c.line(cx + s * 0.2, cy, cx - s * 0.2, cy + s * 0.4, thick, color);
}

/// A play triangle.
pub fn play(c: &Canvas, cx: f32, cy: f32, s: f32, color: Color) {
    c.triangle((cx - s * 0.32, cy - s * 0.4), (cx - s * 0.32, cy + s * 0.4), (cx + s * 0.4, cy), color);
}

/// A circular arrow, for reviewing.
pub fn again(c: &Canvas, cx: f32, cy: f32, s: f32, color: Color) {
    let r = s * 0.34;
    c.ring(cx, cy, r - s * 0.07, r + s * 0.07, -60.0, 230.0, color);
    let a = (-60.0f32).to_radians();
    let (tx, ty) = (cx + r * a.cos(), cy + r * a.sin());
    c.triangle((tx - s * 0.17, ty - s * 0.06), (tx + s * 0.13, ty - s * 0.12), (tx + s * 0.02, ty + s * 0.18), color);
}

/// A speaker with sound waves, waving while `playing`.
pub fn speaker(c: &Canvas, cx: f32, cy: f32, s: f32, color: Color, time: f64, playing: bool) {
    c.fill(cx - s * 0.42, cy - s * 0.14, s * 0.2, s * 0.28, s * 0.03, color);
    c.triangle((cx - s * 0.26, cy - s * 0.14), (cx - s * 0.26, cy + s * 0.14), (cx - s * 0.02, cy - s * 0.36), color);
    c.triangle((cx - s * 0.26, cy + s * 0.14), (cx - s * 0.02, cy + s * 0.36), (cx - s * 0.02, cy - s * 0.36), color);
    for k in 0..2 {
        let phase = if playing { ((time * 4.0 - k as f64 * 0.6).sin() * 0.5 + 0.5) as f32 } else { 1.0 };
        let r = s * (0.2 + 0.18 * k as f32);
        c.ring(cx + s * 0.04, cy, r, r + s * 0.08, -50.0, 50.0, alpha(color, 0.35 + 0.65 * phase));
    }
}

/// A sunburst of `n` rays turned by `turn` degrees, between two radii.
pub fn rays(c: &Canvas, cx: f32, cy: f32, inner: f32, outer: f32, n: usize, turn: f32, color: Color) {
    let step = 360.0 / n as f32;
    for k in 0..n {
        let a0 = (turn + k as f32 * step).to_radians();
        let a1 = (turn + k as f32 * step + step / 2.0).to_radians();
        let p = |a: f32, r: f32| (cx + r * a.cos(), cy + r * a.sin());
        c.triangle(p(a0, inner), p(a0, outer), p(a1, outer), color);
        c.triangle(p(a0, inner), p(a1, outer), p(a1, inner), color);
    }
}

fn noise(k: f32) -> f32 {
    ((k * 12.9898).sin() * 43_758.547).fract().abs()
}

/// Confetti falling for `t` seconds.
pub fn confetti(c: &Canvas, t: f32) {
    const COLORS: [Color; 5] = [cv::PURPLE, cv::YELLOW, cv::GREEN, cv::CORAL, cv::BLUE];
    if t > 3.2 {
        return;
    }
    for k in 0..60 {
        let k = k as f32 + 1.0;
        let start = noise(k) * 0.6;
        let tt = t - start;
        if tt < 0.0 {
            continue;
        }
        let x = noise(k + 0.3) * cv::W + (tt * 3.0 + k).sin() * 14.0;
        let y = -20.0 + tt * (170.0 + 120.0 * noise(k + 0.7));
        let w = 7.0 + 4.0 * noise(k + 0.9);
        let h = 4.0 + 8.0 * (tt * 6.0 + k).cos().abs();
        let fade = (3.2 - t).clamp(0.0, 1.0);
        c.fill(x, y, w, h, 2.0, alpha(COLORS[k as usize % 5], fade));
    }
}

/// The size at which `s` fits `width`, from `size` down to `min`.
pub fn fit_size(text: &Text, face: Face, s: &str, size: f32, min: f32, width: f32) -> f32 {
    let w = text.measure(face, s, size);
    if w <= width {
        size
    } else {
        (size * width / w).max(min)
    }
}

pub fn toast(ctx: &Ctx, c: &Canvas, s: &str) {
    let w = (ctx.text.measure(Face::Body, s, 16.0) + 40.0).min(600.0);
    let x = (cv::W - w) / 2.0;
    c.fill(x, 196.0, w, 44.0, 14.0, cv::INK);
    let s = ctx.text.fit(Face::Body, s, 16.0, w - 40.0);
    c.text_center(&ctx.text, Face::Body, &s, cv::W / 2.0, 218.0, 16.0, cv::WHITE);
}

pub fn volume(ctx: &Ctx, c: &Canvas, level: f32) {
    let (x, y, w) = (cv::W / 2.0 - 130.0, 20.0, 260.0);
    c.fill(x, y, w, 44.0, 22.0, cv::INK);
    c.text_mid(&ctx.text, Face::Body, t("volume"), x + 18.0, y + 22.0, 15.0, cv::WHITE);
    c.fill(x + 80.0, y + 18.0, w - 130.0, 8.0, 4.0, alpha(cv::WHITE, 0.2));
    c.fill(x + 80.0, y + 18.0, ((w - 130.0) * level.clamp(0.0, 1.0)).max(8.0), 8.0, 4.0, cv::YELLOW);
    let n = format!("{}", (level * 100.0).round());
    c.text_right(&ctx.text, Face::Bold, &n, x + w - 16.0, y + 22.0, 15.0, cv::WHITE);
}

/// A screen's title at the top left.
pub fn title(ctx: &Ctx, c: &Canvas, s: &str) {
    c.text_mid(&ctx.text, Face::Title, s, 28.0, 31.0, 24.0, cv::INK);
}

/// A badge's disc with its picture: coloured when earned, grey when not.
pub fn badge_disc(ctx: &mut Ctx, c: &Canvas, badge: &wordbook::badges::Badge, cx: f32, cy: f32, r: f32, earned: bool) {
    let fill = if earned { rgb(badge.color) } else { rgb(0xf0eff6) };
    c.circle(cx, cy, r, cv::WHITE);
    c.circle(cx, cy, r * 0.9, fill);
    if let Some(tex) = ctx.badge_icon(badge.icon) {
        let tint = if earned { cv::WHITE } else { Color { r: 150, g: 150, b: 165, a: 80 } };
        c.texture_fit(&tex, cx - r / 2.0, cy - r / 2.0, r, r, tint);
    }
}

/// The flame used for streaks.
pub fn flame(ctx: &mut Ctx, c: &Canvas, cx: f32, cy: f32, s: f32) {
    if let Some(tex) = ctx.badge_icon("1f525") {
        c.texture_fit(&tex, cx - s / 2.0, cy - s / 2.0, s, s, cv::WHITE);
    }
}
