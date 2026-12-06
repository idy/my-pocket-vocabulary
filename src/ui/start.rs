//! The start page: Continue with the unit being learned, optional Review today
//! and Mistakes Book tiles (shown whenever due/mistake words exist in local
//! history), and the languages to learn, all on the 3D perspective shelf.
//! Left and right choose, A opens, B quits.

use super::app::{Ctx, Nav, Screen};
use super::browse;
use super::canvas::{self as cv, alpha, Canvas, Target};
use super::input::Button;
use super::mistakes::Mistakes;
use super::review::Review;
use super::shelf::Shelf;
use super::text::Face;
use super::unit::UnitPage;
use super::widgets;
use std::collections::HashMap;
use std::path::PathBuf;
use wordbook::i18n::{fill, t};
use wordbook::tree::{self, Node};

#[derive(Clone, PartialEq, Eq)]
enum Tile {
    Continue(String),
    Review(usize),
    Mistakes(usize),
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
    row: Shelf,
    // Only bake visible tiles, including their focus ring, before drawing the main frame.
    faces: HashMap<usize, (bool, Target)>,
    current: Option<Current>,
    read_at: Option<(u64, usize, usize, usize)>,
}

/// The middle of the row of tiles, and their height.
const ROW_Y: f32 = 228.0;
const TILE_H: f32 = 280.0;
const RADIUS: f32 = 28.0;
const PAD: f32 = 30.0;
const EDGE: f32 = 8.0;

impl Start {
    pub fn new(_ctx: &Ctx) -> Start {
        Start { row: Shelf::new(0), faces: HashMap::new(), current: None, read_at: None }
    }

    fn counts(ctx: &Ctx) -> (usize, usize) {
        let due = ctx.index.due_count(&ctx.progress, wordbook::today());
        let mistakes = ctx.index.mistake_count(&ctx.progress);
        (due, mistakes)
    }

    fn stamp(ctx: &Ctx) -> (u64, usize, usize, usize) {
        let (due, mistakes) = Self::counts(ctx);
        (ctx.status.finished, due, mistakes, ctx.progress.learned_count())
    }

    fn tiles(&self, ctx: &Ctx) -> Vec<Tile> {
        let mut tiles = Vec::new();
        if let Some(unit) = ctx.settings.unit.as_ref().filter(|u| tree::unit(&ctx.tree, u).is_some()) {
            tiles.push(Tile::Continue(unit.clone()));
        }
        let (due, mistakes) = Self::counts(ctx);
        if due > 0 {
            tiles.push(Tile::Review(due));
        }
        if mistakes > 0 {
            tiles.push(Tile::Mistakes(mistakes));
        }
        tiles.extend(ctx.tree.iter().map(|n| Tile::Language(n.path.clone())));
        tiles
    }

    fn read_current(&mut self, ctx: &mut Ctx) {
        self.read_at = Some(Self::stamp(ctx));
        self.faces.clear();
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
        Tile::Review(_) | Tile::Mistakes(_) => 176.0,
        Tile::Language(_) => 150.0,
    }
}

