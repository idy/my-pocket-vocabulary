//! Browsing the textbooks: the levels above books as a carousel of cards,
//! a textbook's books and a book's units as lists. Opening a level with one
//! choice skips it. A book's list starts with "Download the whole book";
//! units not downloaded are dimmed with a cloud and their size, and a
//! Chinese book's lessons sit under their textbook unit.

use super::app::{Ctx, Nav, Screen};
use super::canvas::{self as cv, alpha, Canvas, Target};
use super::input::Button;
use super::start::Start;
use super::text::Face;
use super::unit::UnitPage;
use super::widgets;
use raylib_sys::Color;
use std::collections::HashMap;
use wordbook::i18n::{fill, size, t};
use wordbook::tree::{self, here, unit_name, Here, Node};

const TOP: f32 = 58.0;
const ROW: f32 = 56.0;
const HEAD: f32 = 30.0;
const LIST_BOTTOM: f32 = widgets::HINT_Y;
/// The list beside the cover: its left edge, width and where text starts.
const LIST_X: f32 = 200.0;
const LIST_W: f32 = 422.0;
const TEXT_X: f32 = 216.0;

/// A card in the carousel, 3:4 like the covers, and the middle of the one
/// in front.
const CARD_W: f32 = 198.0;
const CARD_H: f32 = 264.0;
const CARD_R: f32 = 26.0;
const CARD_X: f32 = 320.0;
const CARD_Y: f32 = 206.0;
/// Room around a card in its picture for its shadow.
const FACE_PAD: f32 = 44.0;
/// How far away the carousel is seen from, for its perspective.
const DISTANCE: f32 = 900.0;
/// A card 0, 1, 2 and 3 places from the front: how far aside it is, its
/// scale, how far it is turned and how much it shows.
const PLACES: [(f32, f32, f32, f32); 4] =
    [(0.0, 1.0, 0.0, 1.0), (150.0, 0.72, 38.0, 0.8), (250.0, 0.72, 38.0, 0.8), (330.0, 0.72, 38.0, 0.0)];
/// The shading of a card: lighter at the top left.
const SHADE: (f32, f32) = (0.18, 155.0);

fn color_of(node: &Node, ctx: &Ctx) -> Color {
    let mut path = node.path.as_str();
    loop {
        if let Some(color) = tree::find(&ctx.tree, path).and_then(|n| cv::parse(n.info.color.as_deref())) {
            return color;
        }
        match path.rsplit_once('/') {
            Some((up, _)) => path = up,
            None => return cv::PURPLE,
        }
    }
}

/// The node whose cover and title a card shows: the node itself when it
/// has a cover or textbooks below it, else the nearest one above with a
/// cover (a book shows its textbook).
fn face_node<'a>(ctx: &'a Ctx, node: &'a Node) -> &'a Node {
    if node.cover.is_some() || !covers_below(node).is_empty() {
        return node;
    }
    let mut path = node.path.as_str();
    while let Some((up, _)) = path.rsplit_once('/') {
        if let Some(n) = tree::find(&ctx.tree, up).filter(|n| n.cover.is_some()) {
            return n;
        }
        path = up;
    }
    node
}

/// The covers of the textbooks under a node without its own, up to three.
fn covers_below(node: &Node) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for child in &node.children {
        if let Some(cover) = child.cover.clone().or_else(|| covers_below(child).into_iter().next()) {
            out.push(cover);
        }
        if out.len() == 3 {
            break;
        }
    }
    out
}

