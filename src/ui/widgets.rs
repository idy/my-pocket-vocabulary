//! Pieces several screens draw: solid buttons and cards, the hint row,
//! bars and page dots, icons, sunbursts, confetti, the toast and the volume.
// Drawing takes a position, a size and colours.
#![allow(clippy::too_many_arguments)]

use super::app::Ctx;
use super::canvas::{self as cv, alpha, rgb, Canvas};
use super::text::{Face, Text};
use raylib_sys::Color;
use wordbook::art;
use wordbook::i18n::t;

/// The top of the hint row, 44 high.
pub const HINT_Y: f32 = 436.0;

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
    glyph_on(ctx, c, letter, x, cy, false)
}

fn glyph_on(ctx: &Ctx, c: &Canvas, letter: &str, x: f32, cy: f32, on_color: bool) -> f32 {
    let (bg, ink, round) = match letter {
        "A" => (cv::GREEN, cv::WHITE, 12.0),
        "B" => (cv::CORAL, cv::WHITE, 12.0),
        "X" => (cv::BLUE, cv::WHITE, 12.0),
        "Y" => (cv::YELLOW, rgb(0x5b4300), 12.0),
        _ if on_color => (alpha(cv::WHITE, 0.22), cv::WHITE, 8.0),
        _ => (cv::PURPLE_SOFT, cv::PURPLE_DARK, 8.0),
    };
    let size = 12.0;
    let w = (ctx.text.measure(Face::Bold, letter, size) + 12.0).max(24.0);
    c.fill(x, cy - 12.0, w, 24.0, round, bg);
    c.text_center(&ctx.text, Face::Bold, letter, x + w / 2.0, cy, size, ink);
    w
}

