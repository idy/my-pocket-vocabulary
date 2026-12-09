//! Adapted from Emulation Center (https://github.com/gizlet/emulation-center)
//! and rayui (https://github.com/gizlet/rayui), Copyright (c) 2026 gizlet,
//! under the MIT License; see NOTICE.md.
//!
//! Drawing on the responsive logical viewport (640×480 on 4:3 handhelds,
//! expanding cleanly on wider or taller desktop windows) in My Pocket
//! Vocabulary's bright theme. All 2D primitives batch into a single `RL_QUADS`
//! stream bound to a shared 128×128 procedural `ShapeAtlas` so handheld GPUs
//! (Mali-G31 / Panfrost) stay well inside the 60 FPS dynamic-vertex budget.
// Drawing takes a position, a size and colours.
#![allow(clippy::too_many_arguments, dead_code)]

use super::text::{Face, Text};
use raylib_sys::{self as ffi, Color, Rectangle, Vector2};
use std::cell::RefCell;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

pub const W: f32 = 640.0;
pub const H: f32 = 480.0;

// ---- Shared 128×128 procedural shape atlas (adapted from gizlet/rayui) ----
const ATLAS_SIZE: usize = 128;
const ATLAS_F: f32 = ATLAS_SIZE as f32;
const DISC_R: f32 = 29.0;
const DISC_SPAN: f32 = 30.5;
const STAR_R: f32 = 28.0;
const STAR_SPAN: f32 = 30.0;
const WHITE_UV: f32 = 32.0 / ATLAS_F;

struct ShapeAtlas {
    tex: ffi::Texture2D,
}

fn star_polygon(cx: f32, cy: f32, radius: f32) -> Vec<(f32, f32)> {
    let inner = radius * 0.48;
    let round = radius * 0.14;
    let step = TAU / 10.0;
    let tip = (radius, 0.0);
    let valley = (inner * step.cos(), inner * step.sin());
    let (ex, ey) = (valley.0 - tip.0, valley.1 - tip.1);
    let half = (ey.abs() / (ex * ex + ey * ey).sqrt()).asin();
    let center = radius - round / half.sin();
    let sweep = FRAC_PI_2 - half;
    let arc = 4;
    let mut points = Vec::with_capacity(5 * (arc + 2));
    for index in 0..5 {
        let angle = index as f32 * TAU / 5.0 - FRAC_PI_2;
        let (ox, oy) = (cx + angle.cos() * center, cy + angle.sin() * center);
        for k in 0..=arc {
            let theta = angle - sweep + 2.0 * sweep * k as f32 / arc as f32;
            points.push((ox + theta.cos() * round, oy + theta.sin() * round));
        }
        let between = angle + PI / 5.0;
        points.push((cx + between.cos() * inner, cy + between.sin() * inner));
    }
    points
}

fn polygon_sdf(x: f32, y: f32, pts: &[(f32, f32)]) -> f32 {
    let mut inside = false;
    let mut min_sq = f32::INFINITY;
    let n = pts.len();
    for i in 0..n {
        let (ax, ay) = pts[i];
        let (bx, by) = pts[(i + 1) % n];
        if (ay > y) != (by > y) {
            let ix = ax + (y - ay) * (bx - ax) / (by - ay);
            if x < ix {
                inside = !inside;
            }
        }
        let (dx, dy) = (bx - ax, by - ay);
        let len_sq = dx * dx + dy * dy;
        let t = if len_sq > 1e-12 { (((x - ax) * dx + (y - ay) * dy) / len_sq).clamp(0.0, 1.0) } else { 0.0 };
        let d_sq = (x - (ax + dx * t)).powi(2) + (y - (ay + dy * t)).powi(2);
        if d_sq < min_sq {
            min_sq = d_sq;
        }
    }
    let dist = min_sq.sqrt();
    if inside {
        -dist
    } else {
        dist
    }
}

fn shape_atlas_pixels() -> Vec<Color> {
    let star_pts = star_polygon(96.0, 96.0, STAR_R);
    let mut pixels = vec![Color { r: 255, g: 255, b: 255, a: 0 }; ATLAS_SIZE * ATLAS_SIZE];
    for py in 0..ATLAS_SIZE {
        let row = py * ATLAS_SIZE;
        let fy = py as f32 + 0.5;
        for px in 0..ATLAS_SIZE {
            let fx = px as f32 + 0.5;
            let cov = if px < 64 && py < 64 {
                // Tile (0, 0): crisp antialiased disc centered at (32, 32), R = 29.
                let d = (fx - 32.0).hypot(fy - 32.0) - DISC_R;
                (0.5 - d).clamp(0.0, 1.0)
            } else if px >= 64 && py < 64 {
                // Tile (1, 0): soft drop shadow disc centered at (96, 32), fade 14..30.
                let d = (fx - 96.0).hypot(fy - 32.0);
                let t = ((d - 14.0) / 16.0).clamp(0.0, 1.0);
                (1.0 - t) * (1.0 - t)
            } else if px < 64 && py >= 64 {
                // Tile (0, 1): linear radial glow centered at (32, 96), fade 0..30.
                let t = ((fx - 32.0).hypot(fy - 96.0) / 30.0).clamp(0.0, 1.0);
                1.0 - t
            } else {
                // Tile (1, 1): antialiased 5-pointed rounded star centered at (96, 96), R = 28.
                (0.5 - polygon_sdf(fx, fy, &star_pts)).clamp(0.0, 1.0)
            };
            pixels[row + px].a = (cov * 255.0).round() as u8;
        }
    }
    pixels
}