/// A card for `node` filling (x, y, w, h): its cover with its title in the
/// band at the top, or, for a series, its textbooks' covers fanned out on
/// its colour under its title.
pub fn card(ctx: &mut Ctx, c: &Canvas, node: &Node, (x, y, w, h): (f32, f32, f32, f32)) {
    let shown = face_node(ctx, node).clone();
    let color = color_of(&shown, ctx);
    let k = w / 200.0;
    let (pw, ph) = (ctx.pixels(w), ctx.pixels(h));
    let stamp = |p: &std::path::Path| {
        std::fs::metadata(p).and_then(|m| m.modified()).map(|t| format!("{t:?}")).unwrap_or_default()
    };
    let below = if shown.cover.is_none() { covers_below(&shown) } else { Vec::new() };
    let key = format!(
        "card:{}:{pw}x{ph}:{:02x}{:02x}{:02x}:{}:{}",
        shown.path,
        color.r,
        color.g,
        color.b,
        shown.cover.as_deref().map(stamp).unwrap_or_default(),
        below.iter().map(|p| stamp(p)).collect::<String>()
    );
    let tex = ctx.made(key, |ctx| face(ctx, &shown, color, (pw, ph), &below));
    c.texture(&tex, x, y, w, h, cv::WHITE);
    let title = shown.title();
    let shadow = alpha(cv::BLACK, 0.12);
    if shown.cover.is_some() {
        // The cover leaves a band 62/400 of its height for the title.
        let band = h * 62.0 / 400.0;
        let size = widgets::fit_size(&ctx.text, Face::Title, &title, 24.0 * k, 13.0 * k, w - 28.0 * k);
        let title = ctx.text.fit(Face::Title, &title, size, w - 28.0 * k);
        c.text_mid(&ctx.text, Face::Title, &title, x + 14.0 * k, y + band / 2.0 + 2.0 * k, size, shadow);
        c.text_mid(&ctx.text, Face::Title, &title, x + 14.0 * k, y + band / 2.0, size, cv::WHITE);
    } else {
        let size = 26.0 * k;
        let lines = widgets::lines(&ctx.text, Face::Title, &title, size, w - 36.0 * k, 2);
        for (n, line) in lines.iter().enumerate() {
            let cy = y + 18.0 * k + size * (0.58 + 1.15 * n as f32);
            c.text_mid(&ctx.text, Face::Title, line, x + 18.0 * k, cy + 2.0 * k, size, shadow);
            c.text_mid(&ctx.text, Face::Title, line, x + 18.0 * k, cy, size, cv::WHITE);
        }
    }
}

/// The picture under a card's title, `pw`×`ph` pixels.
fn face(
    ctx: &mut Ctx,
    node: &Node,
    color: Color,
    (pw, ph): (u32, u32),
    below: &[std::path::PathBuf],
) -> wordbook::images::Pixels {
    use wordbook::art;
    let k = pw as f32 / 200.0;
    let radius = CARD_R * k;
    let to = cv::art(color);
    let from = to.mix(art::WHITE, SHADE.0);
    if let Some(image) = node.cover.as_deref().and_then(|p| wordbook::images::load(p, (pw, ph)).ok()) {
        return art::cover(&image, pw, ph, radius, to, (from, to, SHADE.1));
    }
    let mut px = art::gradient_box(pw, ph, radius, from, to, SHADE.1);
    // The textbooks' covers, fanned out at the bottom, the first in front.
    let (tw, th) = (92.0 * k, 123.0 * k);
    let (cx, bottom) = (pw as f32 / 2.0, ph as f32 - 20.0 * k);
    let fan: &[(f32, f32)] = match below.len() {
        1 => &[(0.0, 0.0)],
        2 => &[(-26.0, -7.0), (26.0, 7.0)],
        _ => &[(-36.0, -10.0), (36.0, 10.0), (0.0, 0.0)],
    };
    let order: Vec<usize> = match below.len() {
        3 => vec![1, 2, 0],
        n => (0..n).collect(),
    };
    for (slot, i) in order.iter().enumerate().map(|(s, i)| (s, *i)) {
        let Some((dx, angle)) = fan.get(slot.min(fan.len() - 1)).copied() else { continue };
        let Ok(image) = wordbook::images::load(&below[i], ((tw * 2.0) as u32, (th * 2.0) as u32)) else { continue };
        let lift = if dx == 0.0 { 0.0 } else { 6.0 * k };
        let area = (cx + dx * k - tw / 2.0, bottom - th + lift, tw, th);
        art::turned_shadow(&mut px, area, 10.0 * k, angle, 8.0 * k, 4.0 * k, 0.28);
        art::turned_image(&mut px, &image, area, 10.0 * k, angle, 3.0 * k);
    }
    let _ = ctx;
    px
}

