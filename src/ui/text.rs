//! Text in rayui's fonts: Gizlet Sans from the Runtime (`GIZLET_FONT_DIR`)
//! on Gizlet OS, else the Inter, Space Grotesk and Droid Sans Fallback that
//! rayui bundles. As in My Pocket Library, sizes are em sizes, as on the
//! web, so the numbers match the web prototype's.
//!
//! Each `(Face, bucket)` owns one shelf-packed atlas texture (persisted as an
//! `.r8` disk cache when a cache directory is configured) updated incrementally
//! before `BeginDrawing()`. Width measurements use O(1) `Fonts::measure_text`
//! with caching, and drawing emits `RL_QUADS` directly via an O(1) codepoint
//! lookup table so steady frames allocate nothing and stay in one font batch.

use raylib_sys::{self as ffi, Color, Vector2};
use rayui::platform::fonts::{bucket_px, Fonts, Weight};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    Title,
    Body,
    Bold,
}

impl Face {
    fn weight(self) -> Weight {
        match self {
            Face::Title => Weight::Display,
            Face::Body => Weight::Regular,
            Face::Bold => Weight::Bold,
        }
    }
}

/// raylib sizes a font by its line height; sizes here are em sizes, which
/// draw this much larger.
const EM: f32 = 1.22;
/// Cap on cached string width entries before resetting.
const WIDTH_CACHE_CAP: usize = 4096;

/// Non-ASCII symbols used in the UI chrome so atlases do not rebuild mid-frame
/// on handhelds when opening lists, settings, breadcrumbs, phonics or print UI.
pub const UI_SEED: &str = "0123456789/·…：，。！？×+★›←→↑↓＿●◀▶≥（）✂音节魔法组合控元辅软开闭";

fn quantize_scale(scale: f32) -> f32 {
    (scale.clamp(0.5, 2.5) * 10.0).round() / 10.0
}

fn body_bucket(pixel_scale: f32) -> u32 {
    bucket_px((24.0 * quantize_scale(pixel_scale)).ceil() as u32).clamp(28, 38)
}

fn large_bucket(pixel_scale: f32) -> u32 {
    bucket_px((38.0 * quantize_scale(pixel_scale)).ceil() as u32)
}

/// O(1) codepoint -> glyph index table for a `(Weight, bucket)` atlas, rebuilt
/// only when that bucket's generation or glyph count changes.
struct GlyphLookup {
    generation: u64,
    glyph_count: usize,
    texture_id: u32,
    ascii: [u16; 128],
    extra: HashMap<i32, usize>,
    fallback: usize,
}

impl GlyphLookup {
    fn from_font(generation: u64, font: &ffi::Font) -> Self {
        let count = font.glyphCount.max(0) as usize;
        let mut fallback = 0usize;
        let mut extra = HashMap::new();
        let mut ascii = [u16::MAX; 128];
        if count > 0 && !font.glyphs.is_null() {
            let glyphs = unsafe { std::slice::from_raw_parts(font.glyphs, count) };
            for (idx, g) in glyphs.iter().enumerate() {
                if g.value == '?' as i32 {
                    fallback = idx;
                }
                if (0..128).contains(&g.value) {
                    ascii[g.value as usize] = idx as u16;
                } else {
                    extra.insert(g.value, idx);
                }
            }
            for slot in &mut ascii {
                if *slot == u16::MAX {
                    *slot = fallback as u16;
                }
            }
        }
        Self { generation, glyph_count: count, texture_id: font.texture.id, ascii, extra, fallback }
    }

    #[inline]
    fn matches(&self, generation: u64, font: &ffi::Font) -> bool {
        self.generation == generation
            && self.glyph_count == font.glyphCount.max(0) as usize
            && self.texture_id == font.texture.id
    }

    #[inline]
    fn lookup(&self, cp: i32) -> usize {
        if (0..128).contains(&cp) {
            self.ascii[cp as usize] as usize
        } else {
            self.extra.get(&cp).copied().unwrap_or(self.fallback)
        }
    }
}

