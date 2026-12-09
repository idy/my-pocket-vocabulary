//! Text in rayui's fonts: Gizlet Sans from the Runtime (`GIZLET_FONT_DIR`)
//! on Gizlet OS, else the Inter, Space Grotesk and Droid Sans Fallback that
//! rayui bundles. As in My Pocket Library, sizes are em sizes, as on the
//! web, so the numbers match the web prototype's.
//!
//! The atlases hold every character seen so far and are rebuilt when a new
//! one appears. Most text comes from an atlas made for ordinary sizes; large
//! text, such as a word shown big, from a larger one, so it stays sharp.
//! Width measurements are cached and NUL-terminated strings reuse a scratch
//! buffer so drawing and layout allocate nothing on steady frames.

use raylib_sys::{self as ffi, Color, Font, Vector2};
use rayui::platform::fonts::{Fonts, Weight};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_char;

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
/// The atlas for ordinary text, in pixels per logical unit of the screen.
const SMALL: f32 = 44.0;
/// The atlas for large text.
const LARGE: f32 = 96.0;
/// Cap on cached string width entries before resetting.
const WIDTH_CACHE_CAP: usize = 4096;

/// Non-ASCII symbols used in the UI chrome so atlases do not rebuild mid-frame
/// on handhelds when opening lists, settings, breadcrumbs, phonics or print UI.
pub const UI_SEED: &str = "0123456789/·…：，。！？×+★›←→↑↓＿●◀▶≥（）✂音节魔法组合控元辅软开闭";

struct TextInner {
    fonts: Fonts,
    /// Quantized physical pixels per logical unit (`scale * dpi`, rounded to 0.1).
    pixel_scale: f32,
    widths: HashMap<(Face, u32), HashMap<String, f32>>,
    widths_count: usize,
    cstr: Vec<u8>,
}

impl TextInner {
    fn c_ptr(&mut self, s: &str) -> *const c_char {
        self.cstr.clear();
        for &b in s.as_bytes() {
            if b != 0 {
                self.cstr.push(b);
            }
        }
        self.cstr.push(0);
        self.cstr.as_ptr().cast()
    }

    fn clear_widths(&mut self) {
        self.widths.clear();
        self.widths_count = 0;
    }

    fn atlas_px(&self, px: f32) -> u32 {
        let small = (SMALL * self.pixel_scale).round().clamp(16.0, 128.0);
        if px > small * 1.25 {
            (LARGE * self.pixel_scale).round().clamp(32.0, 224.0) as u32
        } else {
            small as u32
        }
    }

    fn need(&mut self, s: &str) {
        if self.fonts.ensure(s) {
            // What is drawn so far still uses the old atlases.
            if unsafe { ffi::IsWindowReady() } {
                unsafe { ffi::rlDrawRenderBatchActive() };
            }
            self.fonts.rebuild_if_needed();
            self.clear_widths();
        }
    }

    fn font(&mut self, face: Face, s: &str, px: f32) -> Font {
        self.need(s);
        let size = self.atlas_px(px);
        self.fonts.face(face.weight(), size)
    }

    fn measure(&mut self, face: Face, s: &str, size: f32) -> f32 {
        if s.is_empty() {
            return 0.0;
        }
        let key = (face, (size * 10.0).round() as u32);
        if let Some(w) = self.widths.get(&key).and_then(|m| m.get(s)).copied() {
            return w;
        }
        let font = self.font(face, s, 0.0);
        let ptr = self.c_ptr(s);
        let w = unsafe { ffi::MeasureTextEx(font, ptr, size * EM, 0.0).x };
        if self.widths_count >= WIDTH_CACHE_CAP {
            self.clear_widths();
        }
        self.widths.entry(key).or_default().insert(s.to_string(), w);
        self.widths_count += 1;
        w
    }
}

fn quantize(scale: f32) -> f32 {
    (scale.max(0.5) * 10.0).round() / 10.0
}

pub struct Text {
    inner: RefCell<TextInner>,
}

impl Text {
    /// Fonts for a screen with `pixel_scale` physical pixels per logical unit,
    /// knowing `seed`'s characters and the UI chrome symbols from the start.
    pub fn new(pixel_scale: f32, seed: &str) -> Text {
        Text {
            inner: RefCell::new(TextInner {
                fonts: Fonts::new([seed, UI_SEED]),
                pixel_scale: quantize(pixel_scale),
                widths: HashMap::new(),
                widths_count: 0,
                cstr: Vec::with_capacity(128),
            }),
        }
    }

    /// Pre-rasterizes the common font atlases so the first frame does not hitch.
    pub fn prewarm(&self) {
        if !unsafe { ffi::IsWindowReady() } {
            return;
        }
        let mut inner = self.inner.borrow_mut();
        let small = inner.atlas_px(0.0);
        for face in [Face::Title, Face::Bold, Face::Body] {
            let _ = inner.fonts.face(face.weight(), small);
        }
    }

    /// Bumps whenever font atlases are cleared or rebuilt, so cached FBOs know
    /// to repaint.
    pub fn generation(&self) -> u64 {
        self.inner.borrow().fonts.generation()
    }

    /// Follows a new physical pixel scale (`scale * dpi`, quantized to 0.1).
    pub fn resize(&mut self, pixel_scale: f32) {
        let q = quantize(pixel_scale);
        let inner = self.inner.get_mut();
        if (inner.pixel_scale - q).abs() > 1e-3 {
            inner.fonts.clear();
            inner.clear_widths();
            inner.pixel_scale = q;
        }
    }

    /// Makes sure every character of `s` can be drawn.
    pub fn need(&self, s: &str) {
        self.inner.borrow_mut().need(s);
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
    /// window points high, choosing the atlas for `pixel_size` physical pixels.
    pub fn draw(&self, face: Face, s: &str, at: Vector2, size: f32, pixel_size: f32, color: Color) {
        if s.is_empty() || color.a == 0 {
            return;
        }
        let mut inner = self.inner.borrow_mut();
        let font = inner.font(face, s, pixel_size * EM);
        let ptr = inner.c_ptr(s);
        unsafe { ffi::DrawTextEx(font, ptr, at, size * EM, 0.0, color) };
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
}
