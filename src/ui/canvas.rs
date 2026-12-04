//! Adapted from Emulation Center (https://github.com/gizlet/emulation-center),
//! Copyright (c) 2026 gizlet, under the MIT License; see NOTICE.md.
//!
//! Drawing on the 640×480 logical screen, letterboxed into the window, in
//! My Pocket Vocabulary's bright theme.
// Drawing takes a position, a size and colours.
#![allow(clippy::too_many_arguments, dead_code)]

use super::text::{Face, Text};
use raylib_sys::{self as ffi, Color, Rectangle, Vector2};

pub const W: f32 = 640.0;
pub const H: f32 = 480.0;

pub const fn rgb(hex: u32) -> Color {
    Color { r: (hex >> 16) as u8, g: (hex >> 8) as u8, b: hex as u8, a: 255 }
}

pub fn alpha(c: Color, a: f32) -> Color {
    Color { a: (c.a as f32 * a.clamp(0.0, 1.0)) as u8, ..c }
}

/// A `#RRGGBB` colour from the catalogue.
pub fn parse(hex: Option<&str>) -> Option<Color> {
    let digits = hex?.strip_prefix('#')?;
    (digits.len() == 6).then(|| u32::from_str_radix(digits, 16).ok().map(rgb)).flatten()
}

/// `c` mixed with black by `by` (0–1), for the darker edge under a block.
pub fn darker(c: Color, by: f32) -> Color {
    let k = 1.0 - by.clamp(0.0, 1.0);
    Color { r: (c.r as f32 * k) as u8, g: (c.g as f32 * k) as u8, b: (c.b as f32 * k) as u8, a: c.a }
}

/// `c` mixed with white by `by` (0–1).
pub fn lighter(c: Color, by: f32) -> Color {
    let mix = |v: u8| (v as f32 + (255.0 - v as f32) * by.clamp(0.0, 1.0)) as u8;
    Color { r: mix(c.r), g: mix(c.g), b: mix(c.b), a: c.a }
}

// A white page, flat colour blocks and solid buttons with a darker edge
// underneath; the colours of the approved web prototype.
pub const BG: Color = rgb(0xffffff);
pub const SURFACE: Color = rgb(0xf4f2fb);
pub const LINE: Color = rgb(0xe9e6f2);
pub const INK: Color = rgb(0x1f1b2e);
/// Secondary text: crumbs, counts, captions and hints.
pub const MUTED: Color = rgb(0x6e6a85);
pub const SOFT: Color = rgb(0x5a5670);
pub const PURPLE: Color = rgb(0x7b5cff);
pub const PURPLE_DARK: Color = rgb(0x5a3fe0);
pub const PURPLE_SOFT: Color = rgb(0xe4ddff);
pub const YELLOW: Color = rgb(0xfbbf24);
pub const YELLOW_DARK: Color = rgb(0xd99a0b);
pub const GREEN: Color = rgb(0x22c55e);
pub const GREEN_DARK: Color = rgb(0x16a34a);
pub const GREEN_SOFT: Color = rgb(0xe1f8ec);
pub const CORAL: Color = rgb(0xf05252);
pub const CORAL_DARK: Color = rgb(0xc53030);
pub const CORAL_SOFT: Color = rgb(0xffe8e8);
pub const BLUE: Color = rgb(0x3b82f6);
pub const BLUE_DARK: Color = rgb(0x2563eb);
pub const ORANGE: Color = rgb(0xff7a2f);
pub const TEAL: Color = rgb(0x12b5a5);
pub const TEAL_DARK: Color = rgb(0x0c8f83);
pub const TEAL_DEEP: Color = rgb(0x0a7a70);
pub const PICTURE: Color = rgb(0xfcf8e8);
pub const WHITE: Color = rgb(0xffffff);
pub const BLACK: Color = rgb(0x000000);
pub const CLEAR: Color = Color { r: 0, g: 0, b: 0, a: 0 };

/// `c` as raylib's colour.
pub fn art(c: Color) -> wordbook::art::Rgba {
    wordbook::art::Rgba::bytes(c.r, c.g, c.b, c.a)
}

/// `c` as seen at opacity `a` over the white page.
pub fn faded(c: Color, a: f32) -> Color {
    let a = a.clamp(0.0, 1.0);
    let mix = |v: u8| (v as f32 * a + 255.0 * (1.0 - a)).round() as u8;
    Color { r: mix(c.r), g: mix(c.g), b: mix(c.b), a: c.a }
}

