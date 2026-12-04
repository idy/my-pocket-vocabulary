//! The start page: Continue with the unit being learned, or a language to
//! learn. Left and right choose, A opens, B quits. Before the catalogue has
//! come it says so, and A asks for it again.

use super::app::{Ctx, Nav, Screen};
use super::browse;
use super::canvas::{self as cv, alpha, Canvas};
use super::input::Button;
use super::text::Face;
use super::unit::UnitPage;
use super::widgets;
use std::path::PathBuf;
use wordbook::i18n::{fill, t};
use wordbook::tree::{self, Node};

#[derive(Clone)]
enum Tile {
    Continue(String),
    Language(String),
}

/// What Continue shows, read when the tree or the progress may have changed.
#[derive(Default)]
struct Current {
    label: String,
    title: String,
    book: String,
    images: Vec<PathBuf>,
    learned: usize,
    words: usize,
}

pub struct Start {
    focus: usize,
    slide: f32,
    /// How far each tile has come forward, 0 to 1, following the focus.
    lift: Vec<f32>,
    current: Option<Current>,
    read_at: Option<u64>,
}

/// The middle of the row of tiles, and their height.
const ROW_Y: f32 = 228.0;
const TILE_H: f32 = 280.0;
const RADIUS: f32 = 28.0;

impl Start {
    pub fn new(_ctx: &Ctx) -> Start {
        Start { focus: 0, slide: 0.0, lift: Vec::new(), current: None, read_at: None }
    }

    fn tiles(&self, ctx: &Ctx) -> Vec<Tile> {
        let mut tiles = Vec::new();
        if let Some(unit) = ctx.settings.unit.as_ref().filter(|u| tree::unit(&ctx.tree, u).is_some()) {
            tiles.push(Tile::Continue(unit.clone()));
        }
        tiles.extend(ctx.tree.iter().map(|n| Tile::Language(n.path.clone())));
        tiles
    }

    fn read_current(&mut self, ctx: &mut Ctx) {
        self.read_at = Some(ctx.status.finished);
        self.current = None;
        let Some(path) = ctx.settings.unit.clone() else { return };
        let Some((book, episode)) = tree::unit(&ctx.tree, &path).map(|(b, e)| (b.clone(), e.clone())) else { return };
        let lesson = ctx.lesson(&book, &episode.dir);
        let parent = book.path.rsplit_once('/').and_then(|(p, _)| tree::find(&ctx.tree, p)).map(Node::title);
        let mut current = Current {
            label: if episode.label.is_empty() { episode.group.clone() } else { episode.label.clone() },
            title: episode.title.clone(),
            book: parent.map(|p| format!("{p} {}", book.title())).unwrap_or_else(|| book.title()),
            words: episode.words as usize,
            ..Current::default()
        };
        if let Some(lesson) = lesson {
            current.words = lesson.words.len();
            current.learned = lesson.words.iter().filter(|w| ctx.progress.learned(&w.id)).count();
            current.images = lesson.words.iter().filter_map(|w| w.image.clone()).take(3).collect();
        }
        self.current = Some(current);
    }
}

fn glyph(node: &Node) -> String {
    match node.info.language.as_deref() {
        Some(l) if l.starts_with("zh") => "字".into(),
        Some("en") => "Aa".into(),
        _ => node.title().chars().take(2).collect(),
    }
}

/// How many textbooks a language holds: the folders its books are in.
fn textbooks(node: &Node) -> usize {
    let mut parents: Vec<&str> = node.books().iter().filter_map(|b| b.path.rsplit_once('/').map(|(p, _)| p)).collect();
    parents.sort();
    parents.dedup();
    parents.len()
}

fn tile_width(tile: &Tile) -> f32 {
    match tile {
        Tile::Continue(_) => 262.0,
        Tile::Language(_) => 150.0,
    }
}

impl Screen for Start {
    fn update(&mut self, ctx: &mut Ctx) -> Nav {
        if self.read_at != Some(ctx.status.finished) {
            self.read_current(ctx);
        }
        let tiles = self.tiles(ctx);
        self.focus = self.focus.min(tiles.len().saturating_sub(1));
        self.slide += (self.focus as f32 - self.slide) * (ctx.dt * 14.0).min(1.0);
        self.lift.resize(tiles.len(), 0.0);
        let follow = 1.0 - (-ctx.dt * 20.0).exp();
        for (i, lift) in self.lift.iter_mut().enumerate() {
            let want = if i == self.focus { 1.0 } else { 0.0 };
            *lift += (want - *lift) * follow;
        }
        let i = &ctx.input;
        if i.pressed(Button::B) {
            return Nav::Quit;
        }
        if tiles.is_empty() {
            if i.pressed(Button::A) && !ctx.status.syncing() {
                ctx.sync();
            }
            return Nav::Stay;
        }
        if i.pressed(Button::Left) && self.focus > 0 {
            self.focus -= 1;
        } else if i.pressed(Button::Right) && self.focus + 1 < tiles.len() {
            self.focus += 1;
        } else if i.pressed(Button::A) {
            match &tiles[self.focus] {
                Tile::Continue(unit) => return Nav::Push(Box::new(UnitPage::new(ctx, unit))),
                Tile::Language(path) => {
                    if let Some(screen) = browse::open(ctx, path) {
                        return Nav::Push(screen);
                    }
                }
            }
        }
        Nav::Stay
    }