impl ShapeAtlas {
    fn new() -> Self {
        if !unsafe { ffi::IsWindowReady() } {
            return Self { tex: ffi::Texture2D { id: 0, width: 0, height: 0, mipmaps: 0, format: 0 } };
        }
        let mut pixels = shape_atlas_pixels();
        let image = ffi::Image {
            data: pixels.as_mut_ptr().cast(),
            width: ATLAS_SIZE as i32,
            height: ATLAS_SIZE as i32,
            mipmaps: 1,
            format: ffi::PixelFormat::PIXELFORMAT_UNCOMPRESSED_R8G8B8A8 as i32,
        };
        let tex = unsafe {
            let tex = ffi::LoadTextureFromImage(image);
            if tex.id != 0 {
                ffi::SetTextureFilter(tex, ffi::TextureFilter::TEXTURE_FILTER_BILINEAR as i32);
                ffi::SetTextureWrap(tex, ffi::TextureWrap::TEXTURE_WRAP_CLAMP as i32);
            }
            tex
        };
        Self { tex }
    }

    #[inline]
    unsafe fn emit_quad(x0: f32, y0: f32, x1: f32, y1: f32, u0: f32, v0: f32, u1: f32, v1: f32) {
        ffi::rlTexCoord2f(u0, v0);
        ffi::rlVertex2f(x0, y0);
        ffi::rlTexCoord2f(u0, v1);
        ffi::rlVertex2f(x0, y1);
        ffi::rlTexCoord2f(u1, v1);
        ffi::rlVertex2f(x1, y1);
        ffi::rlTexCoord2f(u1, v0);
        ffi::rlVertex2f(x1, y0);
    }

    fn draw_9slice(&self, xs: [f32; 4], ys: [f32; 4], us: [f32; 4], vs: [f32; 4], c: Color, skip_center: bool) {
        unsafe {
            ffi::rlSetTexture(self.tex.id);
            ffi::rlBegin(ffi::RL_QUADS as i32);
            ffi::rlNormal3f(0.0, 0.0, 1.0);
            ffi::rlColor4ub(c.r, c.g, c.b, c.a);
            for iy in 0..3 {
                let (y0, y1) = (ys[iy], ys[iy + 1]);
                if y1 <= y0 + 0.01 {
                    continue;
                }
                for ix in 0..3 {
                    if skip_center && ix == 1 && iy == 1 {
                        continue;
                    }
                    let (x0, x1) = (xs[ix], xs[ix + 1]);
                    if x1 <= x0 + 0.01 {
                        continue;
                    }
                    Self::emit_quad(x0, y0, x1, y1, us[ix], vs[iy], us[ix + 1], vs[iy + 1]);
                }
            }
            ffi::rlEnd();
            ffi::rlSetTexture(0);
        }
    }
}

#[derive(Default)]
struct ProfileState {
    batch: Option<*mut ffi::rlRenderBatch>,
    label: String,
    in_fbo: bool,
    cur_draws: usize,
    cur_verts: usize,
    cur_fbo_paints: usize,
    cur_fbo_verts: usize,
    frames: Vec<(f64, usize, usize, usize, usize)>,
}

thread_local! {
    static ATLAS: RefCell<Option<ShapeAtlas>> = const { RefCell::new(None) };
    static ACTIVE_CLIP: RefCell<Option<(i32, i32, i32, i32)>> = const { RefCell::new(None) };
    static PROFILE: RefCell<ProfileState> = RefCell::new(ProfileState::default());
}

fn with_atlas<R>(f: impl FnOnce(&ShapeAtlas) -> R) -> Option<R> {
    ATLAS.with(|slot| {
        let mut slot = slot.borrow_mut();
        let atlas = slot.get_or_insert_with(ShapeAtlas::new);
        (atlas.tex.id != 0).then(|| f(atlas))
    })
}

/// Unloads GPU resources owned by `canvas` before `CloseWindow()`.
pub fn shutdown() {
    ATLAS.with(|slot| {
        if let Some(atlas) = slot.borrow_mut().take() {
            if atlas.tex.id != 0 {
                unsafe { ffi::UnloadTexture(atlas.tex) };
            }
        }
    });
    ACTIVE_CLIP.with(|c| *c.borrow_mut() = None);
}

pub fn profile_enable(batch: *mut ffi::rlRenderBatch, label: String) {
    PROFILE.with(|p| {
        let mut p = p.borrow_mut();
        p.batch = Some(batch);
        p.label = label;
    });
}

pub fn profile_begin_frame() {
    PROFILE.with(|p| {
        let mut p = p.borrow_mut();
        p.cur_draws = 0;
        p.cur_verts = 0;
        p.cur_fbo_paints = 0;
        p.cur_fbo_verts = 0;
        p.in_fbo = false;
    });
}

pub fn profile_sample_batch() {
    PROFILE.with(|p| {
        let mut p = p.borrow_mut();
        let Some(ptr) = p.batch else { return };
        let (draws, verts) = unsafe {
            let batch = &*ptr;
            let count = batch.drawCounter.max(0) as usize;
            let slice = std::slice::from_raw_parts(batch.draws, count);
            let mut d = 0usize;
            let mut v = 0usize;
            for call in slice {
                if call.vertexCount > 0 {
                    d += 1;
                    v += call.vertexCount as usize;
                }
            }
            (d, v)
        };
        if p.in_fbo {
            p.cur_fbo_verts += verts;
        } else {
            p.cur_draws += draws;
            p.cur_verts += verts;
        }
    });
}

