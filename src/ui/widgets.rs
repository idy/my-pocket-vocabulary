//! Pieces several screens draw: solid buttons and cards, the hint row,
//! bars, icons, confetti, smooth boxes, shadows and pictures, the toast and
//! the volume.
// Drawing takes a position, a size and colours.
#![allow(clippy::too_many_arguments)]

use super::app::Ctx;
use super::canvas::{self as cv, alpha, rgb, Canvas};
use super::text::{Face, Text};
use raylib_sys::Color;
use wordbook::art;
use wordbook::i18n::t;
use wordbook::memory::{Level, LevelCounts};

/// The top of the hint row, 44 high.
pub const HINT_Y: f32 = 436.0;

/// The colours of the four word levels.
pub const LV_NEW: Color = rgb(0xbdb8cf);
pub const LV_LEARNING: Color = rgb(0xf59e0b);
pub const LV_MISTAKE: Color = cv::CORAL;
pub const LV_MASTERED: Color = cv::GREEN;

pub fn level_color(level: Level) -> Color {
    match level {
        Level::New => LV_NEW,
        Level::Learning => LV_LEARNING,
        Level::Mistake => LV_MISTAKE,
        Level::Mastered => LV_MASTERED,
    }
}

/// The text naming a level.
pub fn level_name(level: Level) -> &'static str {
    match level {
        Level::New => t("lv_new"),
        Level::Learning => t("lv_learning"),
        Level::Mistake => t("lv_mistake"),
        Level::Mastered => t("lv_mastered"),
    }
}

/// A bar split into the four levels, mastered first and new last, each part
/// as long as its share, with a 2-pixel gap between parts. On white the new
/// part is grey; over a tile of colour `on`, it and the gaps are that colour
/// lightened with white.
pub fn level_bar(c: &Canvas, (x, y, w, h): (f32, f32, f32, f32), counts: &LevelCounts, on: Option<Color>) {
    let total = counts.total();
    let r = h / 2.0;
    if let Some(bg) = on {
        c.fill(x, y, w, h, r, cv::lighter(bg, 0.3));
    }
    if total == 0 {
        if on.is_none() {
            c.fill(x, y, w, h, r, LV_NEW);
        }
        return;
    }
    let mut parts = [(cv::CLEAR, 0usize); 4];
    let mut count = 0usize;
    for l in Level::SHOWN {
        let n = counts.get(l);
        if n > 0 {
            let color = match on {
                Some(bg) if l == Level::New => cv::lighter(bg, 0.55),
                _ => level_color(l),
            };
            parts[count] = (color, n);
            count += 1;
        }
    }
    let parts = &parts[..count];
    let gap = 2.0;
    let room = w - gap * (parts.len() as f32 - 1.0);
    // Every part at least `least` long; the rest shared by count.
    let least = (h * 0.6).min(room / parts.len() as f32);
    let spare = room - least * parts.len() as f32;
    let mut at = x;
    for (k, (color, n)) in parts.iter().enumerate() {
        let len = least + spare * *n as f32 / total as f32;
        let (first, last) = (k == 0, k + 1 == parts.len());
        c.fill(at, y, len, h, if first || last { r.min(len / 2.0) } else { 0.0 }, *color);
        // Square off the inner ends of the first and last parts.
        if first && !last {
            c.fill(at + len / 2.0, y, len / 2.0, h, 0.0, *color);
        } else if last && !first {
            c.fill(at, y, len / 2.0, h, 0.0, *color);
        }
        at += len + gap;
    }
}

/// A ring `width` wide in the level's colour round a picture's box.
pub fn level_ring(_ctx: &mut Ctx, c: &Canvas, (x, y, w, h): (f32, f32, f32, f32), r: f32, width: f32, level: Level) {
    c.fill(x - width, y - width, w + 2.0 * width, h + 2.0 * width, r + width, level_color(level));
}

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

fn glyph_style(letter: &str, on_color: bool, off: bool) -> (Color, Color, f32) {
    match letter {
        _ if off => (cv::LINE, cv::WHITE, if letter.chars().count() == 1 { 12.0 } else { 8.0 }),
        "A" => (cv::GREEN, cv::WHITE, 12.0),
        "B" => (cv::CORAL, cv::WHITE, 12.0),
        "X" => (cv::BLUE, cv::WHITE, 12.0),
        "Y" => (cv::YELLOW, rgb(0x5b4300), 12.0),
        _ if on_color => (alpha(cv::WHITE, 0.22), cv::WHITE, 8.0),
        _ => (cv::PURPLE_SOFT, cv::PURPLE_DARK, 8.0),
    }
}