fn parent_title(ctx: &Ctx, path: &str) -> String {
    path.rsplit_once('/').and_then(|(p, _)| tree::find(&ctx.tree, p)).map(Node::title).unwrap_or_default()
}

/// The screen a node opens to, past levels with one choice.
pub fn open(ctx: &Ctx, path: &str) -> Option<Box<dyn Screen>> {
    let node = tree::find(&ctx.tree, path)?.opened();
    Some(screen_for(node))
}

fn screen_for(node: &Node) -> Box<dyn Screen> {
    if node.is_book() {
        Box::new(UnitList::new(&node.path, None))
    } else if node.children.iter().all(Node::is_book) {
        Box::new(BookList::new(&node.path, None))
    } else {
        Box::new(Carousel::new(&node.path, None))
    }
}

/// The screens from a language down to the unit list holding `unit_path`,
/// each chosen on the way, for B to walk back up.
pub fn stack_to(ctx: &Ctx, unit_path: &str) -> Vec<Box<dyn Screen>> {
    let mut screens: Vec<Box<dyn Screen>> = Vec::new();
    let Some((book_path, dir)) = unit_path.rsplit_once('/') else { return screens };
    let Some(top) = ctx.tree.iter().find(|n| book_path == n.path || book_path.starts_with(&format!("{}/", n.path)))
    else {
        return screens;
    };
    let mut node = top.opened();
    loop {
        if node.is_book() {
            screens.push(Box::new(UnitList::new(&node.path, Some(dir))));
            return screens;
        }
        let Some((k, child)) = node
            .children
            .iter()
            .enumerate()
            .find(|(_, c)| book_path == c.path || book_path.starts_with(&format!("{}/", c.path)))
        else {
            return screens;
        };
        if node.children.iter().all(Node::is_book) {
            screens.push(Box::new(BookList::new(&node.path, Some(k))));
        } else {
            screens.push(Box::new(Carousel::new(&node.path, Some(k))));
        }
        node = child.opened();
    }
}

fn crumb_title(ctx: &Ctx, c: &Canvas, crumb: &str, title: &str) {
    let mut x = 24.0;
    if !crumb.is_empty() {
        let s = format!("{crumb} ›");
        x += c.text_mid(&ctx.text, Face::Bold, &s, x, 29.0, 16.0, cv::MUTED) + 10.0;
    }
    let title = ctx.text.fit(Face::Title, title, 23.0, 560.0 - x);
    c.text_mid(&ctx.text, Face::Title, &title, x, 29.0, 23.0, cv::INK);
}

/// What a card or row says about what is under a node.
fn below(node: &Node) -> String {
    let opened = node.opened();
    if opened.is_book() {
        return fill("n_units", &[&opened.info.episodes.len()]);
    }
    if node.children.iter().all(Node::is_book) {
        return fill("n_books", &[&node.children.len()]);
    }
    fill("n_textbooks", &[&node.children.len()])
}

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
fn place(d: f32) -> (f32, f32, f32, f32) {
    let a = d.abs().min(3.0);
    let i = (a.floor() as usize).min(2);
    let f = a - i as f32;
    let (p, q) = (PLACES[i], PLACES[i + 1]);
    let l = |a: f32, b: f32| a + (b - a) * f;
    let side = if d < 0.0 { -1.0 } else { 1.0 };
    (l(p.0, q.0) * side, l(p.1, q.1), -l(p.2, q.2) * side, l(p.3, q.3))
}

fn ease_out_back(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.4 * t * t * t + 1.4 * t * t
}

/// The levels above the books as cards in a row that turns in 3D, as My
/// Pocket Library's shelf: the chosen card faces the front in the middle,
/// the others stand turned aside, smaller and fainter.
pub struct Carousel {
    path: String,
    focus: usize,
    pos: Spring,
    swing: Spring,
    age: f32,
    /// The cards drawn this frame, far ones first, and how far each is
    /// from the front; each is painted into its face.
    shown: Vec<(usize, f32)>,
    faces: Vec<Target>,
}