pub fn profile_end_frame(record: bool, work_ms: f64) {
    profile_sample_batch();
    PROFILE.with(|p| {
        let mut p = p.borrow_mut();
        if p.batch.is_some() && record {
            let sample = (work_ms, p.cur_draws, p.cur_verts, p.cur_fbo_paints, p.cur_fbo_verts);
            p.frames.push(sample);
        }
    });
}

pub fn profile_report() {
    PROFILE.with(|p| {
        let p = p.borrow();
        if p.batch.is_none() || p.frames.is_empty() {
            return;
        }
        let n = p.frames.len();
        let mut works: Vec<f64> = p.frames.iter().map(|s| s.0).collect();
        works.sort_by(f64::total_cmp);
        let w_avg = works.iter().sum::<f64>() / n as f64;
        let w_p95 = works[(n * 95).div_ceil(100).saturating_sub(1)];
        let max_draws = p.frames.iter().map(|s| s.1).max().unwrap_or(0);
        let max_verts = p.frames.iter().map(|s| s.2).max().unwrap_or(0);
        let fbo_paints: usize = p.frames.iter().map(|s| s.3).sum();
        let max_fbo_verts = p.frames.iter().map(|s| s.4).max().unwrap_or(0);
        eprintln!(
            "PROFILE {:12} frames={:3} work_avg={:5.2}ms work_p95={:5.2}ms main_draws={:3} main_verts={:5} fbo_paints={:3} fbo_verts_max={:5}",
            p.label, n, w_avg, w_p95, max_draws, max_verts, fbo_paints, max_fbo_verts
        );
    });
}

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
        ffi::SetTextureWrap(tex, ffi::TextureWrap::TEXTURE_WRAP_CLAMP as i32);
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
        PROFILE.with(|p| {
            let mut p = p.borrow_mut();
            p.in_fbo = true;
            p.cur_fbo_paints += 1;
        });
        unsafe {
            ffi::BeginTextureMode(self.rt);
            ffi::ClearBackground(CLEAR);
            // Colour by its alpha, alpha added up: premultiplied.
            ffi::rlSetBlendFactorsSeparate(0x0302, 0x0303, 1, 0x0303, 0x8006, 0x8006);
            ffi::BeginBlendMode(ffi::BlendMode::BLEND_CUSTOM_SEPARATE as i32);
        }
        draw();
        profile_sample_batch();
        unsafe {
            ffi::EndBlendMode();
            ffi::EndTextureMode();
        }
        PROFILE.with(|p| p.borrow_mut().in_fbo = false);
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        unsafe { ffi::UnloadRenderTexture(self.rt) };
    }
}

fn segments(radius_px: f32) -> i32 {
    // Keep >= 4: raylib treats segments < 4 in DrawRectangleRoundedLinesEx as
    // auto-tessellation (12–20+ segments per corner).
    ((radius_px * 0.25).ceil() as i32).clamp(4, 6)
}

/// Maps logical coordinates onto the window.
///
/// The safe 4:3 region `0..640` × `0..480` stays centered at `scale`, while
/// `left()`..`right()` and `top()`..`bottom()` expose the full viewport so
/// backgrounds, bars, carousels and lists adapt cleanly to wide or tall
/// desktop windows without pillarbox bars.
#[derive(Clone, Copy)]
pub struct Canvas {
    scale: f32,
    dpi: f32,
    ox: f32,
    oy: f32,
    sw: f32,
    sh: f32,
}