/// A picture made in memory, as a texture.
pub fn upload(p: &wordbook::images::Pixels) -> ffi::Texture2D {
    let image = ffi::Image {
        data: p.rgba.as_ptr() as *mut _,
        width: p.width as i32,
        height: p.height as i32,
        mipmaps: 1,
        format: ffi::PixelFormat::PIXELFORMAT_UNCOMPRESSED_R8G8B8A8 as i32,
    };
    unsafe {
        let tex = ffi::LoadTextureFromImage(image);
        ffi::SetTextureFilter(tex, ffi::TextureFilter::TEXTURE_FILTER_BILINEAR as i32);
        tex
    }
}

/// An off-screen picture to draw into, such as a card with its title, that
/// is then drawn as one piece: turned in 3D, faded, scaled. What is drawn
/// into it is kept premultiplied by alpha.
pub struct Target {
    pub rt: ffi::RenderTexture2D,
}

impl Target {
    pub fn new(width: u32, height: u32) -> Target {
        let rt = unsafe { ffi::LoadRenderTexture(width.max(1) as i32, height.max(1) as i32) };
        unsafe { ffi::SetTextureFilter(rt.texture, ffi::TextureFilter::TEXTURE_FILTER_BILINEAR as i32) };
        Target { rt }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.rt.texture.width as u32, self.rt.texture.height as u32)
    }

    /// Draws into the target with `draw`, from clear.
    pub fn paint(&mut self, draw: impl FnOnce()) {
        unsafe {
            ffi::BeginTextureMode(self.rt);
            ffi::ClearBackground(CLEAR);
            // Colour by its alpha, alpha added up: premultiplied.
            ffi::rlSetBlendFactorsSeparate(0x0302, 0x0303, 1, 0x0303, 0x8006, 0x8006);
            ffi::BeginBlendMode(ffi::BlendMode::BLEND_CUSTOM_SEPARATE as i32);
        }
        draw();
        unsafe {
            ffi::EndBlendMode();
            ffi::EndTextureMode();
        }
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        unsafe { ffi::UnloadRenderTexture(self.rt) };
    }
}

fn segments(radius_px: f32) -> i32 {
    ((radius_px / 2.0).ceil() as i32).clamp(4, 24)
}

/// Maps the 640×480 logical screen onto the window, letterboxed.
#[derive(Clone, Copy)]
pub struct Canvas {
    scale: f32,
    ox: f32,
    oy: f32,
}