impl Carousel {
    pub fn new(path: &str, focus: Option<usize>) -> Carousel {
        let f = focus.unwrap_or(0);
        Carousel {
            path: path.to_string(),
            focus: f,
            pos: Spring::new(f as f32, 260.0, 24.0),
            swing: Spring::new(0.0, 180.0, 11.0),
            age: 0.0,
            shown: Vec::new(),
            faces: Vec::new(),
        }
    }

    fn step(&mut self, by: i64, n: usize) {
        let to = (self.focus as i64 + by).clamp(0, n as i64 - 1) as usize;
        if to == self.focus {
            self.swing.velocity -= by as f32 * 160.0;
            return;
        }
        self.swing.velocity -= by as f32 * 220.0;
        self.focus = to;
        self.pos.target = to as f32;
    }
}

impl Screen for Carousel {
    fn update(&mut self, ctx: &mut Ctx) -> Nav {
        let Some(node) = tree::find(&ctx.tree, &self.path) else { return Nav::Pop };
        let n = node.children.len();
        self.focus = self.focus.min(n.saturating_sub(1));
        self.pos.target = self.focus as f32;
        self.pos.step(ctx.dt);
        self.swing.step(ctx.dt);
        self.age += ctx.dt;
        let i = &ctx.input;
        if i.pressed(Button::B) {
            return Nav::Pop;
        }
        if n == 0 {
            return Nav::Stay;
        }
        if i.pressed(Button::Left) {
            self.step(-1, n);
        } else if i.pressed(Button::Right) {
            self.step(1, n);
        } else if i.pressed(Button::A) {
            return Nav::Push(screen_for(node.children[self.focus].opened()));
        }
        Nav::Stay
    }

    fn resume(&mut self, _ctx: &mut Ctx) {
        self.age = 1.0;
    }

    fn prepare(&mut self, ctx: &mut Ctx) {
        let Some(node) = tree::find(&ctx.tree, &self.path).cloned() else { return };
        let p = self.pos.value;
        self.shown = (0..node.children.len()).map(|i| (i, i as f32 - p)).filter(|(_, d)| d.abs() < 2.95).collect();
        self.shown.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
        let (w, h) = (ctx.pixels(CARD_W + 2.0 * FACE_PAD), ctx.pixels(CARD_H + 2.0 * FACE_PAD));
        let tc = Canvas::for_target(ctx.px);
        for (k, &(i, _)) in self.shown.iter().enumerate() {
            if self.faces.get(k).is_none_or(|f| f.size() != (w, h)) {
                let face = Target::new(w, h);
                if k < self.faces.len() {
                    self.faces[k] = face;
                } else {
                    self.faces.push(face);
                }
            }
            let child = &node.children[i];
            self.faces[k].paint(|| {
                let at = (FACE_PAD, FACE_PAD, CARD_W, CARD_H);
                widgets::soft_shadow(ctx, &tc, at, CARD_R, 14.0, 30.0, alpha(cv::rgb(0x1f1b2e), 0.22));
                card(ctx, &tc, child, at);
            });
        }
    }

    fn draw(&mut self, ctx: &mut Ctx, c: &Canvas) {
        let Some(node) = tree::find(&ctx.tree, &self.path).cloned() else { return };
        crumb_title(ctx, c, &parent_title(ctx, &self.path), &node.title());
        let n = node.children.len();
        if n == 0 {
            return;
        }
        let count = format!("{} / {}", self.focus + 1, n);
        c.text_right(&ctx.text, Face::Bold, &count, 616.0, 29.0, 16.0, cv::MUTED);
        let appear = ease_out_back(self.age / 0.4);
        let fade = 1.0 - (1.0 - (self.age / 0.25).clamp(0.0, 1.0)).powi(3);
        for (k, &(_, d)) in self.shown.iter().enumerate() {
            let Some(face) = self.faces.get(k) else { continue };
            let (dx, scale, turn, a) = place(d);
            let near = (1.0 - d.abs()).max(0.0);
            let s = scale * (0.86 + 0.14 * appear);
            let (w, h) = ((CARD_W + 2.0 * FACE_PAD) * s, (CARD_H + 2.0 * FACE_PAD) * s);
            c.turned(face, CARD_X + dx, CARD_Y, w, h, turn + self.swing.value * near, a * fade, DISTANCE);
        }
        let child = &node.children[self.focus];
        let name = ctx.text.fit(Face::Title, &child.title(), 30.0, 600.0);
        c.text_center(&ctx.text, Face::Title, &name, cv::W / 2.0, 373.0, 30.0, cv::INK);
        c.text_center(&ctx.text, Face::Bold, &below(child), cv::W / 2.0, 409.0, 17.0, cv::MUTED);
        widgets::hints(ctx, c, &[("A", t("open")), ("←→", t("choose")), ("B", t("back"))], false);
    }
}