struct TextInner {
    fonts: Fonts,
    body_px: u32,
    large_px: u32,
    static_seed: String,
    widths: HashMap<(Face, u32), HashMap<String, f32>>,
    widths_count: usize,
    lookups: HashMap<(Weight, u32), GlyphLookup>,
}

impl TextInner {
    #[inline]
    fn bucket(&self, face: Face) -> u32 {
        match face {
            Face::Title => self.large_px,
            Face::Body | Face::Bold => self.body_px,
        }
    }

    fn clear_widths(&mut self) {
        self.widths.clear();
        self.widths_count = 0;
    }

    fn clear_widths_face(&mut self, face: Face) {
        let mut removed = 0usize;
        self.widths.retain(|&(f, _), map| {
            if f == face {
                removed += map.len();
                false
            } else {
                true
            }
        });
        self.widths_count = self.widths_count.saturating_sub(removed);
    }

    /// Ensures `s` is present in `face`'s bucket immediately, flushing the
    /// active render batch first if an unqueued glyph arrives mid-frame.
    fn ensure_face_now(&mut self, face: Face, s: &str) {
        if s.is_empty() {
            return;
        }
        let weight = face.weight();
        let px = self.bucket(face);
        if self.fonts.ensure_for(weight, px, s) {
            if unsafe { ffi::IsWindowReady() } {
                unsafe { ffi::rlDrawRenderBatchActive() };
            }
            let before = self.fonts.bucket_generation(weight, px);
            if self.fonts.rebuild_if_needed() && self.fonts.bucket_generation(weight, px) != before {
                self.clear_widths_face(face);
            }
        }
    }

    fn measure(&mut self, face: Face, s: &str, size: f32) -> f32 {
        if s.is_empty() {
            return 0.0;
        }
        let key = (face, (size * 10.0).round() as u32);
        if let Some(w) = self.widths.get(&key).and_then(|m| m.get(s)).copied() {
            return w;
        }
        self.ensure_face_now(face, s);
        let px = self.bucket(face);
        let w = self.fonts.measure_text(face.weight(), px, s, size * EM);
        if self.widths_count >= WIDTH_CACHE_CAP {
            self.clear_widths();
        }
        self.widths.entry(key).or_default().insert(s.to_string(), w);
        self.widths_count += 1;
        w
    }
}

pub struct Text {
    inner: RefCell<TextInner>,
}

impl Text {
    /// Fonts for a screen with `pixel_scale` physical pixels per logical unit,
    /// knowing `seed`'s characters and the UI chrome symbols from the start.
    pub fn new(pixel_scale: f32, seed: &str, cache_dir: Option<&Path>) -> Text {
        let body_px = body_bucket(pixel_scale);
        let large_px = large_bucket(pixel_scale);
        let mut fonts = Fonts::new([seed, UI_SEED]);
        if let Some(dir) = cache_dir {
            fonts.set_cache_dir(dir);
        }
        fonts.set_body_seed_max_bucket(body_px);
        let mut static_seed = String::with_capacity(seed.len() + UI_SEED.len());
        static_seed.push_str(seed);
        static_seed.push_str(UI_SEED);
        fonts.ensure_for(Weight::Display, large_px, &static_seed);
        Text {
            inner: RefCell::new(TextInner {
                fonts,
                body_px,
                large_px,
                static_seed,
                widths: HashMap::new(),
                widths_count: 0,
                lookups: HashMap::new(),
            }),
        }
    }

    /// Pre-rasterizes the common font atlases so the first frame does not hitch.
    pub fn prewarm(&self) {
        if !unsafe { ffi::IsWindowReady() } {
            return;
        }
        let mut inner = self.inner.borrow_mut();
        let (body, large) = (inner.body_px, inner.large_px);
        let _ = inner.fonts.face(Weight::Display, large);
        let _ = inner.fonts.face(Weight::Bold, body);
        let _ = inner.fonts.face(Weight::Regular, body);
        if inner.fonts.has_pending() {
            inner.fonts.rebuild_if_needed();
        }
    }