fn glyph_width(ctx: &Ctx, letter: &str) -> f32 {
    (ctx.text.measure(Face::Bold, letter, 12.0) + 12.0).max(24.0)
}

/// A button glyph, centered on `cy`; returns its width.
pub fn glyph(ctx: &Ctx, c: &Canvas, letter: &str, x: f32, cy: f32) -> f32 {
    let (bg, ink, round) = glyph_style(letter, false, false);
    let w = glyph_width(ctx, letter);
    c.fill(x, cy - 12.0, w, 24.0, round, bg);
    c.text_center(&ctx.text, Face::Bold, letter, x + w / 2.0, cy, 12.0, ink);
    w
}

/// The bottom row of button hints, on white or, with `on_color`, over a
/// coloured screen. Spans the full viewport width and batches shapes before
/// text so the entire bar costs 2 draw calls.
pub fn hints(ctx: &Ctx, c: &Canvas, items: &[(&str, &str)], on_color: bool) {
    hints_with_off(ctx, c, items, on_color, &[]);
}

/// The hint row on white with the buttons in `off` greyed out, for what
/// cannot be done now.
pub fn hints_off(ctx: &Ctx, c: &Canvas, items: &[(&str, &str)], off: &[&str]) {
    hints_with_off(ctx, c, items, false, off);
}