/// A list beside a cover, scrolled to keep the chosen row in view.
struct Rows {
    focus: usize,
    scroll: f32,
}

enum Row {
    Head(String),
    Item(usize),
}

impl Rows {
    fn keys(&mut self, ctx: &Ctx, n: usize) {
        let i = &ctx.input;
        if n == 0 {
            return;
        }
        if i.pressed(Button::Up) && self.focus > 0 {
            self.focus -= 1;
        } else if i.pressed(Button::Down) && self.focus + 1 < n {
            self.focus += 1;
        } else if i.pressed(Button::L) {
            self.focus = self.focus.saturating_sub(5);
        } else if i.pressed(Button::R) {
            self.focus = (self.focus + 5).min(n - 1);
        }
        self.focus = self.focus.min(n - 1);
    }

    /// Where each row goes, and the scroll that shows the chosen one.
    fn layout(&mut self, rows: &[Row], dt: f32) -> Vec<f32> {
        let mut y = 0.0;
        let mut at = Vec::new();
        let mut focus_y = 0.0;
        for row in rows {
            at.push(y);
            match row {
                Row::Head(_) => y += HEAD,
                Row::Item(k) => {
                    if *k == self.focus {
                        focus_y = y;
                    }
                    y += ROW;
                }
            }
        }
        let view = LIST_BOTTOM - TOP - 10.0;
        let want = (focus_y + ROW / 2.0 - view / 2.0).clamp(0.0, (y - view).max(0.0));
        self.scroll += (want - self.scroll) * (dt * 14.0).min(1.0);
        at
    }
}

/// The cover beside a list, and what it holds below it.
fn side(ctx: &mut Ctx, c: &Canvas, node: &Node, sub: &str) {
    let at = (22.0, TOP + 14.0, 156.0, 208.0);
    widgets::soft_shadow(ctx, c, at, 22.0, 14.0, 30.0, alpha(cv::rgb(0x1f1b2e), 0.22));
    card(ctx, c, node, at);
    c.text_center(&ctx.text, Face::Bold, sub, 100.0, TOP + 14.0 + 208.0 + 24.0, 16.0, cv::MUTED);
}

fn row_box(ctx: &mut Ctx, c: &Canvas, y: f32, focused: bool) {
    if focused {
        widgets::round(ctx, c, LIST_X, y, LIST_W, ROW, 16.0, cv::PURPLE);
        widgets::round(ctx, c, LIST_X + 3.0, y + 3.0, LIST_W - 6.0, ROW - 6.0, 13.0, cv::SURFACE);
    }
}

fn progress_end(ctx: &Ctx, c: &Canvas, right: f32, cy: f32, progress: Option<f32>) {
    match progress {
        Some(p) => {
            let pct = format!("{}%", (p * 100.0).round());
            let x = c.text_right(&ctx.text, Face::Bold, &pct, right, cy, 15.0, cv::PURPLE_DARK);
            widgets::bar(c, x - 82.0, cy - 5.0, 72.0, 10.0, p, cv::PURPLE);
        }
        None => {
            c.text_right(&ctx.text, Face::Bold, t("waiting"), right, cy, 15.0, cv::MUTED);
        }
    }
}

