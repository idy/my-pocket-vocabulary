//! Browsing the textbooks: the levels above books as a carousel of cards,
//! a textbook's books and a book's units as lists. Opening a level with one
//! choice skips it. A book's list starts with "Download the whole book";
//! units not downloaded are dimmed with a cloud and their size, a unit with
//! spelled words shows a small bar of its words' levels, and a Chinese
//! book's lessons sit under their textbook unit.

use super::app::{Ctx, Nav, Screen};
use super::canvas::{self as cv, alpha, Canvas, Target};
use super::input::Button;
use super::shelf::Shelf;
use super::start::Start;
use super::text::Face;
use super::unit::UnitPage;
use super::widgets;
use raylib_sys::Color;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use wordbook::i18n::{fill, size, t};
use wordbook::memory::LevelCounts;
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
/// The shading of a card: lighter at the top left.
const SHADE: (f32, f32) = (0.18, 155.0);

fn color_of(node: &Node, ctx: &Ctx) -> Color {
    let mut path = node.path.as_str();
    loop {
        if let Some(color) = tree::find(&ctx.tree, path).and_then(|n| cv::parse(n.info.extra.color.as_deref())) {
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
    if node.info.extra.book_cover.is_some() || node.cover.is_some() || !node.is_book() {
        return node;
    }
    let mut path = node.path.as_str();
    while let Some((up, _)) = path.rsplit_once('/') {
        if let Some(n) = tree::find(&ctx.tree, up).filter(|n| n.cover.is_some() || n.info.extra.book_cover.is_some()) {
            return n;
        }
        path = up;
    }
    node
}

/// The covers of the textbooks under a node without its own, up to three.
fn covers_below(ctx: &mut Ctx, node: &Node) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for child in &node.children {
        ctx.request_cover(child);
        if let Some(cover) = child.cover.clone().or_else(|| {
            if child.info.extra.book_cover.is_none() {
                covers_below(ctx, child).into_iter().next()
            } else {
                None
            }
        }) {
            out.push(cover);
        }
        if out.len() == 3 {
            break;
        }
    }
    out
}

/// Draw a card by path without cloning the node tree on cache hits.
fn card_at_path(ctx: &mut Ctx, c: &Canvas, path: &str, area: (f32, f32, f32, f32)) {
    let Some((shown_path, has_cover, has_book_cover, color, title)) = tree::find(&ctx.tree, path).map(|node| {
        let shown = face_node(ctx, node);
        (
            shown.path.clone(),
            shown.cover.is_some(),
            shown.info.extra.book_cover.is_some(),
            color_of(shown, ctx),
            shown.title(),
        )
    }) else {
        return;
    };
    if !has_cover && has_book_cover {
        if let Some(req) = tree::find(&ctx.tree, &shown_path).cloned() {
            ctx.request_cover(&req);
        }
    }
    let (x, y, w, h) = area;
    let k = w / 200.0;
    let (pw, ph) = (ctx.pixels(w), ctx.pixels(h));
    let key = format!("card:{shown_path}:{pw}x{ph}:{:02x}{:02x}{:02x}:{}", color.r, color.g, color.b, ctx.tree_rev);
    let tex = ctx.made(key, |ctx| {
        let Some(shown) = tree::find(&ctx.tree, &shown_path).cloned() else {
            return wordbook::images::Pixels { width: 1, height: 1, rgba: vec![0, 0, 0, 0] };
        };
        let below = if shown.cover.is_none() && shown.info.extra.book_cover.is_none() {
            covers_below(ctx, &shown)
        } else {
            Vec::new()
        };
        face(ctx, &shown, color, (pw, ph), &below)
    });
    c.texture(&tex, x, y, w, h, cv::WHITE);
    let shadow = alpha(cv::BLACK, 0.12);
    if has_cover && has_book_cover {
        return;
    }
    if has_cover {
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
        if node.info.extra.book_cover.is_some() {
            return art::book_jacket(&image, pw, ph);
        }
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
    let (cl, cr) = c.content_x(920.0);
    let mut x = cl + 24.0;
    if !crumb.is_empty() {
        let s = format!("{crumb} ›");
        x += c.text_mid(&ctx.text, Face::Bold, &s, x, 29.0, 16.0, cv::MUTED) + 10.0;
    }
    let title = ctx.text.fit(Face::Title, title, 23.0, (cr - 80.0 - x).max(120.0));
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

const FACE_POOL_MAX: usize = 8;

/// The levels above the books as cards in a row that turns in 3D, as My
/// Pocket Library's shelf: the chosen card faces the front in the middle,
/// the others stand turned aside, smaller and fainter.
pub struct Carousel {
    path: String,
    row: Shelf,
    /// Cached card FBOs keyed by child index, repainted only when tree, fonts
    /// or screen pixel scale change.
    faces: HashMap<usize, (u64, u64, Target)>,
    face_pool: Vec<Target>,
}

impl Carousel {
    pub fn new(path: &str, focus: Option<usize>) -> Carousel {
        Carousel {
            path: path.to_string(),
            row: Shelf::new(focus.unwrap_or(0)),
            faces: HashMap::new(),
            face_pool: Vec::new(),
        }
    }
}

impl Screen for Carousel {
    fn update(&mut self, ctx: &mut Ctx) -> Nav {
        let Some(node) = tree::find(&ctx.tree, &self.path) else { return Nav::Pop };
        let n = node.children.len();
        self.row.update(n, ctx.dt);
        let i = &ctx.input;
        if i.pressed(Button::B) {
            return Nav::Pop;
        }
        if n == 0 {
            return Nav::Stay;
        }
        if i.pressed(Button::Left) {
            self.row.step(-1, n);
        } else if i.pressed(Button::Right) {
            self.row.step(1, n);
        } else if i.pressed(Button::A) {
            return Nav::Push(screen_for(node.children[self.row.focus].opened()));
        }
        Nav::Stay
    }

    fn resume(&mut self, _ctx: &mut Ctx) {
        self.row.resume();
    }

    fn prepare(&mut self, ctx: &mut Ctx) {
        let Some(n) = tree::find(&ctx.tree, &self.path).map(|node| node.children.len()) else { return };
        let view_w = Canvas::now().view_w();
        self.row.prepare(n, view_w);
        let size = (ctx.pixels(CARD_W + 2.0 * FACE_PAD), ctx.pixels(CARD_H + 2.0 * FACE_PAD));
        let tc = Canvas::for_target(ctx.px);
        let tree_rev = ctx.tree_rev;
        let font_gen = ctx.text.generation();
        let mut kept = HashMap::with_capacity(self.faces.len());
        for (index, entry) in self.faces.drain() {
            if self.row.visible.iter().any(|(i, _)| *i == index) {
                kept.insert(index, entry);
            } else if self.face_pool.len() < FACE_POOL_MAX {
                self.face_pool.push(entry.2);
            }
        }
        self.faces = kept;
        let missing: Vec<(usize, String)> = self
            .row
            .visible
            .iter()
            .filter_map(|&(i, _)| {
                let fresh = self
                    .faces
                    .get(&i)
                    .is_some_and(|(tr, fg, target)| *tr == tree_rev && *fg == font_gen && target.size() == size);
                if fresh {
                    return None;
                }
                let child_path = tree::find(&ctx.tree, &self.path)?.children.get(i)?.path.clone();
                Some((i, child_path))
            })
            .collect();
        for (i, child_path) in missing {
            let take = |pool: &mut Vec<Target>| -> Target {
                if let Some(pos) = pool.iter().position(|t| t.size() == size) {
                    pool.swap_remove(pos)
                } else {
                    Target::new(size.0, size.1)
                }
            };
            let (tr, fg, target) =
                self.faces.entry(i).or_insert_with(|| (tree_rev, font_gen, take(&mut self.face_pool)));
            if target.size() != size {
                let old = std::mem::replace(target, take(&mut self.face_pool));
                if self.face_pool.len() < FACE_POOL_MAX {
                    self.face_pool.push(old);
                }
            }
            target.paint(|| {
                let at = (FACE_PAD, FACE_PAD, CARD_W, CARD_H);
                widgets::soft_shadow(ctx, &tc, at, CARD_R, 14.0, 30.0, alpha(cv::rgb(0x1f1b2e), 0.22));
                card_at_path(ctx, &tc, &child_path, at);
            });
            *tr = tree_rev;
            *fg = font_gen;
        }
    }

    fn draw(&mut self, ctx: &mut Ctx, c: &Canvas) {
        let Some(node) = tree::find(&ctx.tree, &self.path) else { return };
        let (_, cr) = c.content_x(920.0);
        crumb_title(ctx, c, &parent_title(ctx, &self.path), &node.title());
        let n = node.children.len();
        if n == 0 {
            return;
        }
        let count = format!("{} / {}", self.row.focus + 1, n);
        c.text_right(&ctx.text, Face::Bold, &count, cr - 24.0, 29.0, 16.0, cv::MUTED);
        for &(i, d) in &self.row.visible {
            if let Some((_, _, face)) = self.faces.get(&i) {
                self.row.draw(c, face, d, (CARD_X, CARD_Y), (CARD_W + 2.0 * FACE_PAD, CARD_H + 2.0 * FACE_PAD), 1.0);
            }
        }
        let child = &node.children[self.row.focus];
        let name = ctx.text.fit(Face::Title, &child.title(), 30.0, (c.view_w() - 40.0).min(780.0));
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
        let max_scroll = (y - view).max(0.0);
        let want = (focus_y + ROW / 2.0 - view / 2.0).clamp(0.0, max_scroll);
        if self.scroll > y {
            self.scroll = want;
        } else {
            self.scroll += (want - self.scroll) * (dt * 14.0).min(1.0);
        }
        at
    }
}

/// The cover beside a list, and what it holds below it.
fn side_by_path(ctx: &mut Ctx, c: &Canvas, cl: f32, path: &str, sub: &str) {
    let at = (cl + 22.0, TOP + 14.0, 156.0, 208.0);
    widgets::soft_shadow(ctx, c, at, 22.0, 14.0, 30.0, alpha(cv::rgb(0x1f1b2e), 0.22));
    card_at_path(ctx, c, path, at);
    c.text_center(&ctx.text, Face::Bold, sub, cl + 100.0, TOP + 14.0 + 208.0 + 24.0, 16.0, cv::MUTED);
}

fn row_box(c: &Canvas, list_x: f32, list_w: f32, y: f32, focused: bool) {
    if focused {
        c.fill(list_x, y, list_w, ROW, 16.0, cv::PURPLE);
        c.fill(list_x + 3.0, y + 3.0, list_w - 6.0, ROW - 6.0, 13.0, cv::SURFACE);
    }
}

pub struct BookList {
    path: String,
    rows: Rows,
    /// Cached `(present_units, total_units, total_bytes)` per child book.
    book_stats: Vec<(usize, usize, u64)>,
    stats_stamp: Option<(u64, u64)>,
}

impl BookList {
    pub fn new(path: &str, focus: Option<usize>) -> BookList {
        BookList {
            path: path.to_string(),
            rows: Rows { focus: focus.unwrap_or(0), scroll: 0.0 },
            book_stats: Vec::new(),
            stats_stamp: None,
        }
    }

    fn refresh_stats(&mut self, ctx: &Ctx) {
        let stamp = (ctx.tree_rev, ctx.status.finished);
        if self.stats_stamp == Some(stamp) {
            return;
        }
        self.stats_stamp = Some(stamp);
        self.book_stats.clear();
        let Some(node) = tree::find(&ctx.tree, &self.path) else { return };
        for book in &node.children {
            let total = book.info.episodes.len();
            let present = book.info.episodes.iter().filter(|e| here(book, e) != Here::Missing).count();
            let bytes = book.info.episodes.iter().map(|e| e.size()).sum();
            self.book_stats.push((present, total, bytes));
        }
    }
}

impl Screen for BookList {
    fn update(&mut self, ctx: &mut Ctx) -> Nav {
        self.refresh_stats(ctx);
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
        self.refresh_stats(ctx);
        let Some((title, side_path, sub, count)) = tree::find(&ctx.tree, &self.path).map(|node| {
            let selected = node.children.get(self.rows.focus).unwrap_or(node);
            (node.title(), selected.path.clone(), below(node), node.children.len())
        }) else {
            return;
        };
        let (cl, cr) = c.content_x(920.0);
        let list_x = cl + LIST_X;
        let list_w = (cr - 18.0 - list_x).max(LIST_W);
        let text_x = cl + TEXT_X;
        let title_w = (list_w - 172.0).max(250.0);
        crumb_title(ctx, c, &parent_title(ctx, &self.path), &title);
        side_by_path(ctx, c, cl, &side_path, &sub);
        let Some(node) = tree::find(&ctx.tree, &self.path) else { return };
        let rows: Vec<Row> = (0..count).map(Row::Item).collect();
        let at = self.rows.layout(&rows, ctx.dt);
        let right = list_x + list_w - 16.0;
        c.clip(list_x - 4.0, TOP, list_w + 8.0, LIST_BOTTOM - TOP);
        // Pass 1: row highlight & right-side icons/bars (ShapeAtlas).
        for (k, book) in node.children.iter().enumerate() {
            let y = TOP + 6.0 + at[k] - self.rows.scroll;
            if y + ROW < TOP || y > LIST_BOTTOM {
                continue;
            }
            row_box(c, list_x, list_w, y, k == self.rows.focus);
            let cy = y + ROW / 2.0;
            let (present, total, bytes) = self.book_stats.get(k).copied().unwrap_or((0, book.info.episodes.len(), 0));
            if let Some(Some(p)) = ctx.status.collection(&book.path) {
                let pct = format!("{}%", (p * 100.0).round());
                let x = right - ctx.text.measure(Face::Bold, &pct, 15.0);
                widgets::bar(c, x - 82.0, cy - 5.0, 72.0, 10.0, p, cv::PURPLE);
            } else if ctx.status.collection(&book.path).is_none() {
                if present == total {
                    let x = right - ctx.text.measure(Face::Bold, t("downloaded_mark"), 15.0);
                    widgets::check(c, x - 14.0, cy, 20.0, cv::GREEN);
                } else if present > 0 {
                    let s = format!("{present} / {total}");
                    let x = right - ctx.text.measure(Face::Bold, &s, 15.0);
                    widgets::cloud(c, x - 16.0, cy, 22.0, cv::MUTED);
                } else {
                    let s = size(bytes);
                    let x = right - ctx.text.measure(Face::Bold, &s, 15.0);
                    widgets::cloud(c, x - 16.0, cy, 22.0, cv::MUTED);
                }
            }
        }
        // Pass 2a: all row titles in one Face::Title font batch.
        for (k, book) in node.children.iter().enumerate() {
            let y = TOP + 6.0 + at[k] - self.rows.scroll;
            if y + ROW < TOP || y > LIST_BOTTOM {
                continue;
            }
            let cy = y + ROW / 2.0;
            let title = ctx.text.fit(Face::Title, &book.title(), 21.0, title_w);
            c.text_mid(&ctx.text, Face::Title, &title, text_x, cy - 9.0, 21.0, cv::INK);
        }
        // Pass 2b: all row subtitles and status labels in one Face::Bold font batch.
        for (k, book) in node.children.iter().enumerate() {
            let y = TOP + 6.0 + at[k] - self.rows.scroll;
            if y + ROW < TOP || y > LIST_BOTTOM {
                continue;
            }
            let cy = y + ROW / 2.0;
            c.text_mid(&ctx.text, Face::Bold, &below(book), text_x, cy + 14.0, 13.0, cv::MUTED);
            let (present, total, bytes) = self.book_stats.get(k).copied().unwrap_or((0, book.info.episodes.len(), 0));
            if let Some(p) = ctx.status.collection(&book.path) {
                match p {
                    Some(p) => {
                        let pct = format!("{}%", (p * 100.0).round());
                        c.text_right(&ctx.text, Face::Bold, &pct, right, cy, 15.0, cv::PURPLE_DARK);
                    }
                    None => {
                        c.text_right(&ctx.text, Face::Bold, t("waiting"), right, cy, 15.0, cv::MUTED);
                    }
                }
            } else if present == total {
                c.text_right(&ctx.text, Face::Bold, t("downloaded_mark"), right, cy, 15.0, cv::GREEN_DARK);
            } else if present > 0 {
                let s = format!("{present} / {total}");
                c.text_right(&ctx.text, Face::Bold, &s, right, cy, 15.0, cv::MUTED);
            } else {
                c.text_right(&ctx.text, Face::Bold, &size(bytes), right, cy, 15.0, cv::MUTED);
            }
        }
        c.unclip();
        widgets::hints(ctx, c, &[("A", t("open")), ("↑↓", t("choose")), ("B", t("back"))], false);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum UnitItem {
    DownloadAll {
        bytes: u64,
    },
    /// Actively queued/downloading units collapsed into one top progress row.
    Downloading {
        count: usize,
    },
    Episode(usize),
}

pub struct UnitList {
    path: String,
    rows: Rows,
    /// Sense IDs of each downloaded unit, pulled from `ctx.index`.
    senses: HashMap<String, Vec<String>>,
    /// Cached `Here` state per episode (avoids per-frame filesystem `stat()`).
    states: Vec<Here>,
    /// Visible selectable rows in display order.
    items: Vec<UnitItem>,
    read_at: Option<(u64, u64, u64)>,
    /// The unit to choose once the list is first shown.
    focus_unit: Option<String>,
}

impl UnitList {
    pub fn new(path: &str, focus_unit: Option<&str>) -> UnitList {
        UnitList {
            path: path.to_string(),
            rows: Rows { focus: 0, scroll: 0.0 },
            senses: HashMap::new(),
            states: Vec::new(),
            items: Vec::new(),
            read_at: None,
            focus_unit: focus_unit.map(str::to_string),
        }
    }

    /// Signature of which units in this book are actively downloading, so the
    /// list immediately collapses downloading units onto one top row.
    fn download_sig(&self, ctx: &Ctx) -> u64 {
        if ctx.status.collection(&self.path).is_none() {
            return 0;
        }
        let Some(book) = tree::find(&ctx.tree, &self.path) else { return 0 };
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        let whole = ctx.status.whole(&self.path).is_some();
        whole.hash(&mut hasher);
        if !whole {
            for e in &book.info.episodes {
                if ctx.status.wanted(&self.path, &e.dir).is_some() {
                    e.dir.hash(&mut hasher);
                }
            }
        }
        hasher.finish()
    }

    fn read(&mut self, ctx: &mut Ctx) {
        let dl_sig = self.download_sig(ctx);
        let prev = self.items.get(self.rows.focus).copied();
        self.read_at = Some((ctx.tree_rev, ctx.status.finished, dl_sig));
        self.senses.clear();
        self.states.clear();
        self.items.clear();
        let Some(book) = tree::find(&ctx.tree, &self.path).cloned() else { return };
        let whole_active = ctx.status.whole(&self.path).is_some();
        let mut active_count = 0usize;
        let mut idle_count = 0usize;
        let mut idle_bytes = 0u64;
        let mut body: Vec<UnitItem> = Vec::with_capacity(book.info.episodes.len());
        for (k, e) in book.info.episodes.iter().enumerate() {
            let st = here(&book, e);
            self.states.push(st);
            if st == Here::Missing {
                let active = whole_active || ctx.status.wanted(&self.path, &e.dir).is_some();
                if active {
                    active_count += 1;
                } else {
                    idle_count += 1;
                    idle_bytes = idle_bytes.saturating_add(e.size());
                    body.push(UnitItem::Episode(k));
                }
            } else {
                let unit_path = format!("{}/{}", self.path, e.dir);
                let ids = ctx.index.unit_senses(&unit_path);
                if !ids.is_empty() {
                    self.senses.insert(e.dir.clone(), ids.to_vec());
                } else if let Some(lesson) = ctx.lesson(&book, &e.dir) {
                    self.senses.insert(e.dir.clone(), lesson.words.iter().map(|w| w.id.clone()).collect());
                }
                body.push(UnitItem::Episode(k));
            }
        }
        if whole_active && active_count > 0 {
            self.items.push(UnitItem::Downloading { count: active_count });
        } else {
            if idle_count > 0 {
                self.items.push(UnitItem::DownloadAll { bytes: idle_bytes });
            }
            if active_count > 0 {
                self.items.push(UnitItem::Downloading { count: active_count });
            }
        }
        self.items.extend(body);
        if let Some(prev) = prev {
            let next_focus = match prev {
                UnitItem::Episode(ep) => self.items.iter().position(|it| *it == UnitItem::Episode(ep)),
                UnitItem::DownloadAll { .. } => self
                    .items
                    .iter()
                    .position(|it| matches!(it, UnitItem::DownloadAll { .. } | UnitItem::Downloading { .. })),
                UnitItem::Downloading { .. } => self
                    .items
                    .iter()
                    .position(|it| matches!(it, UnitItem::Downloading { .. } | UnitItem::DownloadAll { .. })),
            };
            if let Some(idx) = next_focus {
                self.rows.focus = idx;
            }
        }
        self.rows.focus = self.rows.focus.min(self.items.len().saturating_sub(1));
    }

    fn ensure_fresh(&mut self, ctx: &mut Ctx) {
        let dl_sig = self.download_sig(ctx);
        if self.read_at != Some((ctx.tree_rev, ctx.status.finished, dl_sig)) {
            self.read(ctx);
        }
    }
}

impl Screen for UnitList {
    fn update(&mut self, ctx: &mut Ctx) -> Nav {
        self.ensure_fresh(ctx);
        let Some(book) = tree::find(&ctx.tree, &self.path).cloned() else { return Nav::Pop };
        let n = self.items.len();
        if let Some(unit) = self.focus_unit.take() {
            if let Some(ep_idx) = book.info.episodes.iter().position(|e| e.dir == unit) {
                if let Some(row_idx) = self.items.iter().position(|it| *it == UnitItem::Episode(ep_idx)) {
                    self.rows.focus = row_idx;
                }
            }
        }
        self.rows.keys(ctx, n);
        if ctx.input.pressed(Button::B) {
            return Nav::Pop;
        }
        if !ctx.input.pressed(Button::A) || n == 0 {
            return Nav::Stay;
        }
        match self.items[self.rows.focus] {
            UnitItem::DownloadAll { .. } => {
                ctx.download_book(&self.path);
                Nav::Stay
            }
            UnitItem::Downloading { .. } => {
                ctx.toast(t("downloading"));
                Nav::Stay
            }
            UnitItem::Episode(ep_idx) => {
                let episode = &book.info.episodes[ep_idx];
                let state = self.states.get(ep_idx).copied().unwrap_or(Here::Missing);
                if state == Here::Missing {
                    ctx.download_unit(&self.path, &episode.dir);
                    return Nav::Stay;
                }
                let unit = format!("{}/{}", self.path, episode.dir);
                ctx.settings.unit = Some(unit.clone());
                ctx.save_settings();
                Nav::Reset(vec![Box::new(Start::new(ctx)), Box::new(UnitPage::new(ctx, &unit))])
            }
        }
    }

    fn resume(&mut self, ctx: &mut Ctx) {
        self.read(ctx);
    }

    fn draw(&mut self, ctx: &mut Ctx, c: &Canvas) {
        self.ensure_fresh(ctx);
        let Some((book_title, grouped, count)) = tree::find(&ctx.tree, &self.path)
            .map(|b| (b.title(), b.info.episodes.iter().any(|e| !e.extra.group.is_empty()), b.info.episodes.len()))
        else {
            return;
        };
        let (cl, cr) = c.content_x(920.0);
        let list_x = cl + LIST_X;
        let list_w = (cr - 18.0 - list_x).max(LIST_W);
        let text_x = cl + TEXT_X;
        let name_w = (list_w - 182.0).max(240.0);
        let sub_w = (list_w - 162.0).max(260.0);
        let textbook = parent_title(ctx, &self.path);
        crumb_title(ctx, c, &textbook, &book_title);
        side_by_path(ctx, c, cl, &self.path, &fill(if grouped { "n_lessons" } else { "n_units" }, &[&count]));
        let Some(book) = tree::find(&ctx.tree, &self.path) else { return };
        let mut rows: Vec<Row> = Vec::with_capacity(self.items.len() + 8);
        let mut group = "";
        for (item_idx, item) in self.items.iter().enumerate() {
            if let UnitItem::Episode(ep_idx) = *item {
                let e = &book.info.episodes[ep_idx];
                if !e.extra.group.is_empty() && e.extra.group != group {
                    group = &e.extra.group;
                    rows.push(Row::Head(e.extra.group.clone()));
                }
            }
            rows.push(Row::Item(item_idx));
        }
        let at = self.rows.layout(&rows, ctx.dt);
        let current = ctx.settings.unit.as_deref();
        let right = list_x + list_w - 16.0;
        let noun = if grouped { "n_chars" } else { "n_words" };
        let now_tw = ctx.text.measure(Face::Bold, t("now"), 12.0) + 12.0;
        c.clip(list_x - 4.0, TOP, list_w + 8.0, LIST_BOTTOM - TOP);
        // Pass 1: row highlights, "now" badge pills, icons, bars (ShapeAtlas).
        for (r, row) in rows.iter().enumerate() {
            let y = TOP + 6.0 + at[r] - self.rows.scroll;
            let Row::Item(item_idx) = *row else { continue };
            if y + ROW < TOP || y > LIST_BOTTOM {
                continue;
            }
            row_box(c, list_x, list_w, y, item_idx == self.rows.focus);
            let cy = y + ROW / 2.0;
            match self.items[item_idx] {
                UnitItem::DownloadAll { .. } => {
                    widgets::cloud(c, text_x + 12.0, cy, 24.0, cv::PURPLE_DARK);
                }
                UnitItem::Downloading { .. } => {
                    if let Some(Some(p)) = ctx.status.collection(&self.path) {
                        let pct = format!("{}%", (p * 100.0).round());
                        let x = right - ctx.text.measure(Face::Bold, &pct, 15.0);
                        widgets::bar(c, x - 82.0, cy - 5.0, 72.0, 10.0, p, cv::PURPLE);
                    }
                }
                UnitItem::Episode(ep_idx) => {
                    let episode = &book.info.episodes[ep_idx];
                    let state = self.states.get(ep_idx).copied().unwrap_or(Here::Missing);
                    let name = ctx.text.fit(Face::Title, unit_name(episode), 21.0, name_w);
                    if current.is_some_and(|u| {
                        u.strip_prefix(&self.path).and_then(|s| s.strip_prefix('/')) == Some(&episode.dir)
                    }) {
                        let w = ctx.text.measure(Face::Title, &name, 21.0);
                        c.fill(text_x + 8.0 + w, cy - 19.0, now_tw, 20.0, 7.0, cv::PURPLE);
                    }
                    if state == Here::Missing {
                        let s = size(episode.size());
                        let x = right - ctx.text.measure(Face::Bold, &s, 15.0);
                        widgets::cloud(c, x - 16.0, cy, 22.0, cv::MUTED);
                    } else if state == Here::Ready || ctx.status.wanted(&self.path, &episode.dir).is_none() {
                        let ids = self.senses.get(&episode.dir).map(Vec::as_slice).unwrap_or_default();
                        if ids.iter().any(|id| ctx.progress.memory_state(id).is_some()) {
                            let counts = LevelCounts::of(&ctx.progress, ids.iter().map(String::as_str));
                            widgets::level_bar(c, (right - 84.0, cy - 4.5, 84.0, 9.0), &counts, None);
                        }
                    }
                }
            }
        }
        // Pass 2a: all primary row titles in one Face::Title font batch.
        let mut now_badges: Vec<(f32, f32)> = Vec::new();
        for (r, row) in rows.iter().enumerate() {
            let y = TOP + 6.0 + at[r] - self.rows.scroll;
            let Row::Item(item_idx) = *row else { continue };
            if y + ROW < TOP || y > LIST_BOTTOM {
                continue;
            }
            let cy = y + ROW / 2.0;
            match self.items[item_idx] {
                UnitItem::DownloadAll { .. } => {
                    c.text_mid(&ctx.text, Face::Title, t("download_book"), text_x + 32.0, cy, 21.0, cv::PURPLE_DARK);
                }
                UnitItem::Downloading { count } => {
                    let key = if grouped { "downloading_lessons" } else { "downloading_units" };
                    let label = fill(key, &[&count]);
                    let label = ctx.text.fit(Face::Title, &label, 21.0, (list_w - 150.0).max(160.0));
                    c.text_mid(&ctx.text, Face::Title, &label, text_x, cy, 21.0, cv::PURPLE_DARK);
                }
                UnitItem::Episode(ep_idx) => {
                    let episode = &book.info.episodes[ep_idx];
                    let state = self.states.get(ep_idx).copied().unwrap_or(Here::Missing);
                    let fade = if state == Here::Missing { 0.45 } else { 1.0 };
                    let name = ctx.text.fit(Face::Title, unit_name(episode), 21.0, name_w);
                    let w = c.text_mid(&ctx.text, Face::Title, &name, text_x, cy - 9.0, 21.0, alpha(cv::INK, fade));
                    if current.is_some_and(|u| {
                        u.strip_prefix(&self.path).and_then(|s| s.strip_prefix('/')) == Some(&episode.dir)
                    }) {
                        now_badges.push((text_x + 8.0 + w + now_tw / 2.0, cy - 9.0));
                    }
                }
            }
        }
        // Pass 2b: all group headers, "now" pills, subtitles and right-side labels in one Face::Bold batch.
        for (bx, by) in now_badges {
            c.text_center(&ctx.text, Face::Bold, t("now"), bx, by, 12.0, cv::WHITE);
        }
        for (r, row) in rows.iter().enumerate() {
            let y = TOP + 6.0 + at[r] - self.rows.scroll;
            let h = if matches!(row, Row::Head(_)) { HEAD } else { ROW };
            if y + h < TOP || y > LIST_BOTTOM {
                continue;
            }
            let item_idx = match row {
                Row::Head(name) => {
                    c.text_mid(&ctx.text, Face::Bold, name, text_x, y + 20.0, 14.0, cv::PURPLE_DARK);
                    continue;
                }
                Row::Item(item) => *item,
            };
            let cy = y + ROW / 2.0;
            match self.items[item_idx] {
                UnitItem::DownloadAll { bytes } => {
                    c.text_right(&ctx.text, Face::Bold, &size(bytes), right, cy, 15.0, cv::MUTED);
                }
                UnitItem::Downloading { .. } => match ctx.status.collection(&self.path) {
                    Some(Some(p)) => {
                        let pct = format!("{}%", (p * 100.0).round());
                        c.text_right(&ctx.text, Face::Bold, &pct, right, cy, 15.0, cv::PURPLE_DARK);
                    }
                    _ => {
                        c.text_right(&ctx.text, Face::Bold, t("waiting"), right, cy, 15.0, cv::MUTED);
                    }
                },
                UnitItem::Episode(ep_idx) => {
                    let episode = &book.info.episodes[ep_idx];
                    let state = self.states.get(ep_idx).copied().unwrap_or(Here::Missing);
                    let fade = if state == Here::Missing { 0.45 } else { 1.0 };
                    let sub = if episode.extra.label.is_empty() {
                        fill(noun, &[&episode.extra.words])
                    } else {
                        episode.title.clone()
                    };
                    let sub = ctx.text.fit(Face::Bold, &sub, 13.0, sub_w);
                    c.text_mid(&ctx.text, Face::Bold, &sub, text_x, cy + 14.0, 13.0, alpha(cv::MUTED, fade));
                    if state == Here::Missing {
                        c.text_right(&ctx.text, Face::Bold, &size(episode.size()), right, cy, 15.0, cv::MUTED);
                    } else if state == Here::Outdated && ctx.status.wanted(&self.path, &episode.dir).is_some() {
                        c.text_right(&ctx.text, Face::Bold, t("updating"), right, cy, 15.0, cv::MUTED);
                    } else {
                        let ids = self.senses.get(&episode.dir).map(Vec::as_slice).unwrap_or_default();
                        if !ids.iter().any(|id| ctx.progress.memory_state(id).is_some()) {
                            c.text_right(
                                &ctx.text,
                                Face::Bold,
                                &fill(noun, &[&episode.extra.words]),
                                right,
                                cy,
                                15.0,
                                cv::MUTED,
                            );
                        }
                    }
                }
            }
        }
        c.unclip();
        match self.items.get(self.rows.focus).copied() {
            Some(UnitItem::Downloading { .. }) => {
                widgets::hints_off(
                    ctx,
                    c,
                    &[("A", t("downloading")), ("↑↓", t("choose")), ("L R", t("page")), ("B", t("back"))],
                    &["A"],
                );
            }
            Some(UnitItem::DownloadAll { .. }) => {
                widgets::hints(
                    ctx,
                    c,
                    &[("A", t("download")), ("↑↓", t("choose")), ("L R", t("page")), ("B", t("back"))],
                    false,
                );
            }
            Some(UnitItem::Episode(ep_idx)) => {
                let a = match self.states.get(ep_idx).copied() {
                    Some(Here::Missing) => t("download"),
                    _ => t("learn_unit"),
                };
                widgets::hints(ctx, c, &[("A", a), ("↑↓", t("choose")), ("L R", t("page")), ("B", t("back"))], false);
            }
            None => {
                widgets::hints(ctx, c, &[("B", t("back"))], false);
            }
        }
    }
}