impl Screen for Start {
    fn update(&mut self, ctx: &mut Ctx) -> Nav {
        if self.read_at != Some(Self::stamp(ctx)) {
            self.read_current(ctx);
        }
        let tiles = self.tiles(ctx);
        self.row.update(tiles.len(), ctx.dt);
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
        if i.pressed(Button::Left) {
            self.row.step(-1, tiles.len());
        } else if i.pressed(Button::Right) {
            self.row.step(1, tiles.len());
        } else if i.pressed(Button::A) {
            match &tiles[self.row.focus] {
                Tile::Continue(unit) => return Nav::Push(Box::new(UnitPage::new(ctx, unit))),
                Tile::Review(_) => return Nav::Push(Box::new(Review::global(ctx))),
                Tile::Mistakes(_) => return Nav::Push(Box::new(Mistakes::new(ctx))),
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
        self.row.resume();
    }

    fn prepare(&mut self, ctx: &mut Ctx) {
        let tiles = self.tiles(ctx);
        self.row.prepare(tiles.len());
        let mut faces = std::mem::take(&mut self.faces);
        faces.retain(|index, _| self.row.visible.iter().any(|(i, _)| i == index));
        let canvas = Canvas::for_target(ctx.px);
        for &(index, _) in &self.row.visible {
            let tile = &tiles[index];
            let size = (ctx.pixels(tile_width(tile) + 2.0 * PAD), ctx.pixels(TILE_H + EDGE + 2.0 * PAD));
            let focused = index == self.row.focus;
            if faces.get(&index).is_some_and(|(active, target)| *active == focused && target.size() == size) {
                continue;
            }
            let (active, target) = faces.entry(index).or_insert_with(|| (focused, Target::new(size.0, size.1)));
            if target.size() != size {
                *target = Target::new(size.0, size.1);
            }
            target.paint(|| self.draw_tile(ctx, &canvas, tile, focused));
            *active = focused;
        }
        self.faces = faces;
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

        for &(i, distance) in &self.row.visible {
            if let Some((_, target)) = self.faces.get(&i) {
                let size = (tile_width(&tiles[i]) + 2.0 * PAD, TILE_H + EDGE + 2.0 * PAD);
                self.row.draw(c, target, distance, (cv::W / 2.0, ROW_Y), size, 1.2);
            }
        }
        widgets::hints(ctx, c, &[("A", t("enter")), ("←→", t("choose")), ("B", t("quit"))], false);
    }
}

impl Start {
    fn draw_tile(&self, ctx: &mut Ctx, c: &Canvas, tile: &Tile, focused: bool) {
        let (x, y, w, h) = (PAD, PAD, tile_width(tile), TILE_H);
        let (color, dark) = match tile {
            Tile::Continue(_) => (cv::PURPLE, cv::PURPLE_DARK),
            Tile::Review(_) => (cv::rgb(0xf59e0b), cv::rgb(0xd97706)),
            Tile::Mistakes(_) => (cv::CORAL, cv::CORAL_DARK),
            Tile::Language(path) => {
                let color =
                    tree::find(&ctx.tree, path).and_then(|n| cv::parse(n.info.color.as_deref())).unwrap_or(cv::BLUE);
                (color, cv::darker(color, 0.2))
            }
        };
        let depth = EDGE;
        // The ring goes round the tile and its edge, with a white gap.
        if focused {
            widgets::round(ctx, c, x - 9.0, y - 9.0, w + 18.0, h + depth + 18.0, RADIUS + 9.0, color);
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
            Tile::Review(due) => {
                let cx = x + w / 2.0;
                widgets::memory_icon(c, cx, y + 54.0, 46.0, cv::WHITE, color);
                let title = ctx.text.fit(Face::Title, t("review_today"), 22.0, w - 24.0);
                c.text_center(&ctx.text, Face::Title, &title, cx, y + 102.0, 22.0, ink);
                let num = due.to_string();
                c.text_center(&ctx.text, Face::Title, &num, cx, y + 162.0, 62.0, ink);
                let sub = fill("n_due", &[due]);
                let sub = ctx.text.fit(Face::Bold, &sub, 15.0, w - 24.0);
                c.text_center(&ctx.text, Face::Bold, &sub, cx, y + 204.0, 15.0, alpha(ink, 0.94));
                widgets::round(ctx, c, x + 18.0, y + 230.0, w - 36.0, 30.0, 15.0, alpha(cv::WHITE, 0.22));
                let chip = ctx.text.fit(Face::Bold, t("by_boxes"), 13.0, w - 48.0);
                c.text_center(&ctx.text, Face::Bold, &chip, cx, y + 245.0, 13.0, ink);
            }
            Tile::Mistakes(n) => {
                let cx = x + w / 2.0;
                widgets::mistake_icon(c, cx, y + 54.0, 44.0, cv::WHITE, color);
                let title = ctx.text.fit(Face::Title, t("mistakes_book"), 22.0, w - 24.0);
                c.text_center(&ctx.text, Face::Title, &title, cx, y + 102.0, 22.0, ink);
                let num = n.to_string();
                c.text_center(&ctx.text, Face::Title, &num, cx, y + 162.0, 62.0, ink);
                let sub = fill("n_to_fix", &[n]);
                let sub = ctx.text.fit(Face::Bold, &sub, 15.0, w - 24.0);
                c.text_center(&ctx.text, Face::Bold, &sub, cx, y + 204.0, 15.0, alpha(ink, 0.94));
                widgets::round(ctx, c, x + 18.0, y + 230.0, w - 36.0, 30.0, 15.0, alpha(cv::WHITE, 0.22));
                let chip = ctx.text.fit(Face::Bold, t("drill_or_print"), 13.0, w - 48.0);
                c.text_center(&ctx.text, Face::Bold, &chip, cx, y + 245.0, 13.0, ink);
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
    }
}