fn cloud_end(ctx: &Ctx, c: &Canvas, right: f32, cy: f32, bytes: u64) {
    let x = c.text_right(&ctx.text, Face::Bold, &size(bytes), right, cy, 15.0, cv::MUTED);
    widgets::cloud(c, x - 16.0, cy, 22.0, cv::MUTED);
}

pub struct BookList {
    path: String,
    rows: Rows,
}

impl BookList {
    pub fn new(path: &str, focus: Option<usize>) -> BookList {
        BookList { path: path.to_string(), rows: Rows { focus: focus.unwrap_or(0), scroll: 0.0 } }
    }
}

impl Screen for BookList {
    fn update(&mut self, ctx: &mut Ctx) -> Nav {
        let Some(node) = tree::find(&ctx.tree, &self.path) else { return Nav::Pop };
        let n = node.children.len();
        self.rows.keys(ctx, n);
        if ctx.input.pressed(Button::B) {
            return Nav::Pop;
        }
        if ctx.input.pressed(Button::A) && n > 0 {
            return Nav::Push(screen_for(node.children[self.rows.focus].opened()));
        }
        Nav::Stay
    }

    fn draw(&mut self, ctx: &mut Ctx, c: &Canvas) {
        let Some(node) = tree::find(&ctx.tree, &self.path).cloned() else { return };
        crumb_title(ctx, c, &parent_title(ctx, &self.path), &node.title());
        side(ctx, c, &node, &below(&node));
        let rows: Vec<Row> = (0..node.children.len()).map(Row::Item).collect();
        let at = self.rows.layout(&rows, ctx.dt);
        c.clip(LIST_X - 4.0, TOP, cv::W - LIST_X + 4.0, LIST_BOTTOM - TOP);
        for (k, book) in node.children.iter().enumerate() {
            let y = TOP + 6.0 + at[k] - self.rows.scroll;
            if y + ROW < TOP || y > LIST_BOTTOM {
                continue;
            }
            row_box(ctx, c, y, k == self.rows.focus);
            let cy = y + ROW / 2.0;
            let title = ctx.text.fit(Face::Title, &book.title(), 21.0, 250.0);
            c.text_mid(&ctx.text, Face::Title, &title, TEXT_X, cy - 9.0, 21.0, cv::INK);
            c.text_mid(&ctx.text, Face::Bold, &below(book), TEXT_X, cy + 14.0, 13.0, cv::MUTED);
            let units: Vec<_> = book.info.episodes.iter().collect();
            let present = units.iter().filter(|e| here(book, e) != Here::Missing).count();
            let right = LIST_X + LIST_W - 16.0;
            if let Some(p) = ctx.status.book(&book.path) {
                progress_end(ctx, c, right, cy, p);
            } else if present == units.len() {
                let x = c.text_right(&ctx.text, Face::Bold, t("downloaded_mark"), right, cy, 15.0, cv::GREEN_DARK);
                widgets::check(c, x - 14.0, cy, 20.0, cv::GREEN);
            } else if present > 0 {
                let s = format!("{present} / {}", units.len());
                let x = c.text_right(&ctx.text, Face::Bold, &s, right, cy, 15.0, cv::MUTED);
                widgets::cloud(c, x - 16.0, cy, 22.0, cv::MUTED);
            } else {
                cloud_end(ctx, c, right, cy, units.iter().map(|e| e.size()).sum());
            }
        }
        c.unclip();
        widgets::hints(ctx, c, &[("A", t("open")), ("↑↓", t("choose")), ("B", t("back"))], false);
    }
}

pub struct UnitList {
    path: String,
    rows: Rows,
    /// Sense IDs of each downloaded unit, read once a download has finished.
    senses: HashMap<String, Vec<String>>,
    read_at: Option<u64>,
    /// The unit to choose once the list is first shown.
    focus_unit: Option<String>,
}

impl UnitList {
    pub fn new(path: &str, focus_unit: Option<&str>) -> UnitList {
        UnitList {
            path: path.to_string(),
            rows: Rows { focus: 0, scroll: 0.0 },
            senses: HashMap::new(),
            read_at: None,
            focus_unit: focus_unit.map(str::to_string),
        }
    }