    /// Bumps whenever font atlases are cleared or rebuilt, so cached FBOs know
    /// to repaint.
    pub fn generation(&self) -> u64 {
        self.inner.borrow().fonts.generation()
    }

    /// Follows a new physical pixel scale (`scale * dpi`).
    pub fn resize(&mut self, pixel_scale: f32) {
        let body = body_bucket(pixel_scale);
        let large = large_bucket(pixel_scale);
        let inner = self.inner.get_mut();
        if inner.body_px != body || inner.large_px != large {
            inner.fonts.clear();
            inner.fonts.set_body_seed_max_bucket(body);
            inner.fonts.ensure_for(Weight::Display, large, &inner.static_seed);
            inner.clear_widths();
            inner.lookups.clear();
            inner.body_px = body;
            inner.large_px = large;
        }
    }

    /// Queues every character of `s` into the shared body and title buckets
    /// without rebuilding mid-frame. Call [`Text::flush`] before `BeginDrawing()`.
    pub fn need(&self, s: &str) {
        if s.is_empty() {
            return;
        }
        let mut inner = self.inner.borrow_mut();
        let (body, large) = (inner.body_px, inner.large_px);
        inner.fonts.ensure(s);
        inner.fonts.ensure_for(Weight::Regular, body, s);
        inner.fonts.ensure_for(Weight::Bold, body, s);
        inner.fonts.ensure_for(Weight::Display, large, s);
    }

    /// Incrementally uploads any glyphs queued via [`Text::need`]. Must be
    /// called outside `BeginDrawing()` (e.g. right after `Screen::prepare`).
    pub fn flush(&self) {
        let mut inner = self.inner.borrow_mut();
        if inner.fonts.has_pending() {
            let before = inner.fonts.generation();
            if inner.fonts.rebuild_if_needed() && inner.fonts.generation() != before {
                inner.clear_widths();
            }
        }
    }

    /// How far below the top of a line of `size` its text is centred.
    pub fn midline(&self, face: Face, size: f32) -> f32 {
        size * EM * self.inner.borrow().fonts.midline(face.weight())
    }

    /// Width of `s` at `size` logical units, in logical units.
    pub fn measure(&self, face: Face, s: &str, size: f32) -> f32 {
        self.inner.borrow_mut().measure(face, s, size)
    }