    fn resume(&mut self, ctx: &mut Ctx) {
        self.read_current(ctx);
    }

    fn draw(&mut self, ctx: &mut Ctx, c: &Canvas) {
        // The app's name and how many words are learned.
        widgets::round(ctx, c, 24.0, 12.0, 34.0, 34.0, 10.0, cv::PURPLE);
        widgets::cards(c, 41.0, 30.0, 22.0, cv::WHITE, cv::PURPLE);
        c.text_mid(&ctx.text, Face::Title, t("app"), 68.0, 29.0, 23.0, cv::INK);
        let score = fill("learned_total", &[&ctx.progress.learned_count()]);
        let sw = ctx.text.measure(Face::Bold, &score, 15.0) + 52.0;
        widgets::round(ctx, c, 616.0 - sw, 12.0, sw, 34.0, 17.0, cv::rgb(0xfef3c7));
        widgets::star(c, 630.0 - sw, 29.0, 9.0, cv::YELLOW);
        c.text_mid(&ctx.text, Face::Bold, &score, 646.0 - sw, 29.0, 15.0, cv::rgb(0x92400e));

        let tiles = self.tiles(ctx);
        if tiles.is_empty() {
            let cy = 220.0;
            if ctx.status.syncing() {
                widgets::spinner(c, cv::W / 2.0, cy - 30.0, 22.0, cv::PURPLE, ctx.time);
                c.text_center(&ctx.text, Face::Bold, t("syncing"), cv::W / 2.0, cy + 26.0, 22.0, cv::INK);
            } else if ctx.never_synced() || ctx.offline {
                widgets::cloud(c, cv::W / 2.0, cy - 34.0, 70.0, cv::LINE);
                c.text_center(&ctx.text, Face::Bold, t("not_synced"), cv::W / 2.0, cy + 26.0, 22.0, cv::INK);
            } else {
                c.text_center(&ctx.text, Face::Bold, t("no_textbooks"), cv::W / 2.0, cy, 22.0, cv::INK);
            }
            let syncing = ctx.status.syncing();
            let hints: Vec<(&str, &str)> =
                if syncing { vec![("B", t("quit"))] } else { vec![("A", t("try_again")), ("B", t("quit"))] };
            widgets::hints(ctx, c, &hints, false);
            return;
        }

        let gap = 20.0;
        let total: f32 = tiles.iter().map(tile_width).sum::<f32>() + gap * (tiles.len() as f32 - 1.0);
        // Slide the row so the chosen tile stays in view.
        let starts: Vec<f32> = tiles
            .iter()
            .scan(0.0, |x, t| {
                let at = *x;
                *x += tile_width(t) + gap;
                Some(at)
            })
            .collect();
        let base = (cv::W - total) / 2.0;
        let k = (self.slide.floor() as usize).min(tiles.len() - 1);
        let frac = self.slide - k as f32;
        let centre = |i: usize| starts[i] + tile_width(&tiles[i]) / 2.0;
        let focus_x = if k + 1 < tiles.len() { centre(k) + (centre(k + 1) - centre(k)) * frac } else { centre(k) };
        let shift = if total <= 600.0 { base } else { (cv::W / 2.0 - focus_x).clamp(cv::W - 20.0 - total, 20.0) };
        // The chosen tile last, over its neighbours.
        let mut order: Vec<usize> = (0..tiles.len()).collect();
        order.sort_by(|a, b| self.lift.get(*a).unwrap_or(&0.0).total_cmp(self.lift.get(*b).unwrap_or(&0.0)));
        for i in order {
            let lift = self.lift.get(i).copied().unwrap_or(0.0);
            self.draw_tile(ctx, c, &tiles[i], shift + starts[i], lift);
        }
        widgets::hints(ctx, c, &[("A", t("enter")), ("←→", t("choose")), ("B", t("quit"))], false);
    }
}