impl Canvas {
    pub fn now() -> Canvas {
        let (sw, sh) = unsafe { (ffi::GetScreenWidth() as f32, ffi::GetScreenHeight() as f32) };
        let scale = (sw / W).min(sh / H);
        Canvas { scale, ox: (sw - W * scale) / 2.0, oy: (sh - H * scale) / 2.0 }
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// A canvas drawing into an off-screen target at `scale` pixels per
    /// logical unit, with the origin at its top left.
    pub fn for_target(scale: f32) -> Canvas {
        Canvas { scale, ox: 0.0, oy: 0.0 }
    }

    /// This canvas zoomed by `k` about the logical point (cx, cy) and moved
    /// down by `dy`.
    pub fn zoomed(&self, k: f32, cx: f32, cy: f32, dy: f32) -> Canvas {
        let scale = self.scale * k;
        Canvas {
            scale,
            ox: self.ox + cx * self.scale - cx * scale,
            oy: self.oy + cy * self.scale - cy * scale + dy * self.scale,
        }
    }

    fn v(&self, x: f32, y: f32) -> Vector2 {
        Vector2 { x: self.ox + x * self.scale, y: self.oy + y * self.scale }
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rectangle {
        Rectangle {
            x: self.ox + x * self.scale,
            y: self.oy + y * self.scale,
            width: w * self.scale,
            height: h * self.scale,
        }
    }

    pub fn gradient_v(&self, x: f32, y: f32, w: f32, h: f32, top: Color, bottom: Color) {
        let r = self.rect(x, y, w, h);
        unsafe {
            ffi::DrawRectangleGradientV(
                r.x as i32,
                r.y as i32,
                r.width.ceil() as i32,
                r.height.ceil() as i32,
                top,
                bottom,
            )
        };
    }

    pub fn fill(&self, x: f32, y: f32, w: f32, h: f32, round: f32, color: Color) {
        if w <= 0.0 || h <= 0.0 || color.a == 0 {
            return;
        }
        let r = self.rect(x, y, w, h);
        unsafe {
            if round <= 0.0 {
                ffi::DrawRectangleRec(r, color);
            } else {
                let roundness = (2.0 * round / w.min(h)).min(1.0);
                ffi::DrawRectangleRounded(r, roundness, segments(round * self.scale), color);
            }
        }
    }

    /// An outline drawn inside the rectangle's bounds.
    pub fn outline(&self, x: f32, y: f32, w: f32, h: f32, round: f32, thick: f32, color: Color) {
        if color.a == 0 || w <= thick || h <= thick {
            return;
        }
        let t = thick;
        let (x, y, w, h, round) = (x + t / 2.0, y + t / 2.0, w - t, h - t, (round - t / 2.0).max(0.5));
        let roundness = (2.0 * round / w.min(h)).min(1.0);
        unsafe {
            ffi::DrawRectangleRoundedLinesEx(
                self.rect(x, y, w, h),
                roundness,
                segments(round * self.scale),
                t * self.scale,
                color,
            )
        };
    }

    pub fn circle(&self, cx: f32, cy: f32, r: f32, color: Color) {
        if color.a > 0 {
            unsafe { ffi::DrawCircleV(self.v(cx, cy), r * self.scale, color) };
        }
    }

    /// A disc fading from `inner` at the centre to `outer` at the rim.
    pub fn circle_gradient(&self, cx: f32, cy: f32, r: f32, inner: Color, outer: Color) {
        unsafe { ffi::DrawCircleGradient(self.v(cx, cy), r * self.scale, inner, outer) };
    }

    /// An arc between angles in degrees, 0° pointing right and growing clockwise.
    pub fn ring(&self, cx: f32, cy: f32, inner: f32, outer: f32, start: f32, end: f32, color: Color) {
        if color.a == 0 {
            return;
        }
        let segs = (((end - start).abs() / 6.0).ceil() as i32).max(8);
        unsafe { ffi::DrawRing(self.v(cx, cy), inner * self.scale, outer * self.scale, start, end, segs, color) };
    }

    /// A line with round caps.
    pub fn line(&self, x1: f32, y1: f32, x2: f32, y2: f32, thick: f32, color: Color) {
        unsafe { ffi::DrawLineEx(self.v(x1, y1), self.v(x2, y2), thick * self.scale, color) };
        self.circle(x1, y1, thick / 2.0, color);
        self.circle(x2, y2, thick / 2.0, color);
    }

    /// A filled triangle; the vertex order does not matter.
    pub fn triangle(&self, a: (f32, f32), b: (f32, f32), c: (f32, f32), color: Color) {
        let cross = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
        let (b, c) = if cross > 0.0 { (c, b) } else { (b, c) };
        unsafe { ffi::DrawTriangle(self.v(a.0, a.1), self.v(b.0, b.1), self.v(c.0, c.1), color) };
    }

    /// `s` with its top-left corner at (x, y).
    pub fn text(&self, t: &Text, face: Face, s: &str, x: f32, y: f32, size: f32, color: Color) {
        t.draw(face, s, self.v(x, y), size * self.scale, color);
    }

    /// `s` from `x`, centered vertically on `cy`. Returns its width.
    pub fn text_mid(&self, t: &Text, face: Face, s: &str, x: f32, cy: f32, size: f32, color: Color) -> f32 {
        self.text(t, face, s, x, cy - t.midline(face, size), size, color);
        t.measure(face, s, size)
    }

    /// `s` ending at `right`, centered vertically on `cy`. Returns its left edge.
    pub fn text_right(&self, t: &Text, face: Face, s: &str, right: f32, cy: f32, size: f32, color: Color) -> f32 {
        let x = right - t.measure(face, s, size);
        self.text(t, face, s, x, cy - t.midline(face, size), size, color);
        x
    }

    /// `s` centered on (cx, cy).
    pub fn text_center(&self, t: &Text, face: Face, s: &str, cx: f32, cy: f32, size: f32, color: Color) {
        let x = cx - t.measure(face, s, size) / 2.0;
        self.text(t, face, s, x, cy - t.midline(face, size), size, color);
    }

    /// A texture stretched over the logical rectangle.
    pub fn texture(&self, tex: &ffi::Texture2D, x: f32, y: f32, w: f32, h: f32, tint: Color) {
        let src = Rectangle { x: 0.0, y: 0.0, width: tex.width as f32, height: tex.height as f32 };
        unsafe { ffi::DrawTexturePro(*tex, src, self.rect(x, y, w, h), Vector2 { x: 0.0, y: 0.0 }, 0.0, tint) };
    }

    /// A texture fitted inside the logical rectangle, centered; returns where it went.
    pub fn texture_fit(
        &self,
        tex: &ffi::Texture2D,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        tint: Color,
    ) -> (f32, f32, f32, f32) {
        let (tw, th) = (tex.width.max(1) as f32, tex.height.max(1) as f32);
        let s = (w / tw).min(h / th);
        let (dw, dh) = (tw * s, th * s);
        let (dx, dy) = (x + (w - dw) / 2.0, y + (h - dh) / 2.0);
        self.texture(tex, dx, dy, dw, dh, tint);
        (dx, dy, dw, dh)
    }

    /// A target's picture over the logical rectangle at opacity `a`.
    pub fn target(&self, t: &Target, x: f32, y: f32, w: f32, h: f32, a: f32) {
        let tex = t.rt.texture;
        // Render textures are kept upside down.
        let src = Rectangle { x: 0.0, y: 0.0, width: tex.width as f32, height: -(tex.height as f32) };
        let k = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
        unsafe {
            ffi::BeginBlendMode(ffi::BlendMode::BLEND_ALPHA_PREMULTIPLY as i32);
            ffi::DrawTexturePro(
                tex,
                src,
                self.rect(x, y, w, h),
                Vector2 { x: 0.0, y: 0.0 },
                0.0,
                Color { r: k, g: k, b: k, a: k },
            );
            ffi::EndBlendMode();
        }
    }

    /// A target's picture `w`×`h` centred on (cx, cy), turned `degrees`
    /// about its vertical axis and seen in perspective from `distance`
    /// away: the near edge grows and the far one shrinks. Negative degrees
    /// bring the right edge nearer.
    pub fn turned(&self, t: &Target, cx: f32, cy: f32, w: f32, h: f32, degrees: f32, a: f32, distance: f32) {
        if a <= 0.0 || w <= 0.0 || h <= 0.0 {
            return;
        }
        const STRIPS: usize = 40;
        let (s, c) = degrees.to_radians().sin_cos();
        let strips = if degrees.abs() < 0.05 { 1 } else { STRIPS };
        let corner = |u: f32| {
            let x = (u - 0.5) * w;
            let k = distance / (distance + x * s);
            (cx + x * c * k, h / 2.0 * k)
        };
        let k = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
        unsafe {
            ffi::BeginBlendMode(ffi::BlendMode::BLEND_ALPHA_PREMULTIPLY as i32);
            ffi::rlCheckRenderBatchLimit(4 * strips as i32);
            ffi::rlSetTexture(t.rt.texture.id);
            ffi::rlBegin(ffi::RL_QUADS as i32);
            ffi::rlColor4ub(k, k, k, k);
            for i in 0..strips {
                let (u0, u1) = (i as f32 / strips as f32, (i + 1) as f32 / strips as f32);
                let ((x0, h0), (x1, h1)) = (corner(u0), corner(u1));
                // Upside down, as render textures are kept.
                for (u, v, (px, py)) in [
                    (u0, 1.0, (x0, cy - h0)),
                    (u0, 0.0, (x0, cy + h0)),
                    (u1, 0.0, (x1, cy + h1)),
                    (u1, 1.0, (x1, cy - h1)),
                ] {
                    let p = self.v(px, py);
                    ffi::rlTexCoord2f(u, v);
                    ffi::rlVertex2f(p.x, p.y);
                }
            }
            ffi::rlEnd();
            ffi::rlSetTexture(0);
            ffi::EndBlendMode();
        }
    }

    /// Restricts drawing to the logical rectangle until `unclip`.
    pub fn clip(&self, x: f32, y: f32, w: f32, h: f32) {
        let r = self.rect(x, y, w, h);
        unsafe { ffi::BeginScissorMode(r.x as i32, r.y as i32, r.width.ceil() as i32, r.height.ceil() as i32) };
    }

    pub fn unclip(&self) {
        unsafe { ffi::EndScissorMode() };
    }
}