fn hints_with_off(ctx: &Ctx, c: &Canvas, items: &[(&str, &str)], on_color: bool, off: &[&str]) {
    let (vl, vw, vb) = (c.left(), c.view_w(), c.bottom());
    let (cl, cr) = c.content_x(920.0);
    let content_w = cr - cl;
    if on_color {
        c.fill(vl, HINT_Y, vw, 1.0, 0.0, alpha(cv::WHITE, 0.22));
    } else {
        c.fill(vl, HINT_Y, vw, (vb - HINT_Y).max(cv::H - HINT_Y), 0.0, cv::WHITE);
        c.fill(vl, HINT_Y, vw, 1.0, 0.0, cv::LINE);
    }
    let label = if on_color { alpha(cv::WHITE, 0.9) } else { cv::MUTED };
    let measure_row = |size: f32, gap: f32| -> f32 {
        let mut total = 0.0;
        for (idx, (letter, text)) in items.iter().enumerate() {
            total += glyph_width(ctx, letter) + 5.0 + ctx.text.measure(Face::Bold, text, size);
            if idx + 1 < items.len() {
                total += gap;
            }
        }
        total
    };
    let (mut size, mut gap) = (14.0, 20.0);
    if measure_row(size, gap) > content_w - 36.0 {
        gap = 12.0;
    }
    if measure_row(size, gap) > content_w - 36.0 {
        size = 13.0;
        gap = 10.0;
    }

    // Compute positions once, then draw Pass 1 (all badge pills in ShapeAtlas)
    // followed by Pass 2 (all glyph letters + labels in FontAtlas).
    let cy = HINT_Y + 22.0;
    let mut layout: Vec<(f32, f32, &str, &str, Color, bool)> = Vec::with_capacity(items.len());
    let mut x = cl + 18.0;
    for &(letter, text) in items {
        let dim = off.contains(&letter);
        let (bg, ink, round) = glyph_style(letter, on_color, dim);
        let gw = glyph_width(ctx, letter);
        c.fill(x, cy - 12.0, gw, 24.0, round, bg);
        layout.push((x, gw, letter, text, ink, dim));
        x += gw + 5.0 + ctx.text.measure(Face::Bold, text, size) + gap;
    }
    for (gx, gw, letter, text, ink, dim) in layout {
        c.text_center(&ctx.text, Face::Bold, letter, gx + gw / 2.0, cy, 12.0, ink);
        let label_ink = if dim { alpha(label, 0.45) } else { label };
        c.text_mid(&ctx.text, Face::Bold, text, gx + gw + 5.0, cy, size, label_ink);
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

pub fn star(c: &Canvas, cx: f32, cy: f32, r: f32, color: Color) {
    c.star(cx, cy, r, color);
}

pub fn check(c: &Canvas, cx: f32, cy: f32, s: f32, color: Color) {
    let w = s * 0.16;
    c.polyline(&[(cx - s * 0.32, cy), (cx - s * 0.08, cy + s * 0.24), (cx + s * 0.34, cy - s * 0.24)], w, color);
}

/// A play triangle.
pub fn play(c: &Canvas, cx: f32, cy: f32, s: f32, color: Color) {
    c.triangle((cx - s * 0.32, cy - s * 0.4), (cx - s * 0.32, cy + s * 0.4), (cx + s * 0.4, cy), color);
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

fn noise(k: f32) -> f32 {
    ((k * 12.9898).sin() * 43_758.547).fract().abs()
}

/// Confetti falling for `t` seconds (4 vertices per piece, batched in ShapeAtlas).
pub fn confetti(c: &Canvas, t: f32) {
    const COLORS: [Color; 5] = [cv::PURPLE, cv::YELLOW, cv::GREEN, cv::CORAL, cv::BLUE];
    if t > 3.2 {
        return;
    }
    let (vl, vw) = (c.left(), c.view_w());
    for k in 0..60 {
        let k = k as f32 + 1.0;
        let start = noise(k) * 0.6;
        let tt = t - start;
        if tt < 0.0 {
            continue;
        }
        let x = vl + noise(k + 0.3) * vw + (tt * 3.0 + k).sin() * 14.0;
        let y = c.top() - 20.0 + tt * (170.0 + 120.0 * noise(k + 0.7));
        let w = 7.0 + 4.0 * noise(k + 0.9);
        let h = 4.0 + 8.0 * (tt * 6.0 + k).cos().abs();
        let fade = (3.2 - t).clamp(0.0, 1.0);
        c.fill(x, y, w, h, 0.0, alpha(COLORS[k as usize % 5], fade));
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
    c.shadow(x, 196.0, w, 44.0, 14.0, 6.0, 18.0, alpha(cv::INK, 0.2), true);
    c.fill(x, 196.0, w, 44.0, 14.0, cv::INK);
    let s = ctx.text.fit(Face::Body, s, 16.0, w - 40.0);
    c.text_center(&ctx.text, Face::Body, &s, cv::W / 2.0, 218.0, 16.0, cv::WHITE);
}

pub fn volume(ctx: &Ctx, c: &Canvas, level: f32) {
    let (x, y, w) = (cv::W / 2.0 - 130.0, 20.0, 260.0);
    c.shadow(x, y, w, 44.0, 22.0, 6.0, 18.0, alpha(cv::INK, 0.2), true);
    c.fill(x, y, w, 44.0, 22.0, cv::INK);
    c.fill(x + 80.0, y + 18.0, w - 130.0, 8.0, 4.0, alpha(cv::WHITE, 0.2));
    c.fill(x + 80.0, y + 18.0, ((w - 130.0) * level.clamp(0.0, 1.0)).max(8.0), 8.0, 4.0, cv::YELLOW);
    c.text_mid(&ctx.text, Face::Body, t("volume"), x + 18.0, y + 22.0, 15.0, cv::WHITE);
    let n = format!("{}", (level * 100.0).round());
    c.text_right(&ctx.text, Face::Bold, &n, x + w - 16.0, y + 22.0, 15.0, cv::WHITE);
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

/// Ascending Leitner memory boxes with a sparkle star, for Memory / Review.
pub fn memory_icon(c: &Canvas, cx: f32, cy: f32, s: f32, color: Color, bg: Color) {
    let bw = s * 0.22;
    let gap = s * 0.06;
    let x0 = cx - (3.0 * bw + 2.0 * gap) / 2.0;
    let base_y = cy + s * 0.34;
    for (k, h_frac) in [0.34f32, 0.50, 0.66].iter().enumerate() {
        let h = s * h_frac;
        let x = x0 + k as f32 * (bw + gap);
        let fill = if k == 2 { color } else { alpha(color, 0.72 + 0.12 * k as f32) };
        c.fill(x, base_y - h, bw, h, s * 0.05, fill);
        c.fill(x + bw * 0.22, base_y - h + s * 0.07, bw * 0.56, s * 0.045, s * 0.02, bg);
    }
    star(c, cx - s * 0.22, cy - s * 0.22, s * 0.15, color);
}

/// A flagged notebook card, for the Mistakes Book tile.
pub fn mistake_icon(c: &Canvas, cx: f32, cy: f32, s: f32, color: Color, bg: Color) {
    c.fill(cx - s * 0.34, cy - s * 0.38, s * 0.68, s * 0.76, s * 0.1, color);
    // Exclamation mark inside the card.
    c.fill(cx - s * 0.055, cy - s * 0.22, s * 0.11, s * 0.28, s * 0.05, bg);
    c.circle(cx, cy + s * 0.19, s * 0.065, bg);
}

/// 5-segment Leitner box progress dots centered at `(cx, y)`.
pub fn box_dots(c: &Canvas, cx: f32, y: f32, box_idx: u8, is_mistake: bool) {
    let (dw, dh, gap) = (22.0, 7.0, 5.0);
    let total = 5.0 * dw + 4.0 * gap;
    let x0 = cx - total / 2.0;
    for k in 0..5u8 {
        let color = if k < box_idx {
            cv::GREEN
        } else if k == 0 && box_idx == 0 && is_mistake {
            cv::CORAL
        } else {
            cv::LINE
        };
        c.fill(x0 + k as f32 * (dw + gap), y, dw, dh, 3.5, color);
    }
}

/// Draws an English word with phonics syllable dots, color-coded chunks and
/// curved magic-e arcs below split digraphs; when `show_phonics` is false,
/// draws the plain word in ink. Returns the font size used.
pub fn draw_phonics_word(
    ctx: &Ctx,
    c: &Canvas,
    phonics: &wordbook::phonics::Phonics,
    (x, cy): (f32, f32),
    base_size: f32,
    min_size: f32,
    max_width: f32,
    centred: bool,
    show_phonics: bool,
) -> f32 {
    use wordbook::phonics::{Join, Kind};

    if !show_phonics {
        let plain = phonics.plain();
        let size = fit_size(&ctx.text, Face::Title, &plain, base_size, min_size, max_width);
        let draw_x = if centred { x - ctx.text.measure(Face::Title, &plain, size) / 2.0 } else { x };
        c.text_mid(&ctx.text, Face::Title, &plain, draw_x, cy, size, cv::INK);
        return size;
    }

    let measure_total = |size: f32| -> f32 {
        let mut w = 0.0;
        let dot_pad = size * 0.06;
        for (si, syl) in phonics.syllables.iter().enumerate() {
            if si > 0 {
                match phonics.joins.get(si - 1).copied().unwrap_or(Join::Dot) {
                    Join::Dot => w += ctx.text.measure(Face::Title, "·", size) + 2.0 * dot_pad,
                    Join::Space => w += ctx.text.measure(Face::Title, " ", size),
                    Join::Hyphen => w += ctx.text.measure(Face::Title, "-", size),
                }
            }
            for ch in syl {
                w += ctx.text.measure(Face::Title, &ch.text, size);
            }
        }
        w
    };

    let raw_w = measure_total(base_size);
    let size =
        if raw_w <= max_width || raw_w <= 0.0 { base_size } else { (base_size * max_width / raw_w).max(min_size) };
    let total_w = measure_total(size);
    let mut cur_x = if centred { x - total_w / 2.0 } else { x };
    let dot_pad = size * 0.06;

    let mut magic_vowels: Vec<(u8, f32)> = Vec::new();
    let mut magic_es: Vec<(u8, f32)> = Vec::new();

    for (si, syl) in phonics.syllables.iter().enumerate() {
        if si > 0 {
            match phonics.joins.get(si - 1).copied().unwrap_or(Join::Dot) {
                Join::Dot => {
                    cur_x += dot_pad;
                    cur_x += c.text_mid(&ctx.text, Face::Title, "·", cur_x, cy, size, rgb(0x94a3b8));
                    cur_x += dot_pad;
                }
                Join::Space => {
                    cur_x += ctx.text.measure(Face::Title, " ", size);
                }
                Join::Hyphen => {
                    cur_x += c.text_mid(&ctx.text, Face::Title, "-", cur_x, cy, size, cv::MUTED);
                }
            }
        }
        for ch in syl {
            let color = match ch.kind {
                Kind::Consonant => cv::INK,
                Kind::Vowel => cv::BLUE_DARK,
                Kind::VowelTeam | Kind::MagicVowel | Kind::MagicE => rgb(0xe11d48),
                Kind::Digraph => rgb(0x0d9488),
                Kind::Punct => cv::MUTED,
            };
            let w = c.text_mid(&ctx.text, Face::Title, &ch.text, cur_x, cy, size, color);
            if let Some(pid) = ch.magic_pair {
                let mid = cur_x + w / 2.0;
                match ch.kind {
                    Kind::MagicVowel => magic_vowels.push((pid, mid)),
                    Kind::MagicE => magic_es.push((pid, mid)),
                    _ => {}
                }
            }
            cur_x += w;
        }
    }

    // Draw smooth curved arc under each magic-e pair as one connected RL_QUADS ribbon.
    let arc_y = cy + size * 0.44;
    let sag = (size * 0.20).clamp(6.0, 10.0);
    let thick = (size * 0.055).clamp(1.8, 2.6);
    for (pid, x0) in magic_vowels {
        if let Some(&(_, x1)) = magic_es.iter().find(|(id, _)| *id == pid) {
            let xm = (x0 + x1) / 2.0;
            let yc = arc_y + sag * 2.0;
            const STEPS: usize = 8;
            let mut pts = [(0.0f32, 0.0f32); STEPS + 1];
            for (k, pt) in pts.iter_mut().enumerate() {
                let t = k as f32 / STEPS as f32;
                let u = 1.0 - t;
                *pt = (u * u * x0 + 2.0 * u * t * xm + t * t * x1, u * u * arc_y + 2.0 * u * t * yc + t * t * arc_y);
            }
            c.polyline(&pts, thick, rgb(0xe11d48));
        }
    }
    size
}

/// Draws up to 3 compact phonics rule chips in a single row (shapes batched before text).
pub fn draw_phonics_tags(
    ctx: &Ctx,
    c: &Canvas,
    tags: &[wordbook::phonics::Tag],
    (x, cy): (f32, f32),
    max_width: f32,
    centred: bool,
) {
    let font = 12.5;
    let h = 22.0;
    let gap = 6.0;
    let mut labels: Vec<(&str, f32)> = Vec::new();
    let mut total = 0.0;
    for tag in tags.iter().take(3) {
        let s = tag.label();
        let w = ctx.text.measure(Face::Bold, s, font) + 16.0;
        if !labels.is_empty() && total + gap + w > max_width {
            break;
        }
        if !labels.is_empty() {
            total += gap;
        }
        total += w;
        labels.push((s, w));
    }
    if labels.is_empty() {
        return;
    }
    let start_x = if centred { x - total / 2.0 } else { x };
    // Pass 1: chip fills + borders in ShapeAtlas.
    let mut cur_x = start_x;
    for &(_, w) in &labels {
        c.fill(cur_x, cy - h / 2.0, w, h, h / 2.0, cv::LINE);
        c.fill(cur_x + 1.0, cy - h / 2.0 + 1.0, w - 2.0, h - 2.0, (h / 2.0 - 1.0).max(0.0), cv::SURFACE);
        cur_x += w + gap;
    }
    // Pass 2: chip labels in FontAtlas.
    let mut cur_x = start_x;
    for (s, w) in labels {
        c.text_center(&ctx.text, Face::Bold, s, cur_x + w / 2.0, cy, font, cv::SOFT);
        cur_x += w + gap;
    }
}

/// A cloud with an arrow down, for what is still to download.
pub fn cloud(c: &Canvas, cx: f32, cy: f32, s: f32, color: Color) {
    c.circle(cx - s * 0.2, cy + s * 0.05, s * 0.2, color);
    c.circle(cx + s * 0.05, cy - s * 0.08, s * 0.26, color);
    c.circle(cx + s * 0.28, cy + s * 0.08, s * 0.17, color);
    c.fill(cx - s * 0.2, cy + s * 0.05, s * 0.48, s * 0.2, 0.0, color);
    c.fill(cx - s * 0.03, cy - s * 0.02, s * 0.08, s * 0.22, 0.0, cv::WHITE);
    c.triangle(
        (cx - s * 0.13, cy + s * 0.16),
        (cx + s * 0.15, cy + s * 0.16),
        (cx + s * 0.01, cy + s * 0.3),
        cv::WHITE,
    );
}

/// A small spinner, turning with `time`.
pub fn spinner(c: &Canvas, cx: f32, cy: f32, r: f32, color: Color, time: f64) {
    let a = (time * 300.0 % 360.0) as f32;
    c.ring(cx, cy, r * 0.7, r, a, a + 270.0, color);
}

/// `text` in up to `max_lines` lines of `width`, with every occurrence of
/// `word` in the second colour: the whole word in English, its characters in
/// Chinese. The first line's middle is at `at.1`; lines are centred on
/// `at.0`, or start there when `centred` is false. Returns the number of lines
/// drawn so callers can place translations right below.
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
) -> usize {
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
    lines.len()
}

/// A rounded box with smooth edges in `color` (batched through ShapeAtlas).
pub fn round(_ctx: &mut Ctx, c: &Canvas, x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) {
    c.fill(x, y, w, h, r, color);
}

/// A smooth disc (4 vertices, batched through ShapeAtlas).
pub fn disc(_ctx: &mut Ctx, c: &Canvas, cx: f32, cy: f32, r: f32, color: Color) {
    c.circle(cx, cy, r, color);
}

/// A rounded box shaded as the prototype's cards: from `color` mixed with
/// `light` of white at one end of `angle` to `color` at the other.
pub fn shaded(
    ctx: &mut Ctx,
    c: &Canvas,
    (x, y, w, h): (f32, f32, f32, f32),
    r: f32,
    color: Color,
    light: f32,
    angle: f32,
) {
    let (pw, ph, pr) = (ctx.pixels(w), ctx.pixels(h), r * ctx.px);
    let key = format!("shaded:{pw}x{ph}:{pr:.1}:{:02x}{:02x}{:02x}:{light}:{angle}", color.r, color.g, color.b);
    let tex = ctx.made(key, |_| {
        let to = cv::art(color);
        art::gradient_box(pw, ph, pr, to.mix(art::WHITE, light), to, angle)
    });
    c.texture(&tex, x, y, w, h, cv::WHITE);
}

/// A soft shadow under a `w`×`h` box, batched through ShapeAtlas (hollow 8-quad).
pub fn soft_shadow(
    _ctx: &mut Ctx,
    c: &Canvas,
    (x, y, w, h): (f32, f32, f32, f32),
    r: f32,
    drop: f32,
    blur: f32,
    color: Color,
) {
    c.shadow(x, y, w, h, r, drop, blur, color, true);
}

/// A picture filling its box with rounded corners; the pale picture colour
/// when there is none. Uses fast direct cover scaling + corner-only rounding
/// with an LRU texture cache so VRAM stays bounded.
pub fn photo(ctx: &mut Ctx, c: &Canvas, path: Option<&std::path::Path>, (x, y, w, h): (f32, f32, f32, f32), r: f32) {
    let Some(path) = path else {
        c.fill(x, y, w, h, r, cv::PICTURE);
        return;
    };
    let (pw, ph, pr) = (ctx.pixels(w), ctx.pixels(h), r * ctx.px);
    let key = format!("{}:{pw}x{ph}:{pr:.1}", path.display());
    let tex = ctx.photo(key, || {
        let bg = [cv::PICTURE.r, cv::PICTURE.g, cv::PICTURE.b];
        match wordbook::images::load_cover(path, pw, ph) {
            Ok(mut px) => {
                art::clip_rounded_in_place(&mut px, pr, bg);
                px
            }
            Err(_) => {
                let mut px = art::round(pw, ph, pr);
                for v in px.rgba.as_chunks_mut::<4>().0 {
                    v[..3].copy_from_slice(&bg);
                }
                px
            }
        }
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
pub fn spaced(
    ctx: &Ctx,
    c: &Canvas,
    face: Face,
    s: &str,
    (x, cy): (f32, f32),
    size: f32,
    spacing: f32,
    centred: bool,
    color: Color,
) -> f32 {
    let mut buf = [0u8; 4];
    let width: f32 =
        s.chars().map(|ch| ctx.text.measure(face, ch.encode_utf8(&mut buf), size) + spacing).sum::<f32>() - spacing;
    let mut at = if centred { x - width / 2.0 } else { x };
    for ch in s.chars() {
        let g = ch.encode_utf8(&mut buf);
        at += c.text_mid(&ctx.text, face, g, at, cy, size, color) + spacing;
    }
    width
}