    fn read(&mut self, ctx: &mut Ctx) {
        self.read_at = Some(ctx.status.finished);
        self.senses.clear();
        let Some(book) = tree::find(&ctx.tree, &self.path).cloned() else { return };
        for e in &book.info.episodes {
            if here(&book, e) != Here::Missing {
                if let Some(lesson) = ctx.lesson(&book, &e.dir) {
                    self.senses.insert(e.dir.clone(), lesson.words.iter().map(|w| w.id.clone()).collect());
                }
            }
        }
    }

    /// Items: the whole-book download when anything is missing, then units.
    fn items(book: &Node) -> (bool, usize) {
        let missing = book.info.episodes.iter().any(|e| here(book, e) == Here::Missing);
        (missing, book.info.episodes.len() + usize::from(missing))
    }
}

impl Screen for UnitList {
    fn update(&mut self, ctx: &mut Ctx) -> Nav {
        if self.read_at != Some(ctx.status.finished) {
            self.read(ctx);
        }
        let Some(book) = tree::find(&ctx.tree, &self.path).cloned() else { return Nav::Pop };
        let (whole, n) = Self::items(&book);
        if let Some(unit) = self.focus_unit.take() {
            if let Some(k) = book.info.episodes.iter().position(|e| e.dir == unit) {
                self.rows.focus = k + usize::from(whole);
            }
        }
        self.rows.keys(ctx, n);
        if ctx.input.pressed(Button::B) {
            return Nav::Pop;
        }
        if !ctx.input.pressed(Button::A) || n == 0 {
            return Nav::Stay;
        }
        if whole && self.rows.focus == 0 {
            ctx.download_book(&self.path);
            return Nav::Stay;
        }
        let episode = &book.info.episodes[self.rows.focus - usize::from(whole)];
        if here(&book, episode) == Here::Missing {
            ctx.download_unit(&self.path, &episode.dir);
            return Nav::Stay;
        }
        let unit = format!("{}/{}", self.path, episode.dir);
        ctx.settings.unit = Some(unit.clone());
        ctx.save_settings();
        Nav::Reset(vec![Box::new(Start::new(ctx)), Box::new(UnitPage::new(ctx, &unit))])
    }

    fn resume(&mut self, ctx: &mut Ctx) {
        self.read(ctx);
    }

