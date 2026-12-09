//! Placement and spring motion shared by the start tiles and the textbook shelf.

use super::canvas::{Canvas, Target};

/// How far away the carousel is seen from, for its perspective.
const DISTANCE: f32 = 900.0;
/// A card 0, 1, 2, 3 and 4 places from the front: how far aside it is, its
/// scale, how far it is turned and how much it shows.
const PLACES: [(f32, f32, f32, f32); 5] = [
    (0.0, 1.0, 0.0, 1.0),
    (150.0, 0.72, 38.0, 0.8),
    (250.0, 0.72, 38.0, 0.8),
    (345.0, 0.68, 40.0, 0.65),
    (435.0, 0.68, 40.0, 0.0),
];
/// A value pulled toward `target` by a damped spring.
struct Spring {
    value: f32,
    velocity: f32,
    target: f32,
    stiffness: f32,
    damping: f32,
}

impl Spring {
    fn new(value: f32, stiffness: f32, damping: f32) -> Spring {
        Spring { value, velocity: 0.0, target: value, stiffness, damping }
    }

    fn step(&mut self, dt: f32) {
        for _ in 0..4 {
            let h = dt / 4.0;
            self.velocity += (self.stiffness * (self.target - self.value) - self.damping * self.velocity) * h;
            self.value += self.velocity * h;
        }
        if (self.value - self.target).abs() < 1e-3 && self.velocity.abs() < 1e-2 {
            self.value = self.target;
            self.velocity = 0.0;
        }
    }
}

/// Where a card `d` places from the front is drawn: its offset from the
/// middle, scale, turn in degrees and opacity.
fn place(d: f32, reach: f32) -> (f32, f32, f32, f32) {
    let max_idx = if reach > 3.2 { 3usize } else { 2usize };
    let a = d.abs().min((max_idx + 1) as f32);
    let i = (a.floor() as usize).min(max_idx);
    let f = a - i as f32;
    let p = PLACES[i];
    let q = if i == max_idx { (PLACES[i + 1].0, PLACES[i + 1].1, PLACES[i + 1].2, 0.0) } else { PLACES[i + 1] };
    let l = |a: f32, b: f32| a + (b - a) * f;
    let side = if d < 0.0 { -1.0 } else { 1.0 };
    (l(p.0, q.0) * side, l(p.1, q.1), -l(p.2, q.2) * side, l(p.3, q.3))
}

fn ease_out_back(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.4 * t * t * t + 1.4 * t * t
}

pub(super) struct Shelf {
    pub focus: usize,
    pos: Spring,
    swing: Spring,
    age: f32,
    /// Visible item indices and signed distances, back to front.
    pub visible: Vec<(usize, f32)>,
}

impl Shelf {
    pub fn new(focus: usize) -> Shelf {
        Shelf {
            focus,
            pos: Spring::new(focus as f32, 260.0, 24.0),
            swing: Spring::new(0.0, 180.0, 11.0),
            age: 0.0,
            visible: Vec::new(),
        }
    }

    pub fn update(&mut self, count: usize, dt: f32) {
        self.focus = self.focus.min(count.saturating_sub(1));
        self.pos.target = self.focus as f32;
        self.pos.step(dt);
        self.swing.step(dt);
        self.age += dt;
    }

    pub fn step(&mut self, by: i64, count: usize) {
        if count < 2 {
            return;
        }
        let to = (self.focus as i64 + by).clamp(0, count as i64 - 1) as usize;
        if to == self.focus {
            self.swing.velocity -= by as f32 * 160.0;
        } else {
            self.swing.velocity -= by as f32 * 220.0;
            self.focus = to;
            self.pos.target = to as f32;
        }
    }

    /// Puts `focus` in front at once, without turning, as when a tile
    /// appears before the chosen one.
    pub fn jump(&mut self, focus: usize) {
        self.focus = focus;
        self.pos.value = focus as f32;
        self.pos.target = focus as f32;
        self.pos.velocity = 0.0;
    }

    pub fn resume(&mut self) {
        self.age = 1.0;
    }

    pub fn prepare(&mut self, count: usize, view_w: f32) {
        let reach = if view_w >= 780.0 { 3.95 } else { 2.95 };
        self.visible.clear();
        self.visible.extend((0..count).map(|i| (i, i as f32 - self.pos.value)).filter(|(_, d)| d.abs() < reach));
        self.visible.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
    }

    pub fn draw(&self, c: &Canvas, face: &Target, d: f32, (cx, cy): (f32, f32), (w, h): (f32, f32), spacing: f32) {
        let reach = if c.view_w() >= 780.0 { 3.95 } else { 2.95 };
        let (dx, scale, turn, alpha) = place(d, reach);
        let near = (1.0 - d.abs()).max(0.0);
        let scale = scale * (0.86 + 0.14 * ease_out_back(self.age / 0.4));
        let fade = 1.0 - (1.0 - (self.age / 0.25).clamp(0.0, 1.0)).powi(3);
        c.turned(
            face,
            cx + dx * spacing,
            cy,
            w * scale,
            h * scale,
            turn + self.swing.value * near,
            alpha * fade,
            DISTANCE,
        );
    }
}