impl Start {
    /// One tile at `x`, `lift` of the way from resting (smaller, faded) to
    /// chosen (larger, raised, ringed).
    fn draw_tile(&self, ctx: &mut Ctx, c: &Canvas, tile: &Tile, x: f32, lift: f32) {
        let w = tile_width(tile);
        let (y, h) = (ROW_Y - TILE_H / 2.0, TILE_H);
        let c = &c.zoomed(0.95 + 0.07 * lift, x + w / 2.0, ROW_Y, -4.0 * lift);
        let (color, dark) = match tile {
            Tile::Continue(_) => (cv::PURPLE, cv::PURPLE_DARK),
            Tile::Language(path) => {
                let color =
                    tree::find(&ctx.tree, path).and_then(|n| cv::parse(n.info.color.as_deref())).unwrap_or(cv::BLUE);
                (color, cv::darker(color, 0.2))
            }
        };
        let depth = 7.0 + 2.0 * lift;
        // The ring goes round the tile and its edge, with a white gap.
        if lift > 0.01 {
            widgets::round(ctx, c, x - 9.0, y - 9.0, w + 18.0, h + depth + 18.0, RADIUS + 9.0, cv::faded(color, lift));
            widgets::round(ctx, c, x - 5.0, y - 5.0, w + 10.0, h + depth + 10.0, RADIUS + 5.0, cv::WHITE);
        }
        widgets::round(ctx, c, x, y, w, h + depth, RADIUS, dark);
        widgets::shaded(ctx, c, (x, y, w, h), RADIUS, color, 0.22, 160.0);
        let ink = cv::WHITE;
        match tile {
            Tile::Continue(_) => {
                if let Some(cur) = &self.current {
                    widgets::disc(ctx, c, x + 40.0, y + 36.0, 20.0, cv::WHITE);
                    widgets::play(c, x + 42.0, y + 36.0, 20.0, color);
                    widgets::spaced(ctx, c, Face::Title, t("continue"), (x + 70.0, y + 36.0), 30.0, 3.0, false, ink);
                    for (k, image) in cur.images.iter().enumerate() {
                        let ix = x + 20.0 + k as f32 * 70.0;
                        widgets::round(ctx, c, ix, y + 68.0, 62.0, 62.0, 14.0, alpha(cv::WHITE, 0.92));
                        widgets::photo(ctx, c, Some(image), (ix + 3.0, y + 71.0, 56.0, 56.0), 11.0);
                    }
                    c.text_mid(&ctx.text, Face::Bold, &cur.label, x + 20.0, y + 150.0, 16.0, alpha(ink, 0.88));
                    let title = widgets::lines(&ctx.text, Face::Title, &cur.title, 24.0, w - 40.0, 2);
                    for (n, line) in title.iter().enumerate() {
                        c.text_mid(&ctx.text, Face::Title, line, x + 20.0, y + 174.0 + n as f32 * 27.6, 24.0, ink);
                    }
                    let book = ctx.text.fit(Face::Bold, &cur.book, 14.0, w - 40.0);
                    c.text_mid(&ctx.text, Face::Bold, &book, x + 20.0, y + 232.0, 14.0, alpha(ink, 0.92));
                    let frac = if cur.words > 0 { cur.learned as f32 / cur.words as f32 } else { 0.0 };
                    widgets::round(ctx, c, x + 20.0, y + 251.0, 90.0, 9.0, 4.5, alpha(cv::WHITE, 0.3));
                    if frac > 0.0 {
                        widgets::round(ctx, c, x + 20.0, y + 251.0, (90.0 * frac).max(9.0), 9.0, 4.5, cv::WHITE);
                    }
                    let learned = fill("learned_of", &[&cur.learned, &cur.words]);
                    c.text_mid(&ctx.text, Face::Bold, &learned, x + 118.0, y + 255.5, 14.0, ink);
                }
            }
            Tile::Language(path) => {
                if let Some(node) = tree::find(&ctx.tree, path) {
                    let cx = x + w / 2.0;
                    c.text_center(&ctx.text, Face::Title, &glyph(node), cx, y + 108.0, 72.0, ink);
                    widgets::spaced(ctx, c, Face::Title, &node.title(), (cx, y + 179.0), 32.0, 3.0, true, ink);
                    let n = fill("n_textbooks", &[&textbooks(node)]);
                    c.text_center(&ctx.text, Face::Bold, &n, cx, y + 212.0, 15.0, alpha(ink, 0.9));
                }
            }
        }
        // Resting tiles show at 72% over the white page.
        let veil = 0.28 * (1.0 - lift);
        if veil > 0.005 {
            widgets::round(ctx, c, x, y, w, h + depth, RADIUS, alpha(cv::WHITE, veil));
        }
    }
}
