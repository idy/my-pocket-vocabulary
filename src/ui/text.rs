//! Text in rayui's fonts: Gizlet Sans from the Runtime (`GIZLET_FONT_DIR`)
//! on Gizlet OS, else the Inter, Space Grotesk and Droid Sans Fallback that
//! rayui bundles. As in My Pocket Library, sizes are em sizes, as on the
//! web, so the numbers match the web prototype's.
//!
//! The atlases hold every character seen so far and are rebuilt when a new
//! one appears. Most text comes from an atlas made for ordinary sizes; large
//! text, such as a word shown big, from a larger one, so it stays sharp.

use raylib_sys::{self as ffi, Color, Font, Vector2};
use rayui::platform::fonts::{Fonts, Weight};
use std::cell::RefCell;
use std::ffi::CString;

#[derive(Clone, Copy, PartialEq)]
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

/// Non-ASCII symbols used in the UI chrome so atlases do not rebuild mid-frame
/// on handhelds when opening lists, settings, breadcrumbs, phonics or print UI.
pub const UI_SEED: &str = "0123456789/·…：，。！？×+★›←→↑↓＿●◀▶≥（）✂音节魔法组合控元辅软开闭";

pub struct Text {
    fonts: RefCell<Fonts>,
    /// Pixels per logical unit on the screen.
    scale: f32,
}

fn label(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

impl Text {
    /// Fonts for a screen `scale` times the logical size, knowing `seed`'s
    /// characters and the UI chrome symbols from the start.
    pub fn new(scale: f32, seed: &str) -> Text {
        Text { fonts: RefCell::new(Fonts::new([seed, UI_SEED])), scale }
    }

    /// Follows a new screen scale.
    pub fn resize(&mut self, scale: f32) {
        if (self.scale - scale).abs() > 1e-3 {
            self.fonts.get_mut().clear();
            self.scale = scale;
        }
    }

    /// Makes sure every character of `s` can be drawn.
    pub fn need(&self, s: &str) {
        let mut fonts = self.fonts.borrow_mut();
        if fonts.ensure(s) {
            // What is drawn so far still uses the old atlases.
            unsafe { ffi::rlDrawRenderBatchActive() };
            fonts.rebuild_if_needed();
        }
    }

    /// How far below the top of a line of `size` its text is centred.
    pub fn midline(&self, face: Face, size: f32) -> f32 {
        size * EM * self.fonts.borrow().midline(face.weight())
    }

    /// The atlas for text `px` screen pixels high.
    fn font(&self, face: Face, s: &str, px: f32) -> Font {
        self.need(s);
        let small = (SMALL * self.scale).round();
        let size = if px > small * 1.25 { (LARGE * self.scale).round() } else { small };
        self.fonts.borrow_mut().face(face.weight(), size as u32)
    }

    /// Width of `s` at `size` logical units, in logical units.
    pub fn measure(&self, face: Face, s: &str, size: f32) -> f32 {
        if s.is_empty() {
            return 0.0;
        }
        let font = self.font(face, s, 0.0);
        unsafe { ffi::MeasureTextEx(font, label(s).as_ptr(), size * EM, 0.0).x }
    }

    /// Draws `s` with its top-left corner at the screen position `at`, `size`
    /// screen pixels high.
    pub fn draw(&self, face: Face, s: &str, at: Vector2, size: f32, color: Color) {
        if s.is_empty() || color.a == 0 {
            return;
        }
        let font = self.font(face, s, size * EM);
        unsafe { ffi::DrawTextEx(font, label(s).as_ptr(), at, size * EM, 0.0, color) };
    }

    /// `s` shortened with an ellipsis to fit `width`.
    pub fn fit(&self, face: Face, s: &str, size: f32, width: f32) -> String {
        if self.measure(face, s, size) <= width {
            return s.to_string();
        }
        let mut chars: Vec<char> = s.chars().collect();
        while !chars.is_empty() {
            chars.pop();
            let candidate: String = chars.iter().collect::<String>() + "…";
            if self.measure(face, &candidate, size) <= width {
                return candidate;
            }
        }
        "…".into()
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