/// The bottom row of button hints, on white or, with `on_color`, over a
/// coloured screen.
pub fn hints(ctx: &Ctx, c: &Canvas, items: &[(&str, &str)], on_color: bool) {
    if on_color {
        c.fill(0.0, HINT_Y, cv::W, 1.0, 0.0, alpha(cv::WHITE, 0.22));
    } else {
        c.fill(0.0, HINT_Y, cv::W, cv::H - HINT_Y, 0.0, cv::WHITE);
        c.fill(0.0, HINT_Y, cv::W, 1.0, 0.0, cv::LINE);
    }
    let label = if on_color { alpha(cv::WHITE, 0.9) } else { cv::MUTED };
    let mut x = 18.0;
    let cy = HINT_Y + 22.0;
    for (letter, text) in items {
        x += glyph_on(ctx, c, letter, x, cy, on_color) + 6.0;
        x += c.text_mid(&ctx.text, Face::Bold, text, x, cy, 14.0, label) + 20.0;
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

/// A picture filling its box with rounded corners; a blank pale card when
/// there is none.
pub fn picture(ctx: &mut Ctx, c: &Canvas, path: Option<&std::path::Path>, x: f32, y: f32, w: f32, h: f32, r: f32) {
    photo(ctx, c, path, (x, y, w, h), r);
}

/// Headphones, for Listen.
pub fn headphones(c: &Canvas, cx: f32, cy: f32, s: f32, color: Color) {
    let r = s * 0.36;
    c.ring(cx, cy + s * 0.05, r - s * 0.07, r, 180.0, 360.0, color);
    c.fill(cx - r - s * 0.04, cy + s * 0.02, s * 0.22, s * 0.34, s * 0.08, color);
    c.fill(cx + r - s * 0.18, cy + s * 0.02, s * 0.22, s * 0.34, s * 0.08, color);
}

/// Two cards, for Learn.
pub fn cards(c: &Canvas, cx: f32, cy: f32, s: f32, color: Color, bg: Color) {
    c.fill(cx - s * 0.36, cy - s * 0.26, s * 0.5, s * 0.66, s * 0.08, alpha(color, 0.6));
    c.fill(cx - s * 0.18, cy - s * 0.4, s * 0.54, s * 0.7, s * 0.08, color);
    c.fill(cx - s * 0.06, cy - s * 0.24, s * 0.3, s * 0.06, s * 0.03, bg);
    c.fill(cx - s * 0.06, cy - s * 0.1, s * 0.2, s * 0.06, s * 0.03, bg);
}

/// A small keyboard, for Practice.
pub fn keyboard(c: &Canvas, cx: f32, cy: f32, s: f32, color: Color, bg: Color) {
    c.fill(cx - s * 0.44, cy - s * 0.28, s * 0.88, s * 0.56, s * 0.1, color);
    for row in 0..2 {
        for k in 0..4 {
            let x = cx - s * 0.32 + k as f32 * s * 0.18;
            c.fill(x, cy - s * 0.16 + row as f32 * s * 0.16, s * 0.1, s * 0.09, s * 0.02, bg);
        }
    }
    c.fill(cx - s * 0.22, cy + s * 0.15, s * 0.44, s * 0.06, s * 0.03, bg);
}

/// A cloud with an arrow down, for what is still to download.
pub fn cloud(c: &Canvas, cx: f32, cy: f32, s: f32, color: Color) {
    c.circle(cx - s * 0.2, cy + s * 0.05, s * 0.2, color);
    c.circle(cx + s * 0.05, cy - s * 0.08, s * 0.26, color);
    c.circle(cx + s * 0.28, cy + s * 0.08, s * 0.17, color);
    c.fill(cx - s * 0.2, cy + s * 0.05, s * 0.48, s * 0.2, 0.0, color);
    c.fill(cx - s * 0.03, cy - s * 0.02, s * 0.08, s * 0.22, 0.0, cv::WHITE);
    c.triangle((cx - s * 0.13, cy + s * 0.16), (cx + s * 0.15, cy + s * 0.16), (cx + s * 0.01, cy + s * 0.3), cv::WHITE);
}

/// A small spinner, turning with `time`.
pub fn spinner(c: &Canvas, cx: f32, cy: f32, r: f32, color: Color, time: f64) {
    let a = (time * 300.0 % 360.0) as f32;
    c.ring(cx, cy, r * 0.7, r, a, a + 270.0, color);
}

/// `text` in up to `max_lines` lines of `width`, with every occurrence of
/// `word` in the second colour: the whole word in English, its characters in
/// Chinese. The first line's middle is at `at.1`; lines are centred on
/// `at.0`, or start there when `centred` is false.
pub fn highlighted(
    ctx: &Ctx,
    c: &Canvas,
    text: &str,
    word: &str,
    chinese: bool,
    at: (f32, f32),
    size: f32,
    width: f32,
    colors: (Color, Color),
    max_lines: usize,
    centred: bool,
) {
    let chars: Vec<char> = text.chars().collect();
    let mut lit = vec![false; chars.len()];
    if chinese {
        for (k, ch) in chars.iter().enumerate() {
            lit[k] = wordbook::practice::is_han(*ch) && word.contains(*ch);
        }
    } else {
        let low: Vec<char> = chars.iter().map(|c| c.to_lowercase().next().unwrap_or(*c)).collect();
        let needle: Vec<char> = word.to_lowercase().chars().collect();
        if !needle.is_empty() && needle.len() <= low.len() {
            for start in 0..=low.len() - needle.len() {
                if low[start..start + needle.len()] == needle[..] {
                    lit[start..start + needle.len()].iter_mut().for_each(|l| *l = true);
                }
            }
        }
    }
    // Break into lines: after spaces in English, anywhere in Chinese.
    let mut tokens: Vec<(usize, usize)> = Vec::new();
    let mut from = 0;
    for k in 0..chars.len() {
        if chinese || chars[k] == ' ' || k + 1 == chars.len() {
            tokens.push((from, k + 1));
            from = k + 1;
        }
    }
    let measure = |a: usize, b: usize| ctx.text.measure(Face::Bold, &chars[a..b].iter().collect::<String>(), size);
    let mut lines: Vec<(usize, usize)> = Vec::new();
    let mut line_start = 0;
    let mut line_end = 0;
    for (a, b) in tokens {
        if line_end > line_start && measure(line_start, b) > width {
            lines.push((line_start, line_end));
            line_start = a;
        }
        line_end = b;
    }
    if line_end > line_start {
        lines.push((line_start, line_end));
    }
    let cut = lines.len() > max_lines;
    lines.truncate(max_lines);
    for (n, (a, b)) in lines.iter().enumerate() {
        let last = n + 1 == lines.len();
        let (a, mut b) = (*a, *b);
        while b > a && chars[b - 1] == ' ' {
            b -= 1;
        }
        let ellipsis = if cut && last { "…" } else { "" };
        let total = measure(a, b) + ctx.text.measure(Face::Bold, ellipsis, size);
        let mut x = if centred { at.0 - total / 2.0 } else { at.0 };
        let cy = at.1 + n as f32 * size * 1.38;
        let mut k = a;
        while k < b {
            let mut e = k;
            while e < b && lit[e] == lit[k] {
                e += 1;
            }
            let run: String = chars[k..e].iter().collect();
            let color = if lit[k] { colors.1 } else { colors.0 };
            x += c.text_mid(&ctx.text, Face::Bold, &run, x, cy, size, color);
            k = e;
        }
        if !ellipsis.is_empty() {
            c.text_mid(&ctx.text, Face::Bold, ellipsis, x, cy, size, colors.0);
        }
    }
}

/// A rounded box with smooth edges in `color`.
pub fn round(ctx: &mut Ctx, c: &Canvas, x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) {
    if color.a == 0 || w <= 0.0 || h <= 0.0 {
        return;
    }
    let (pw, ph, pr) = (ctx.pixels(w), ctx.pixels(h), r * ctx.px);
    let tex = ctx.made(format!("round:{pw}x{ph}:{pr:.1}"), |_| art::round(pw, ph, pr));
    c.texture(&tex, x, y, w, h, color);
}

/// A smooth disc.
pub fn disc(ctx: &mut Ctx, c: &Canvas, cx: f32, cy: f32, r: f32, color: Color) {
    round(ctx, c, cx - r, cy - r, 2.0 * r, 2.0 * r, r, color);
}

/// A rounded box shaded as the prototype's cards: from `color` mixed with
/// `light` of white at one end of `angle` to `color` at the other.
pub fn shaded(ctx: &mut Ctx, c: &Canvas, (x, y, w, h): (f32, f32, f32, f32), r: f32, color: Color, light: f32, angle: f32) {
    let (pw, ph, pr) = (ctx.pixels(w), ctx.pixels(h), r * ctx.px);
    let key = format!("shaded:{pw}x{ph}:{pr:.1}:{:02x}{:02x}{:02x}:{light}:{angle}", color.r, color.g, color.b);
    let tex = ctx.made(key, |_| {
        let to = cv::art(color);
        art::gradient_box(pw, ph, pr, to.mix(art::WHITE, light), to, angle)
    });
    c.texture(&tex, x, y, w, h, cv::WHITE);
}

/// A soft shadow under a `w`×`h` box, as CSS's `box-shadow: 0 drop blur`.
pub fn soft_shadow(ctx: &mut Ctx, c: &Canvas, (x, y, w, h): (f32, f32, f32, f32), r: f32, drop: f32, blur: f32, color: Color) {
    let (pw, ph, pr, pb) = (ctx.pixels(w), ctx.pixels(h), r * ctx.px, blur * ctx.px);
    let tex = ctx.made(format!("shadow:{pw}x{ph}:{pr:.1}:{pb:.1}"), |_| art::shadow(pw, ph, pr, pb));
    let pad = art::shadow_pad(pb) as f32 / ctx.px;
    c.texture(&tex, x - pad, y - pad + drop, w + 2.0 * pad, h + 2.0 * pad, color);
}

/// A picture filling its box with rounded corners; the pale picture colour
/// when there is none.
pub fn photo(ctx: &mut Ctx, c: &Canvas, path: Option<&std::path::Path>, (x, y, w, h): (f32, f32, f32, f32), r: f32) {
    let Some(path) = path else {
        round(ctx, c, x, y, w, h, r, cv::PICTURE);
        return;
    };
    let (pw, ph, pr) = (ctx.pixels(w), ctx.pixels(h), r * ctx.px);
    let key = format!("photo:{}:{pw}x{ph}:{pr:.1}", path.display());
    let tex = ctx.made(key, |_| {
        let mut px = art::round(pw, ph, pr);
        for v in px.rgba.chunks_mut(4) {
            v[..3].copy_from_slice(&[cv::PICTURE.r, cv::PICTURE.g, cv::PICTURE.b]);
        }
        if let Ok(image) = wordbook::images::load(path, (pw * 2, ph * 2)) {
            art::image_into(&mut px, &image, (0.0, 0.0, pw as f32, ph as f32), pr);
        }
        px
    });
    c.texture(&tex, x, y, w, h, cv::WHITE);
}

/// `s` broken into at most `max_lines` lines of `width`: after spaces, or
/// between any two Chinese characters. A last line that does not fit ends
/// with an ellipsis.
pub fn lines(text: &Text, face: Face, s: &str, size: f32, width: f32, max_lines: usize) -> Vec<String> {
    let chars: Vec<char> = s.chars().collect();
    let mut out: Vec<String> = Vec::new();
    let mut line = String::new();
    let mut k = 0;
    while k < chars.len() {
        // The next piece: a word with its space, or one wide character.
        let mut e = k + 1;
        if chars[k].is_ascii() {
            while e < chars.len() && chars[e].is_ascii() && chars[e - 1] != ' ' {
                e += 1;
            }
        }
        let piece: String = chars[k..e].iter().collect();
        let candidate = format!("{line}{piece}");
        if !line.is_empty() && text.measure(face, candidate.trim_end(), size) > width {
            out.push(line.trim_end().to_string());
            line = piece.trim_start().to_string();
        } else {
            line = candidate;
        }
        k = e;
    }
    if !line.trim().is_empty() {
        out.push(line.trim_end().to_string());
    }
    if out.len() > max_lines {
        let rest = out[max_lines - 1..].join(" ");
        out.truncate(max_lines - 1);
        out.push(text.fit(face, &rest, size, width));
    } else if let Some(last) = out.last_mut() {
        *last = text.fit(face, last, size, width);
    }
    out
}

/// `s` with `spacing` added after each character, from `x` with its middle
/// on `cy`, or centred on `x` when `centred`. Returns its width.
pub fn spaced(ctx: &Ctx, c: &Canvas, face: Face, s: &str, (x, cy): (f32, f32), size: f32, spacing: f32, centred: bool, color: Color) -> f32 {
    let mut buf = [0u8; 4];
    let width: f32 = s.chars().map(|ch| ctx.text.measure(face, ch.encode_utf8(&mut buf), size) + spacing).sum::<f32>() - spacing;
    let mut at = if centred { x - width / 2.0 } else { x };
    for ch in s.chars() {
        let g = ch.encode_utf8(&mut buf);
        at += c.text_mid(&ctx.text, face, g, at, cy, size, color) + spacing;
    }
    width
}