    /// Draws `s` with its top-left corner at the window point `at`, `size`
    /// window points high, using O(1) glyph lookup in a single `RL_QUADS` batch.
    pub fn draw(&self, face: Face, s: &str, at: Vector2, size: f32, _pixel_size: f32, color: Color) {
        if s.is_empty() || color.a == 0 {
            return;
        }
        let mut inner = self.inner.borrow_mut();
        inner.ensure_face_now(face, s);
        let weight = face.weight();
        let px = inner.bucket(face);
        let font = inner.fonts.face(weight, px);
        let generation = inner.fonts.bucket_generation(weight, px);
        if font.texture.id == 0 || font.glyphCount <= 0 || font.glyphs.is_null() || font.recs.is_null() {
            return;
        }
        let key = (weight, px);
        let needs_rebuild = inner.lookups.get(&key).is_none_or(|l| !l.matches(generation, &font));
        if needs_rebuild {
            inner.lookups.insert(key, GlyphLookup::from_font(generation, &font));
        }
        let lookup = &inner.lookups[&key];
        let count = font.glyphCount as usize;
        let glyphs = unsafe { std::slice::from_raw_parts(font.glyphs, count) };
        let recs = unsafe { std::slice::from_raw_parts(font.recs, count) };

        let font_size = size * EM;
        let scale_factor = font_size / font.baseSize.max(1) as f32;
        let pad = font.glyphPadding as f32;
        let inv_w = if font.texture.width > 0 { 1.0 / font.texture.width as f32 } else { 0.0 };
        let inv_h = if font.texture.height > 0 { 1.0 / font.texture.height as f32 } else { 0.0 };
        let line_step = font_size + 2.0;

        let mut offset_x = 0.0f32;
        let mut offset_y = 0.0f32;
        unsafe {
            ffi::rlSetTexture(font.texture.id);
            ffi::rlBegin(ffi::RL_QUADS as i32);
            ffi::rlNormal3f(0.0, 0.0, 1.0);
            ffi::rlColor4ub(color.r, color.g, color.b, color.a);
        }
        for c in s.chars() {
            if c == '\n' {
                offset_x = 0.0;
                offset_y += line_step;
                continue;
            }
            let idx = lookup.lookup(c as i32);
            let g = &glyphs[idx];
            let rec = recs[idx];
            if c != ' ' && c != '\t' && rec.width > 0.0 && rec.height > 0.0 {
                let x0 = at.x + offset_x + (g.offsetX as f32 - pad) * scale_factor;
                let y0 = at.y + offset_y + (g.offsetY as f32 - pad) * scale_factor;
                let x1 = x0 + (rec.width + 2.0 * pad) * scale_factor;
                let y1 = y0 + (rec.height + 2.0 * pad) * scale_factor;
                let u0 = (rec.x - pad) * inv_w;
                let v0 = (rec.y - pad) * inv_h;
                let u1 = (rec.x + rec.width + pad) * inv_w;
                let v1 = (rec.y + rec.height + pad) * inv_h;
                unsafe {
                    ffi::rlCheckRenderBatchLimit(4);
                    ffi::rlTexCoord2f(u0, v0);
                    ffi::rlVertex2f(x0, y0);
                    ffi::rlTexCoord2f(u0, v1);
                    ffi::rlVertex2f(x0, y1);
                    ffi::rlTexCoord2f(u1, v1);
                    ffi::rlVertex2f(x1, y1);
                    ffi::rlTexCoord2f(u1, v0);
                    ffi::rlVertex2f(x1, y0);
                }
            }
            if g.advanceX > 0 {
                offset_x += g.advanceX as f32 * scale_factor;
            } else {
                offset_x += (rec.width + g.offsetX as f32) * scale_factor;
            }
        }
        unsafe {
            ffi::rlEnd();
            ffi::rlSetTexture(0);
        }
    }

    /// `s` shortened with an ellipsis to fit `width`, using binary search.
    pub fn fit(&self, face: Face, s: &str, size: f32, width: f32) -> String {
        if self.measure(face, s, size) <= width {
            return s.to_string();
        }
        let chars: Vec<char> = s.chars().collect();
        let (mut lo, mut hi) = (0usize, chars.len());
        let mut candidate = String::with_capacity(s.len() + 3);
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            candidate.clear();
            for &ch in &chars[..mid] {
                candidate.push(ch);
            }
            candidate.push('…');
            if self.measure(face, &candidate, size) <= width {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        let mut out: String = chars[..lo].iter().collect();
        let trimmed = out.trim_end().len();
        out.truncate(trimmed);
        out.push('…');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_seed_covers_all_static_non_ascii_ui_text() {
        let all = wordbook::i18n::all();
        let mut fonts = Fonts::new([all.as_str(), UI_SEED]);
        assert!(!fonts.ensure(&all));
        assert!(!fonts.ensure("›←→↑↓＿字·…：，。！？×+★"));
    }

    #[test]
    fn title_and_body_buckets_cover_cjk_seed_at_hi_res() {
        let all = wordbook::i18n::all();
        let text = Text::new(1.6, &all, None);
        let mut inner = text.inner.borrow_mut();
        assert_eq!(inner.body_px, 38);
        assert_eq!(inner.large_px, 52);
        // Display @ 52px queues the CJK + UI seed into pending_unbuilt for prewarm.
        assert!(inner.fonts.has_pending());
        // Body seed covers all static CJK + UI chrome symbols without extra ensures.
        assert!(!inner.fonts.ensure("我的口袋单词本 下载整册 记牢 ›←→↑↓"));
    }
}