impl Canvas {
    pub fn now() -> Canvas {
        let (sw, sh) = unsafe { (ffi::GetScreenWidth().max(1) as f32, ffi::GetScreenHeight().max(1) as f32) };
        let dpi = if cfg!(feature = "gizlet-os") { 1.0 } else { unsafe { ffi::GetWindowScaleDPI().x }.max(1.0) };
        let scale = (sw / W).min(sh / H).max(0.1);
        Canvas { scale, dpi, ox: (sw - W * scale) / 2.0, oy: (sh - H * scale) / 2.0, sw, sh }
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub fn dpi(&self) -> f32 {
        self.dpi
    }

    /// Physical pixels per logical unit (`scale * dpi`), for rasterizing font
    /// atlases, photos and offscreen FBO targets sharply on HiDPI screens.
    pub fn pixel_scale(&self) -> f32 {
        self.scale * self.dpi
    }

    /// Full viewport edges in logical units (0..640 × 0..480 on 4:3 screens).
    pub fn left(&self) -> f32 {
        -self.ox / self.scale
    }

    pub fn right(&self) -> f32 {
        (self.sw - self.ox) / self.scale
    }

    pub fn top(&self) -> f32 {
        -self.oy / self.scale
    }

    pub fn bottom(&self) -> f32 {
        (self.sh - self.oy) / self.scale
    }

    pub fn view_w(&self) -> f32 {
        self.sw / self.scale
    }

    pub fn view_h(&self) -> f32 {
        self.sh / self.scale
    }

    /// Comfortable centered content horizontal bounds `(left, right)` that
    /// expand up to `max_w` logical units on wide desktop monitors while
    /// keeping `0..640` on 4:3 handhelds.
    pub fn content_x(&self, max_w: f32) -> (f32, f32) {
        let w = self.view_w().min(max_w).max(W);
        (W / 2.0 - w / 2.0, W / 2.0 + w / 2.0)
    }

    /// A canvas drawing into an off-screen target at `pixel_scale` pixels per
    /// logical unit, with the origin at its top left.
    pub fn for_target(pixel_scale: f32) -> Canvas {
        Canvas { scale: pixel_scale, dpi: 1.0, ox: 0.0, oy: 0.0, sw: W * pixel_scale, sh: H * pixel_scale }
    }

    /// This canvas zoomed by `k` about the logical point (cx, cy) and moved
    /// down by `dy`.
    pub fn zoomed(&self, k: f32, cx: f32, cy: f32, dy: f32) -> Canvas {
        let scale = self.scale * k;
        Canvas {
            scale,
            dpi: self.dpi,
            ox: self.ox + cx * self.scale - cx * scale,
            oy: self.oy + cy * self.scale - cy * scale + dy * self.scale,
            sw: self.sw,
            sh: self.sh,
        }
    }

    #[inline]
    fn v(&self, x: f32, y: f32) -> Vector2 {
        Vector2 { x: self.ox + x * self.scale, y: self.oy + y * self.scale }
    }

    #[inline]
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rectangle {
        Rectangle {
            x: self.ox + x * self.scale,
            y: self.oy + y * self.scale,
            width: w * self.scale,
            height: h * self.scale,
        }
    }

    pub fn gradient_v(&self, x: f32, y: f32, w: f32, h: f32, top: Color, bottom: Color) {
        if w <= 0.0 || h <= 0.0 || (top.a == 0 && bottom.a == 0) {
            return;
        }
        let r = self.rect(x, y, w, h);
        if with_atlas(|atlas| unsafe {
            ffi::rlSetTexture(atlas.tex.id);
            ffi::rlBegin(ffi::RL_QUADS as i32);
            ffi::rlNormal3f(0.0, 0.0, 1.0);
            ffi::rlTexCoord2f(WHITE_UV, WHITE_UV);
            ffi::rlColor4ub(top.r, top.g, top.b, top.a);
            ffi::rlVertex2f(r.x, r.y);
            ffi::rlColor4ub(bottom.r, bottom.g, bottom.b, bottom.a);
            ffi::rlVertex2f(r.x, r.y + r.height);
            ffi::rlVertex2f(r.x + r.width, r.y + r.height);
            ffi::rlColor4ub(top.r, top.g, top.b, top.a);
            ffi::rlVertex2f(r.x + r.width, r.y);
            ffi::rlEnd();
            ffi::rlSetTexture(0);
        })
        .is_none()
        {
            unsafe {
                ffi::DrawRectangleGradientV(
                    r.x as i32,
                    r.y as i32,
                    r.width.ceil() as i32,
                    r.height.ceil() as i32,
                    top,
                    bottom,
                );
            }
        }
    }

    pub fn fill(&self, x: f32, y: f32, w: f32, h: f32, round: f32, color: Color) {
        if w <= 0.0 || h <= 0.0 || color.a == 0 {
            return;
        }
        let r = self.rect(x, y, w, h);
        let rad = (round * self.scale).min(r.width * 0.5).min(r.height * 0.5);
        if rad <= 1.5 {
            if with_atlas(|atlas| unsafe {
                ffi::rlSetTexture(atlas.tex.id);
                ffi::rlBegin(ffi::RL_QUADS as i32);
                ffi::rlNormal3f(0.0, 0.0, 1.0);
                ffi::rlColor4ub(color.r, color.g, color.b, color.a);
                ShapeAtlas::emit_quad(r.x, r.y, r.x + r.width, r.y + r.height, WHITE_UV, WHITE_UV, WHITE_UV, WHITE_UV);
                ffi::rlEnd();
                ffi::rlSetTexture(0);
            })
            .is_none()
            {
                unsafe { ffi::DrawRectangleRec(r, color) };
            }
            return;
        }
        if rad <= 96.0
            && with_atlas(|atlas| unsafe {
                // 7-quad rounded rect: 3 top (corners + edge), 1 solid middle band, 3 bottom (28 vertices).
                let pad = rad * ((DISC_SPAN - DISC_R) / DISC_R);
                let u0 = (32.0 - DISC_SPAN) / ATLAS_F;
                let u1 = (32.0 + DISC_SPAN) / ATLAS_F;
                let (x0, x1, x2, x3) = (r.x - pad, r.x + rad, r.x + r.width - rad, r.x + r.width + pad);
                let (y0, y1, y2, y3) = (r.y - pad, r.y + rad, r.y + r.height - rad, r.y + r.height + pad);
                ffi::rlSetTexture(atlas.tex.id);
                ffi::rlBegin(ffi::RL_QUADS as i32);
                ffi::rlNormal3f(0.0, 0.0, 1.0);
                ffi::rlColor4ub(color.r, color.g, color.b, color.a);
                ShapeAtlas::emit_quad(x0, y0, x1, y1, u0, u0, WHITE_UV, WHITE_UV);
                if x2 > x1 + 0.01 {
                    ShapeAtlas::emit_quad(x1, y0, x2, y1, WHITE_UV, u0, WHITE_UV, WHITE_UV);
                }
                ShapeAtlas::emit_quad(x2, y0, x3, y1, WHITE_UV, u0, u1, WHITE_UV);
                if y2 > y1 + 0.01 {
                    ShapeAtlas::emit_quad(r.x, y1, r.x + r.width, y2, WHITE_UV, WHITE_UV, WHITE_UV, WHITE_UV);
                }
                ShapeAtlas::emit_quad(x0, y2, x1, y3, u0, WHITE_UV, WHITE_UV, u1);
                if x2 > x1 + 0.01 {
                    ShapeAtlas::emit_quad(x1, y2, x2, y3, WHITE_UV, WHITE_UV, WHITE_UV, u1);
                }
                ShapeAtlas::emit_quad(x2, y2, x3, y3, WHITE_UV, WHITE_UV, u1, u1);
                ffi::rlEnd();
                ffi::rlSetTexture(0);
            })
            .is_some()
        {
            return;
        }
        unsafe {
            let roundness = (2.0 * round / w.min(h)).min(1.0);
            ffi::DrawRectangleRounded(r, roundness, segments(rad), color);
        }
    }

    /// An outline drawn inside the rectangle's bounds.
    pub fn outline(&self, x: f32, y: f32, w: f32, h: f32, round: f32, thick: f32, color: Color) {
        if color.a == 0 || w <= thick || h <= thick || thick <= 0.0 {
            return;
        }
        let r = self.rect(x, y, w, h);
        let tp = thick * self.scale;
        let ro = (round * self.scale).min(r.width * 0.5).min(r.height * 0.5);
        if ro <= 1.5
            && with_atlas(|atlas| unsafe {
                ffi::rlSetTexture(atlas.tex.id);
                ffi::rlBegin(ffi::RL_QUADS as i32);
                ffi::rlNormal3f(0.0, 0.0, 1.0);
                ffi::rlColor4ub(color.r, color.g, color.b, color.a);
                ShapeAtlas::emit_quad(r.x, r.y, r.x + r.width, r.y + tp, WHITE_UV, WHITE_UV, WHITE_UV, WHITE_UV);
                ShapeAtlas::emit_quad(
                    r.x,
                    r.y + r.height - tp,
                    r.x + r.width,
                    r.y + r.height,
                    WHITE_UV,
                    WHITE_UV,
                    WHITE_UV,
                    WHITE_UV,
                );
                ShapeAtlas::emit_quad(
                    r.x,
                    r.y + tp,
                    r.x + tp,
                    r.y + r.height - tp,
                    WHITE_UV,
                    WHITE_UV,
                    WHITE_UV,
                    WHITE_UV,
                );
                ShapeAtlas::emit_quad(
                    r.x + r.width - tp,
                    r.y + tp,
                    r.x + r.width,
                    r.y + r.height - tp,
                    WHITE_UV,
                    WHITE_UV,
                    WHITE_UV,
                    WHITE_UV,
                );
                ffi::rlEnd();
                ffi::rlSetTexture(0);
            })
            .is_some()
        {
            return;
        }
        if ro >= tp
            && with_atlas(|atlas| unsafe {
                let ri = ro - tp;
                let segs = ((ro * 0.25).ceil() as usize).clamp(4, 6);
                let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.width, r.y + r.height);
                ffi::rlSetTexture(atlas.tex.id);
                ffi::rlBegin(ffi::RL_QUADS as i32);
                ffi::rlNormal3f(0.0, 0.0, 1.0);
                ffi::rlTexCoord2f(WHITE_UV, WHITE_UV);
                ffi::rlColor4ub(color.r, color.g, color.b, color.a);
                if x1 - x0 > 2.0 * ro + 0.01 {
                    ShapeAtlas::emit_quad(x0 + ro, y0, x1 - ro, y0 + tp, WHITE_UV, WHITE_UV, WHITE_UV, WHITE_UV);
                    ShapeAtlas::emit_quad(x0 + ro, y1 - tp, x1 - ro, y1, WHITE_UV, WHITE_UV, WHITE_UV, WHITE_UV);
                }
                if y1 - y0 > 2.0 * ro + 0.01 {
                    ShapeAtlas::emit_quad(x0, y0 + ro, x0 + tp, y1 - ro, WHITE_UV, WHITE_UV, WHITE_UV, WHITE_UV);
                    ShapeAtlas::emit_quad(x1 - tp, y0 + ro, x1, y1 - ro, WHITE_UV, WHITE_UV, WHITE_UV, WHITE_UV);
                }
                let corners = [
                    (x0 + ro, y0 + ro, PI, 3.0 * FRAC_PI_2),
                    (x1 - ro, y0 + ro, 3.0 * FRAC_PI_2, TAU),
                    (x1 - ro, y1 - ro, 0.0, FRAC_PI_2),
                    (x0 + ro, y1 - ro, FRAC_PI_2, PI),
                ];
                for (cx, cy, a_start, a_end) in corners {
                    let step = (a_end - a_start) / segs as f32;
                    let mut c0 = a_start.cos();
                    let mut s0 = a_start.sin();
                    for i in 1..=segs {
                        let a = a_start + step * i as f32;
                        let (c1, s1) = (a.cos(), a.sin());
                        ffi::rlVertex2f(cx + c0 * ri, cy + s0 * ri);
                        ffi::rlVertex2f(cx + c1 * ri, cy + s1 * ri);
                        ffi::rlVertex2f(cx + c1 * ro, cy + s1 * ro);
                        ffi::rlVertex2f(cx + c0 * ro, cy + s0 * ro);
                        c0 = c1;
                        s0 = s1;
                    }
                }
                ffi::rlEnd();
                ffi::rlSetTexture(0);
            })
            .is_some()
        {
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

    /// A soft drop shadow from the shared 9-slice blurred atlas (32–36 vertices,
    /// zero per-size CPU textures). Set `opaque_cover` when an opaque box will
    /// immediately cover the interior.
    pub fn shadow(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        drop: f32,
        blur: f32,
        color: Color,
        opaque_cover: bool,
    ) {
        if color.a == 0 || w <= 0.0 || h <= 0.0 {
            return;
        }
        let r = self.rect(x, y + drop, w, h);
        let spread = (blur * 0.72 * self.scale).max(2.0);
        let rad = (radius * self.scale).min(r.width * 0.5).min(r.height * 0.5);
        let corner = (rad + spread).min(r.width * 0.5 + spread).min(r.height * 0.5 + spread);
        let (x0, x1, x2, x3) =
            (r.x - spread, r.x - spread + corner, r.x + r.width + spread - corner, r.x + r.width + spread);
        let (y0, y1, y2, y3) =
            (r.y - spread, r.y - spread + corner, r.y + r.height + spread - corner, r.y + r.height + spread);
        let (u0, uc, u1) = (66.0 / ATLAS_F, 96.0 / ATLAS_F, 126.0 / ATLAS_F);
        let (v0, vc, v1) = (2.0 / ATLAS_F, 32.0 / ATLAS_F, 62.0 / ATLAS_F);
        let _ = with_atlas(|atlas| {
            atlas.draw_9slice(
                [x0, x1, x2, x3],
                [y0, y1, y2, y3],
                [u0, uc, uc, u1],
                [v0, vc, vc, v1],
                color,
                opaque_cover,
            );
        });
    }

    pub fn circle(&self, cx: f32, cy: f32, r: f32, color: Color) {
        if color.a == 0 || r <= 0.0 {
            return;
        }
        let center = self.v(cx, cy);
        let rp = r * self.scale;
        if rp <= 96.0
            && with_atlas(|atlas| unsafe {
                let e = rp * (DISC_SPAN / DISC_R);
                let u0 = (32.0 - DISC_SPAN) / ATLAS_F;
                let u1 = (32.0 + DISC_SPAN) / ATLAS_F;
                ffi::rlSetTexture(atlas.tex.id);
                ffi::rlBegin(ffi::RL_QUADS as i32);
                ffi::rlNormal3f(0.0, 0.0, 1.0);
                ffi::rlColor4ub(color.r, color.g, color.b, color.a);
                ShapeAtlas::emit_quad(center.x - e, center.y - e, center.x + e, center.y + e, u0, u0, u1, u1);
                ffi::rlEnd();
                ffi::rlSetTexture(0);
            })
            .is_some()
        {
            return;
        }
        let segs = (rp * 0.12).clamp(24.0, 40.0) as i32;
        unsafe { ffi::DrawCircleSector(center, rp, 0.0, 360.0, segs, color) };
    }

    /// A disc fading from `inner` at the centre to `outer` at the rim.
    pub fn circle_gradient(&self, cx: f32, cy: f32, r: f32, inner: Color, outer: Color) {
        let center = self.v(cx, cy);
        let rp = r * self.scale;
        if outer.a == 0
            && inner.a > 0
            && rp > 0.0
            && rp <= 200.0
            && with_atlas(|atlas| unsafe {
                ffi::rlSetTexture(atlas.tex.id);
                ffi::rlBegin(ffi::RL_QUADS as i32);
                ffi::rlNormal3f(0.0, 0.0, 1.0);
                ffi::rlColor4ub(inner.r, inner.g, inner.b, inner.a);
                ShapeAtlas::emit_quad(
                    center.x - rp,
                    center.y - rp,
                    center.x + rp,
                    center.y + rp,
                    2.0 / ATLAS_F,
                    66.0 / ATLAS_F,
                    62.0 / ATLAS_F,
                    126.0 / ATLAS_F,
                );
                ffi::rlEnd();
                ffi::rlSetTexture(0);
            })
            .is_some()
        {
            return;
        }
        if rp > 200.0 && (inner.a > 0 || outer.a > 0) {
            // Untextured 16-segment RL_QUADS fan (64 vertices, zero texture bandwidth).
            const SEGS: usize = 16;
            unsafe {
                ffi::rlSetTexture(ffi::rlGetTextureIdDefault());
                ffi::rlBegin(ffi::RL_QUADS as i32);
                ffi::rlNormal3f(0.0, 0.0, 1.0);
                ffi::rlTexCoord2f(0.0, 0.0);
                for i in 0..SEGS {
                    let a0 = TAU * i as f32 / SEGS as f32;
                    let a1 = TAU * (i + 1) as f32 / SEGS as f32;
                    ffi::rlColor4ub(inner.r, inner.g, inner.b, inner.a);
                    ffi::rlVertex2f(center.x, center.y);
                    ffi::rlVertex2f(center.x, center.y);
                    ffi::rlColor4ub(outer.r, outer.g, outer.b, outer.a);
                    ffi::rlVertex2f(center.x + a1.cos() * rp, center.y + a1.sin() * rp);
                    ffi::rlVertex2f(center.x + a0.cos() * rp, center.y + a0.sin() * rp);
                }
                ffi::rlEnd();
                ffi::rlSetTexture(0);
            }
            return;
        }
        unsafe { ffi::DrawCircleGradient(center, rp, inner, outer) };
    }

    /// An arc between angles in degrees, 0° pointing right and growing clockwise,
    /// batched in `RL_QUADS` inside the ShapeAtlas stream.
    pub fn ring(&self, cx: f32, cy: f32, inner: f32, outer: f32, start: f32, end: f32, color: Color) {
        if color.a == 0 || outer <= inner {
            return;
        }
        let (start, end) = if end < start { (end, start) } else { (start, end) };
        let sweep = end - start;
        if sweep < 0.5 {
            return;
        }
        let center = self.v(cx, cy);
        let (ri, ro) = (inner * self.scale, outer * self.scale);
        let segs = ((sweep / 10.0).ceil() as usize).clamp(6, 36);
        if with_atlas(|atlas| unsafe {
            let a0 = start.to_radians();
            let step = (end - start).to_radians() / segs as f32;
            ffi::rlSetTexture(atlas.tex.id);
            ffi::rlBegin(ffi::RL_QUADS as i32);
            ffi::rlNormal3f(0.0, 0.0, 1.0);
            ffi::rlTexCoord2f(WHITE_UV, WHITE_UV);
            ffi::rlColor4ub(color.r, color.g, color.b, color.a);
            let mut c0 = a0.cos();
            let mut s0 = a0.sin();
            for i in 1..=segs {
                let a = a0 + step * i as f32;
                let (c1, s1) = (a.cos(), a.sin());
                ffi::rlVertex2f(center.x + c0 * ri, center.y + s0 * ri);
                ffi::rlVertex2f(center.x + c1 * ri, center.y + s1 * ri);
                ffi::rlVertex2f(center.x + c1 * ro, center.y + s1 * ro);
                ffi::rlVertex2f(center.x + c0 * ro, center.y + s0 * ro);
                c0 = c1;
                s0 = s1;
            }
            ffi::rlEnd();
            ffi::rlSetTexture(0);
        })
        .is_none()
        {
            unsafe { ffi::DrawRing(center, ri, ro, start, end, segs as i32, color) };
        }
    }

    /// A 5-pointed rounded star drawn as a single 4-vertex quad from ShapeAtlas.
    pub fn star(&self, cx: f32, cy: f32, r: f32, color: Color) {
        if color.a == 0 || r <= 0.0 {
            return;
        }
        let center = self.v(cx, cy);
        let rp = r * self.scale;
        if with_atlas(|atlas| unsafe {
            let e = rp * (STAR_SPAN / STAR_R);
            let u0 = (96.0 - STAR_SPAN) / ATLAS_F;
            let u1 = (96.0 + STAR_SPAN) / ATLAS_F;
            ffi::rlSetTexture(atlas.tex.id);
            ffi::rlBegin(ffi::RL_QUADS as i32);
            ffi::rlNormal3f(0.0, 0.0, 1.0);
            ffi::rlColor4ub(color.r, color.g, color.b, color.a);
            ShapeAtlas::emit_quad(center.x - e, center.y - e, center.x + e, center.y + e, u0, u0, u1, u1);
            ffi::rlEnd();
            ffi::rlSetTexture(0);
        })
        .is_some()
        {
            return;
        }
        let point = |k: i32, radius: f32| {
            let a = (k as f32 * 36.0 - 90.0).to_radians();
            (cx + radius * a.cos(), cy + radius * a.sin())
        };
        for k in 0..5 {
            let (left, right) = (point(k * 2 - 1, r * 0.45), point(k * 2 + 1, r * 0.45));
            self.triangle(left, point(k * 2, r), right, color);
            self.triangle((cx, cy), left, right, color);
        }
    }

    /// A line batched in `RL_QUADS`, adding 4-vertex disc caps only when thick enough to see.
    pub fn line(&self, x1: f32, y1: f32, x2: f32, y2: f32, thick: f32, color: Color) {
        self.polyline(&[(x1, y1), (x2, y2)], thick, color);
    }

    /// A connected polyline batched in `RL_QUADS` with clamped miter joins and
    /// round caps only at the two ends.
    pub fn polyline(&self, pts: &[(f32, f32)], thick: f32, color: Color) {
        if color.a == 0 || thick <= 0.0 || pts.len() < 2 {
            return;
        }
        let tp = thick * self.scale;
        let half = tp * 0.5;
        let screen: Vec<(f32, f32)> = pts
            .iter()
            .map(|&(x, y)| {
                let v = self.v(x, y);
                (v.x, v.y)
            })
            .collect();
        if with_atlas(|atlas| unsafe {
            let n = screen.len();
            // Compute per-segment unit normals.
            let mut normals = Vec::with_capacity(n - 1);
            for i in 0..n - 1 {
                let dx = screen[i + 1].0 - screen[i].0;
                let dy = screen[i + 1].1 - screen[i].1;
                let len = dx.hypot(dy).max(1e-6);
                normals.push((-dy / len, dx / len));
            }
            // Compute clamped miter offset at each vertex.
            let mut offsets = Vec::with_capacity(n);
            offsets.push((normals[0].0 * half, normals[0].1 * half));
            for i in 1..n - 1 {
                let (n0, n1) = (normals[i - 1], normals[i]);
                let mx = n0.0 + n1.0;
                let my = n0.1 + n1.1;
                let mlen = mx.hypot(my);
                if mlen > 1e-4 {
                    let (ux, uy) = (mx / mlen, my / mlen);
                    let dot = (ux * n0.0 + uy * n0.1).max(0.45);
                    let scale = half / dot;
                    offsets.push((ux * scale, uy * scale));
                } else {
                    offsets.push((n0.0 * half, n0.1 * half));
                }
            }
            offsets.push((normals[n - 2].0 * half, normals[n - 2].1 * half));

            ffi::rlSetTexture(atlas.tex.id);
            ffi::rlBegin(ffi::RL_QUADS as i32);
            ffi::rlNormal3f(0.0, 0.0, 1.0);
            ffi::rlColor4ub(color.r, color.g, color.b, color.a);
            ffi::rlTexCoord2f(WHITE_UV, WHITE_UV);
            for i in 0..n - 1 {
                let (p0, p1) = (screen[i], screen[i + 1]);
                let (o0, o1) = (offsets[i], offsets[i + 1]);
                // Counter-clockwise in screen space (y-down) matches emit_quad front-face winding.
                ffi::rlVertex2f(p0.0 - o0.0, p0.1 - o0.1);
                ffi::rlVertex2f(p0.0 + o0.0, p0.1 + o0.1);
                ffi::rlVertex2f(p1.0 + o1.0, p1.1 + o1.1);
                ffi::rlVertex2f(p1.0 - o1.0, p1.1 - o1.1);
            }
            if thick >= 1.5 && tp >= 2.5 {
                let e = half * (DISC_SPAN / DISC_R);
                let u0 = (32.0 - DISC_SPAN) / ATLAS_F;
                let u1 = (32.0 + DISC_SPAN) / ATLAS_F;
                for &(cx, cy) in &[screen[0], screen[n - 1]] {
                    ShapeAtlas::emit_quad(cx - e, cy - e, cx + e, cy + e, u0, u0, u1, u1);
                }
            }
            ffi::rlEnd();
            ffi::rlSetTexture(0);
        })
        .is_some()
        {
            return;
        }
        for i in 0..pts.len() - 1 {
            unsafe { ffi::DrawLineEx(self.v(pts[i].0, pts[i].1), self.v(pts[i + 1].0, pts[i + 1].1), tp, color) };
        }
    }

    /// A filled triangle batched as a degenerate `RL_QUADS` inside ShapeAtlas.
    pub fn triangle(&self, a: (f32, f32), b: (f32, f32), c: (f32, f32), color: Color) {
        if color.a == 0 {
            return;
        }
        let cross = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
        let (b, c) = if cross > 0.0 { (c, b) } else { (b, c) };
        let (pa, pb, pc) = (self.v(a.0, a.1), self.v(b.0, b.1), self.v(c.0, c.1));
        if with_atlas(|atlas| unsafe {
            ffi::rlSetTexture(atlas.tex.id);
            ffi::rlBegin(ffi::RL_QUADS as i32);
            ffi::rlNormal3f(0.0, 0.0, 1.0);
            ffi::rlTexCoord2f(WHITE_UV, WHITE_UV);
            ffi::rlColor4ub(color.r, color.g, color.b, color.a);
            ffi::rlVertex2f(pa.x, pa.y);
            ffi::rlVertex2f(pb.x, pb.y);
            ffi::rlVertex2f(pc.x, pc.y);
            ffi::rlVertex2f(pc.x, pc.y);
            ffi::rlEnd();
            ffi::rlSetTexture(0);
        })
        .is_none()
        {
            unsafe { ffi::DrawTriangle(pa, pb, pc, color) };
        }
    }

    /// `s` with its top-left corner at (x, y).
    pub fn text(&self, t: &Text, face: Face, s: &str, x: f32, y: f32, size: f32, color: Color) {
        t.draw(face, s, self.v(x, y), size * self.scale, size * self.scale * self.dpi, color);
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
        profile_sample_batch();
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
            profile_sample_batch();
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
        const STRIPS: usize = 24;
        let (s, c) = degrees.to_radians().sin_cos();
        let strips = if degrees.abs() < 0.05 { 1 } else { STRIPS };
        let corner = |u: f32| {
            let x = (u - 0.5) * w;
            let k = distance / (distance + x * s);
            (cx + x * c * k, h / 2.0 * k)
        };
        let k = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
        profile_sample_batch();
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
            profile_sample_batch();
            ffi::EndBlendMode();
        }
    }

    /// Restricts drawing to the logical rectangle until `unclip`, deduplicating
    /// redundant scissor switches.
    pub fn clip(&self, x: f32, y: f32, w: f32, h: f32) {
        let r = self.rect(x, y, w, h);
        let next = (r.x.floor() as i32, r.y.floor() as i32, r.width.ceil() as i32, r.height.ceil() as i32);
        let unchanged = ACTIVE_CLIP.with(|c| {
            let mut slot = c.borrow_mut();
            if *slot == Some(next) {
                true
            } else {
                *slot = Some(next);
                false
            }
        });
        if unchanged {
            return;
        }
        profile_sample_batch();
        unsafe { ffi::BeginScissorMode(next.0, next.1, next.2, next.3) };
    }

    pub fn unclip(&self) {
        let had = ACTIVE_CLIP.with(|c| c.borrow_mut().take().is_some());
        if !had {
            return;
        }
        profile_sample_batch();
        unsafe { ffi::EndScissorMode() };
    }
}