    fn draw(&mut self, ctx: &mut Ctx, c: &Canvas) {
        let Some(book) = tree::find(&ctx.tree, &self.path).cloned() else { return };
        let textbook = parent_title(ctx, &self.path);
        crumb_title(ctx, c, &textbook, &book.title());
        let grouped = book.info.episodes.iter().any(|e| !e.group.is_empty());
        let count = book.info.episodes.len();
        side(ctx, c, &book, &fill(if grouped { "n_lessons" } else { "n_units" }, &[&count]));
        let (whole, _) = Self::items(&book);
        let mut rows: Vec<Row> = Vec::new();
        if whole {
            rows.push(Row::Item(0));
        }
        let mut group = "";
        for (k, e) in book.info.episodes.iter().enumerate() {
            if !e.group.is_empty() && e.group != group {
                group = &e.group;
                rows.push(Row::Head(e.group.clone()));
            }
            rows.push(Row::Item(k + usize::from(whole)));
        }
        let at = self.rows.layout(&rows, ctx.dt);
        let current = ctx.settings.unit.clone();
        let right = LIST_X + LIST_W - 16.0;
        c.clip(LIST_X - 4.0, TOP, cv::W - LIST_X + 4.0, LIST_BOTTOM - TOP);
        for (r, row) in rows.iter().enumerate() {
            let y = TOP + 6.0 + at[r] - self.rows.scroll;
            let h = if matches!(row, Row::Head(_)) { HEAD } else { ROW };
            if y + h < TOP || y > LIST_BOTTOM {
                continue;
            }
            let item = match row {
                Row::Head(name) => {
                    c.text_mid(&ctx.text, Face::Bold, name, TEXT_X, y + 20.0, 14.0, cv::PURPLE_DARK);
                    continue;
                }
                Row::Item(item) => *item,
            };
            row_box(ctx, c, y, item == self.rows.focus);
            let cy = y + ROW / 2.0;
            if whole && item == 0 {
                match ctx.status.book(&self.path) {
                    Some(p) => {
                        c.text_mid(&ctx.text, Face::Title, t("downloading"), TEXT_X, cy, 21.0, cv::PURPLE_DARK);
                        progress_end(ctx, c, right, cy, p);
                    }
                    None => {
                        widgets::cloud(c, TEXT_X + 12.0, cy, 24.0, cv::PURPLE_DARK);
                        c.text_mid(
                            &ctx.text,
                            Face::Title,
                            t("download_book"),
                            TEXT_X + 32.0,
                            cy,
                            21.0,
                            cv::PURPLE_DARK,
                        );
                        let missing: u64 = book
                            .info
                            .episodes
                            .iter()
                            .filter(|e| here(&book, e) == Here::Missing)
                            .map(|e| e.size())
                            .sum();
                        c.text_right(&ctx.text, Face::Bold, &size(missing), right, cy, 15.0, cv::MUTED);
                    }
                }
                continue;
            }
            let episode = &book.info.episodes[item - usize::from(whole)];
            let state = here(&book, episode);
            let fade = if state == Here::Missing { 0.45 } else { 1.0 };
            let name = unit_name(episode);
            let noun = if grouped { "n_chars" } else { "n_words" };
            let sub = if episode.label.is_empty() { fill(noun, &[&episode.words]) } else { episode.title.clone() };
            let name = ctx.text.fit(Face::Title, name, 21.0, 240.0);
            let w = c.text_mid(&ctx.text, Face::Title, &name, TEXT_X, cy - 9.0, 21.0, alpha(cv::INK, fade));
            if current.as_deref() == Some(&format!("{}/{}", self.path, episode.dir)) {
                let tw = ctx.text.measure(Face::Bold, t("now"), 12.0) + 12.0;
                c.fill(TEXT_X + 8.0 + w, cy - 19.0, tw, 20.0, 7.0, cv::PURPLE);
                c.text_center(&ctx.text, Face::Bold, t("now"), TEXT_X + 8.0 + w + tw / 2.0, cy - 9.0, 12.0, cv::WHITE);
            }
            let sub = ctx.text.fit(Face::Bold, &sub, 13.0, 260.0);
            c.text_mid(&ctx.text, Face::Bold, &sub, TEXT_X, cy + 14.0, 13.0, alpha(cv::MUTED, fade));
            match (state, ctx.status.wanted(&self.path, &episode.dir)) {
                (Here::Missing, Some(p)) => progress_end(ctx, c, right, cy, p),
                (Here::Missing, None) => cloud_end(ctx, c, right, cy, episode.size()),
                (_, Some(_)) => {
                    c.text_right(&ctx.text, Face::Bold, t("updating"), right, cy, 15.0, cv::MUTED);
                }
                (_, None) => {
                    let ids = self.senses.get(&episode.dir).cloned().unwrap_or_default();
                    let learned = ids.iter().filter(|id| ctx.progress.learned(id)).count();
                    if learned > 0 {
                        let s = format!("{learned} / {}", ids.len());
                        let x = c.text_right(&ctx.text, Face::Bold, &s, right, cy, 15.0, cv::SOFT);
                        widgets::star(c, x - 12.0, cy, 9.0, cv::YELLOW);
                    } else {
                        c.text_right(&ctx.text, Face::Bold, &fill(noun, &[&episode.words]), right, cy, 15.0, cv::MUTED);
                    }
                }
            }
        }
        c.unclip();
        let a = if whole && self.rows.focus == 0 {
            t("download")
        } else {
            match book.info.episodes.get(self.rows.focus.wrapping_sub(usize::from(whole))) {
                Some(e) if here(&book, e) == Here::Missing => t("download"),
                _ => t("learn_unit"),
            }
        };
        widgets::hints(ctx, c, &[("A", a), ("↑↓", t("choose")), ("L R", t("page")), ("B", t("back"))], false);
    }
}
