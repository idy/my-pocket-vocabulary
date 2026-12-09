//! Pictures drawn in memory, for shapes raylib draws without smoothing:
//! rounded boxes with a shaded fill, soft shadows, and pictures with rounded
//! corners. The UI draws each once at the screen's pixel size and keeps it as
//! a texture. Colours are straight (not premultiplied) RGBA.

use crate::images::Pixels;

/// A rectangle: left, top, width, height, in pixels.
pub type Rect = (f32, f32, f32, f32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba(pub f32, pub f32, pub f32, pub f32);

pub const WHITE: Rgba = Rgba(1.0, 1.0, 1.0, 1.0);
pub const BLACK: Rgba = Rgba(0.0, 0.0, 0.0, 1.0);

impl Rgba {
    pub const fn hex(hex: u32) -> Rgba {
        Rgba(((hex >> 16) & 255) as f32 / 255.0, ((hex >> 8) & 255) as f32 / 255.0, (hex & 255) as f32 / 255.0, 1.0)
    }

    pub fn bytes(r: u8, g: u8, b: u8, a: u8) -> Rgba {
        Rgba(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a as f32 / 255.0)
    }

    /// `self` moved toward `other` by `t`.
    pub fn mix(self, other: Rgba, t: f32) -> Rgba {
        let t = t.clamp(0.0, 1.0);
        let l = |a: f32, b: f32| a + (b - a) * t;
        Rgba(l(self.0, other.0), l(self.1, other.1), l(self.2, other.2), l(self.3, other.3))
    }

    pub fn with_alpha(self, a: f32) -> Rgba {
        Rgba(self.0, self.1, self.2, self.3 * a)
    }

    /// How far apart two opaque colours are, 0 to about 1.7.
    pub fn distance(self, other: Rgba) -> f32 {
        ((self.0 - other.0).powi(2) + (self.1 - other.1).powi(2) + (self.2 - other.2).powi(2)).sqrt()
    }
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A transparent picture.
pub fn blank(width: u32, height: u32) -> Pixels {
    Pixels { width, height, rgba: vec![0; width as usize * height as usize * 4] }
}

pub fn get(px: &Pixels, x: u32, y: u32) -> Rgba {
    let i = (y as usize * px.width as usize + x as usize) * 4;
    let p = &px.rgba[i..i + 4];
    Rgba::bytes(p[0], p[1], p[2], p[3])
}

fn put(px: &mut Pixels, x: u32, y: u32, c: Rgba) {
    let i = (y as usize * px.width as usize + x as usize) * 4;
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    px.rgba[i..i + 4].copy_from_slice(&[q(c.0), q(c.1), q(c.2), q(c.3)]);
}

/// Lays `c` over the pixel with coverage `cov`.
pub fn blend(px: &mut Pixels, x: u32, y: u32, c: Rgba, cov: f32) {
    let a = (c.3 * cov).clamp(0.0, 1.0);
    if a <= 0.0 {
        return;
    }
    let d = get(px, x, y);
    let out = a + d.3 * (1.0 - a);
    if out <= 0.0 {
        return;
    }
    let ch = |s: f32, t: f32| (s * a + t * d.3 * (1.0 - a)) / out;
    put(px, x, y, Rgba(ch(c.0, d.0), ch(c.1, d.1), ch(c.2, d.2), out));
}

/// The picture's colour at (x, y) in pixels, between pixel centres; colours
/// are weighted by alpha, so clear neighbours do not darken edges.
pub fn sample(px: &Pixels, x: f32, y: f32) -> Rgba {
    let (w, h) = (px.width as i64, px.height as i64);
    let (fx, fy) = (x - 0.5, y - 0.5);
    let (x0, y0) = (fx.floor() as i64, fy.floor() as i64);
    let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
    let at = |xi: i64, yi: i64| get(px, xi.clamp(0, w - 1) as u32, yi.clamp(0, h - 1) as u32);
    let mut acc = [0.0f32; 4];
    for (xi, yi, wgt) in [
        (x0, y0, (1.0 - tx) * (1.0 - ty)),
        (x0 + 1, y0, tx * (1.0 - ty)),
        (x0, y0 + 1, (1.0 - tx) * ty),
        (x0 + 1, y0 + 1, tx * ty),
    ] {
        let c = at(xi, yi);
        acc[0] += c.0 * c.3 * wgt;
        acc[1] += c.1 * c.3 * wgt;
        acc[2] += c.2 * c.3 * wgt;
        acc[3] += c.3 * wgt;
    }
    if acc[3] <= 1e-6 {
        return Rgba(0.0, 0.0, 0.0, 0.0);
    }
    Rgba(acc[0] / acc[3], acc[1] / acc[3], acc[2] / acc[3], acc[3])
}

/// Distance from (px, py) to the box `r` with corner radius `radius`;
/// negative inside.
pub fn round_box(px: f32, py: f32, (x, y, w, h): Rect, radius: f32) -> f32 {
    let (hw, hh) = (w / 2.0, h / 2.0);
    let r = radius.min(hw).min(hh).max(0.0);
    let qx = (px - x - hw).abs() - (hw - r);
    let qy = (py - y - hh).abs() - (hh - r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

/// Fills `shape`, a distance function, with `color` inside `bounds`:
/// smoothed over one pixel, or blurred over `soft` pixels either side of
/// the edge.
pub fn paint(
    px: &mut Pixels,
    bounds: Rect,
    shape: impl Fn(f32, f32) -> f32,
    color: impl Fn(f32, f32) -> Rgba,
    soft: f32,
) {
    let x0 = bounds.0.floor().max(0.0) as u32;
    let y0 = bounds.1.floor().max(0.0) as u32;
    let x1 = ((bounds.0 + bounds.2).ceil().max(0.0) as u32).min(px.width);
    let y1 = ((bounds.1 + bounds.3).ceil().max(0.0) as u32).min(px.height);
    for y in y0..y1 {
        for x in x0..x1 {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = shape(fx, fy);
            let cov = if soft > 1.0 { 1.0 - smoothstep(-soft, soft, d) } else { (0.5 - d).clamp(0.0, 1.0) };
            if cov > 0.0 {
                blend(px, x, y, color(fx, fy), cov);
            }
        }
    }
}

/// The colour at (x, y) of a gradient across `area` along `angle` degrees,
/// as CSS's `linear-gradient`: 180 runs downwards, 90 to the right.
pub fn gradient_at(x: f32, y: f32, (ax, ay, aw, ah): Rect, angle: f32, from: Rgba, to: Rgba) -> Rgba {
    let (s, c) = angle.to_radians().sin_cos();
    let (dx, dy) = (s, -c);
    let length = (aw * s).abs() + (ah * c).abs();
    let t = ((x - ax - aw / 2.0) * dx + (y - ay - ah / 2.0) * dy) / length.max(1.0) + 0.5;
    from.mix(to, t)
}

/// A rounded box filling a `w`×`h` picture, shaded along `angle` from
/// `from` to `to`.
pub fn gradient_box(w: u32, h: u32, radius: f32, from: Rgba, to: Rgba, angle: f32) -> Pixels {
    let mut px = blank(w, h);
    let area = (0.0, 0.0, w as f32, h as f32);
    paint(&mut px, area, |x, y| round_box(x, y, area, radius), |x, y| gradient_at(x, y, area, angle, from, to), 0.0);
    px
}

/// A white rounded box filling the picture, for drawing tinted.
pub fn round(w: u32, h: u32, radius: f32) -> Pixels {
    gradient_box(w, h, radius, WHITE, WHITE, 180.0)
}

/// How far a shadow blurred by `blur` reaches past its box.
pub fn shadow_pad(blur: f32) -> u32 {
    (blur * 0.75).ceil() as u32 + 1
}

/// A soft black rounded box `w`×`h`, blurred by `blur` pixels as CSS's
/// `box-shadow` blur, in a picture `shadow_pad(blur)` larger on each side.
pub fn shadow(w: u32, h: u32, radius: f32, blur: f32) -> Pixels {
    let pad = shadow_pad(blur);
    let mut px = blank(w + 2 * pad, h + 2 * pad);
    let area = (pad as f32, pad as f32, w as f32, h as f32);
    let all = (0.0, 0.0, px.width as f32, px.height as f32);
    paint(&mut px, all, |x, y| round_box(x, y, area, radius), |_, _| BLACK, (blur * 0.75).max(1.01));
    px
}

/// Draws `image` over `area` of `dst`, scaled to cover it and cut to a
/// rounded box.
pub fn image_into(dst: &mut Pixels, image: &Pixels, area: Rect, radius: f32) {
    let (x, y, w, h) = area;
    let (iw, ih) = (image.width as f32, image.height as f32);
    let k = (iw / w).min(ih / h);
    let (ox, oy) = ((iw - w * k) / 2.0, (ih - h * k) / 2.0);
    paint(
        dst,
        area,
        |px, py| round_box(px, py, area, radius),
        |px, py| sample(image, ox + (px - x) * k, oy + (py - y) * k),
        0.0,
    );
}

/// Cuts `px` in place to a rounded box of radius `radius`, blending any
/// partially-transparent pixels over opaque background `bg` and touching only
/// the four corner squares.
pub fn clip_rounded_in_place(px: &mut Pixels, radius: f32, bg: [u8; 3]) {
    let (w, h) = (px.width, px.height);
    if w == 0 || h == 0 {
        return;
    }
    // Composite any transparent source pixels over `bg` first only when needed.
    for p in px.rgba.as_chunks_mut::<4>().0 {
        let a = p[3] as u32;
        if a < 255 {
            let inv = 255 - a;
            p[0] = ((p[0] as u32 * a + bg[0] as u32 * inv + 127) / 255) as u8;
            p[1] = ((p[1] as u32 * a + bg[1] as u32 * inv + 127) / 255) as u8;
            p[2] = ((p[2] as u32 * a + bg[2] as u32 * inv + 127) / 255) as u8;
            p[3] = 255;
        }
    }
    let r = radius.min(w as f32 * 0.5).min(h as f32 * 0.5).max(0.0);
    let rc = (r.ceil() as u32 + 1).min(w).min(h);
    if rc == 0 {
        return;
    }
    let area = (0.0, 0.0, w as f32, h as f32);
    let corners = [(0..rc, 0..rc), (w - rc..w, 0..rc), (0..rc, h - rc..h), (w - rc..w, h - rc..h)];
    for (xs, ys) in corners {
        for y in ys {
            let fy = y as f32 + 0.5;
            for x in xs.clone() {
                let fx = x as f32 + 0.5;
                let d = round_box(fx, fy, area, r);
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov < 1.0 {
                    let i = (y as usize * w as usize + x as usize) * 4;
                    px.rgba[i + 3] = (cov * 255.0).round() as u8;
                }
            }
        }
    }
}

/// (px, py) turned `angle` degrees anticlockwise about the middle of `area`,
/// to test against the box before it was turned clockwise.
fn unturn(px: f32, py: f32, (x, y, w, h): Rect, angle: f32) -> (f32, f32) {
    let (s, c) = angle.to_radians().sin_cos();
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let (dx, dy) = (px - cx, py - cy);
    (cx + dx * c + dy * s, cy - dx * s + dy * c)
}

/// The box around `area` turned `angle` degrees, grown by `grow`.
fn turned_bounds((x, y, w, h): Rect, angle: f32, grow: f32) -> Rect {
    let (s, c) = angle.to_radians().sin_cos();
    let (hw, hh) = ((w * c.abs() + h * s.abs()) / 2.0 + grow, (w * s.abs() + h * c.abs()) / 2.0 + grow);
    (x + w / 2.0 - hw, y + h / 2.0 - hh, 2.0 * hw, 2.0 * hh)
}

/// A soft shadow of `area` turned `angle` degrees clockwise, dropped `drop`
/// pixels and blurred by `blur`, at opacity `a`.
pub fn turned_shadow(px: &mut Pixels, area: Rect, radius: f32, angle: f32, blur: f32, drop: f32, a: f32) {
    let moved = (area.0, area.1 + drop, area.2, area.3);
    let bounds = turned_bounds(moved, angle, blur * 0.75 + 1.0);
    paint(
        px,
        bounds,
        |x, y| {
            let (ux, uy) = unturn(x, y, moved, angle);
            round_box(ux, uy, moved, radius)
        },
        |_, _| BLACK.with_alpha(a),
        (blur * 0.75).max(1.01),
    );
}

/// `image` stretched over `area` turned `angle` degrees clockwise, with
/// rounded corners and a white border `border` wide.
pub fn turned_image(px: &mut Pixels, image: &Pixels, area: Rect, radius: f32, angle: f32, border: f32) {
    let (x, y, w, h) = area;
    let inner = (x + border, y + border, w - 2.0 * border, h - 2.0 * border);
    let (kx, ky) = (image.width as f32 / inner.2, image.height as f32 / inner.3);
    paint(
        px,
        turned_bounds(area, angle, 1.0),
        |px, py| {
            let (ux, uy) = unturn(px, py, area, angle);
            round_box(ux, uy, area, radius)
        },
        |px, py| {
            let (ux, uy) = unturn(px, py, area, angle);
            let d = round_box(ux, uy, inner, (radius - border).max(0.0));
            let picture = sample(image, (ux - inner.0) * kx, (uy - inner.1) * ky);
            // Smooth the picture's edge into the border.
            picture.mix(WHITE, (d + 0.5).clamp(0.0, 1.0))
        },
        0.0,
    );
}

/// Fit the entire printed cover in the card. Keep the publisher's colours,
/// proportions and corner text; any narrow margins are transparent.
pub fn book_jacket(image: &Pixels, w: u32, h: u32) -> Pixels {
    let mut dst = blank(w, h);
    let scale = (w as f32 / image.width as f32).min(h as f32 / image.height as f32);
    let (dw, dh) = (image.width as f32 * scale, image.height as f32 * scale);
    image_into(&mut dst, image, ((w as f32 - dw) / 2.0, (h as f32 - dh) / 2.0, dw, dh), 0.0);
    dst
}

/// A cover: `image` stretched to `w`×`h` with rounded corners, its plain
/// background (the pixels close to `key`) shaded along `angle` from `from`
/// to `to`.
pub fn cover(image: &Pixels, w: u32, h: u32, radius: f32, key: Rgba, (from, to, angle): (Rgba, Rgba, f32)) -> Pixels {
    let mut px = blank(w, h);
    let area = (0.0, 0.0, w as f32, h as f32);
    let (kx, ky) = (image.width as f32 / w as f32, image.height as f32 / h as f32);
    paint(
        &mut px,
        area,
        |x, y| round_box(x, y, area, radius),
        |x, y| {
            let c = sample(image, x * kx, y * ky);
            let plain = 1.0 - smoothstep(0.05, 0.14, c.distance(key));
            if plain <= 0.0 {
                return c;
            }
            let g = gradient_at(x, y, area, angle, from, to);
            c.mix(Rgba(g.0, g.1, g.2, c.3), plain)
        },
        0.0,
    );
    px
}

/// Lays `src` over `dst` with its top left at (x, y).
pub fn over(dst: &mut Pixels, src: &Pixels, x: i64, y: i64) {
    for sy in 0..src.height {
        for sx in 0..src.width {
            let (dx, dy) = (x + sx as i64, y + sy as i64);
            if dx >= 0 && dy >= 0 && (dx as u32) < dst.width && (dy as u32) < dst.height {
                blend(dst, dx as u32, dy as u32, get(src, sx, sy), 1.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_are_smooth_and_clear_outside() {
        let px = round(40, 30, 10.0);
        assert_eq!(get(&px, 20, 15), WHITE);
        assert_eq!(get(&px, 0, 0).3, 0.0);
        let edge = get(&px, 0, 15).3;
        assert!(edge > 0.3 && edge <= 1.0, "{edge}");
        let corner = get(&px, 3, 2).3;
        assert!(corner > 0.0 && corner < 1.0, "{corner}");
    }

    #[test]
    fn gradients_run_like_css() {
        let area = (0.0, 0.0, 100.0, 100.0);
        let (a, b) = (BLACK, WHITE);
        // 180 degrees: top to bottom.
        assert!(gradient_at(50.0, 0.0, area, 180.0, a, b).0 < 0.01);
        assert!(gradient_at(50.0, 100.0, area, 180.0, a, b).0 > 0.99);
        // 90 degrees: left to right.
        assert!(gradient_at(0.0, 50.0, area, 90.0, a, b).0 < 0.01);
        // 160 degrees: the top left is lightest when going from light.
        let tl = gradient_at(0.0, 0.0, area, 160.0, b, a).0;
        let br = gradient_at(100.0, 100.0, area, 160.0, b, a).0;
        assert!(tl > 0.95 && br < 0.05, "{tl} {br}");
    }

    #[test]
    fn shadows_fade_out_past_the_box() {
        let px = shadow(40, 40, 8.0, 20.0);
        let pad = shadow_pad(20.0);
        assert_eq!(px.width, 40 + 2 * pad);
        let middle = get(&px, px.width / 2, px.height / 2).3;
        assert!(middle > 0.9, "{middle}");
        assert!(get(&px, 0, 0).3 < 0.02);
    }

    #[test]
    fn printed_cover_keeps_its_colours_and_aspect_ratio() {
        let ink = Rgba::hex(0x990000);
        let image = gradient_box(10, 20, 0.0, ink, ink, 180.0);
        let jacket = book_jacket(&image, 20, 20);
        assert_eq!(get(&jacket, 0, 10).3, 0.0);
        assert_eq!(get(&jacket, 5, 0), ink);
        assert_eq!(get(&jacket, 14, 19), ink);
    }

    #[test]
    fn covers_reshade_only_their_background() {
        let key = Rgba::hex(0x7b4dff);
        let mut image = blank(30, 40);
        for y in 0..40 {
            for x in 0..30 {
                let c = if (10..20).contains(&x) && (10..30).contains(&y) { WHITE } else { key };
                put(&mut image, x, y, c);
            }
        }
        let shade = (key.mix(WHITE, 0.5), key, 180.0);
        let px = cover(&image, 30, 40, 6.0, key, shade);
        // The background near the top turns lighter; the picture stays.
        let top = get(&px, 15, 2);
        assert!(top.0 > key.0 + 0.1, "{top:?}");
        assert_eq!(get(&px, 15, 20), WHITE);
        assert_eq!(get(&px, 0, 0).3, 0.0);
    }

    #[test]
    fn pictures_fill_their_box() {
        let mut image = blank(10, 10);
        for y in 0..10 {
            for x in 0..10 {
                put(&mut image, x, y, Rgba::hex(0x336699));
            }
        }
        let mut dst = blank(50, 50);
        image_into(&mut dst, &image, (10.0, 10.0, 30.0, 20.0), 4.0);
        assert_eq!(get(&dst, 25, 20), Rgba::hex(0x336699));
        assert_eq!(get(&dst, 5, 5).3, 0.0);
    }
}
