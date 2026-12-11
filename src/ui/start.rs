//! The start page answers what to do today. Its tiles come in a fixed order
//! and stay once they have appeared: Review today (from the first spelling
//! record on; amber while words are due, green when today's are done),
//! Continue with the unit being learned, the Mistakes Book (from the first
//! mistake on), then the languages to learn, all on the 3D perspective
//! shelf. The app opens on Review today when words are due, else on
//! Continue, else on the first language; coming back keeps the chosen tile.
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
use wordbook::memory::LevelCounts;
use wordbook::tree::{self, Node};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Tile {
    Review,
    Continue(String),
    Mistakes,
    Language(String),
}

/// The numbers the Review today and Mistakes tiles show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Counts {
    due: usize,
    tomorrow: usize,
    mistakes: usize,
}

/// What Continue shows, read when the tree or the progress may have changed.
#[derive(Default, PartialEq, Eq)]
struct Current {
    label: String,
    title: String,
    book: String,
    images: Vec<PathBuf>,
    levels: LevelCounts,
    words: usize,
}

/// Cheap revision stamp checked once per frame before rescanning progress/tree.
type Stamp = (u64, u64, i64, Option<String>);

pub struct Start {
    row: Shelf,
    // Only bake visible tiles, including their focus ring, before drawing the main frame.
    faces: HashMap<usize, (bool, u64, u64, Target)>,
    face_pool: Vec<Target>,
    current: Option<Current>,
    counts: Counts,
    mastered_total: usize,
    read_at: Option<Stamp>,
    /// The tiles as last laid out, to keep the chosen one when others appear.
    shown: Vec<Tile>,
}

const FACE_POOL_MAX: usize = 6;

/// The middle of the row of tiles, and their height.
const ROW_Y: f32 = 228.0;
const TILE_H: f32 = 280.0;
const RADIUS: f32 = 28.0;
const PAD: f32 = 30.0;
const EDGE: f32 = 8.0;
const AMBER: raylib_sys::Color = cv::rgb(0xf59e0b);
const AMBER_DARK: raylib_sys::Color = cv::rgb(0xd97706);

impl Start {
    /// The start page as the app opens it, on the tile for what to do first.
    pub fn new(ctx: &Ctx) -> Start {
        let tiles = Self::tiles(ctx);
        let counts = Self::counts(ctx);
        let focus = launch_focus(&tiles, &counts);
        Start {
            row: Shelf::new(focus),
            faces: HashMap::new(),
            face_pool: Vec::new(),
            current: None,
            counts,
            mastered_total: ctx.progress.mastered_count(),
            read_at: None,
            shown: tiles,
        }
    }

    fn counts(ctx: &Ctx) -> Counts {
        let today = ctx.today;
        Counts {
            due: ctx.index.due_count(&ctx.progress, today),
            tomorrow: ctx.index.due_on(&ctx.progress, today + 1),
            mistakes: ctx.index.mistake_count(&ctx.progress),
        }
    }

    fn stamp(ctx: &Ctx) -> Stamp {
        (ctx.tree_rev, ctx.progress.rev(), ctx.today, ctx.settings.unit.clone())
    }

    /// The tiles in their fixed order, each once it has a reason to be there.
    fn tiles(ctx: &Ctx) -> Vec<Tile> {
        let mut tiles = Vec::new();
        if ctx.progress.has_history() {
            tiles.push(Tile::Review);
        }
        if let Some(unit) = ctx.settings.unit.as_ref().filter(|u| tree::unit(&ctx.tree, u).is_some()) {
            tiles.push(Tile::Continue(unit.clone()));
        }
        if ctx.progress.ever_mistaken() {
            tiles.push(Tile::Mistakes);
        }
        tiles.extend(ctx.tree.iter().map(|n| Tile::Language(n.path.clone())));
        tiles
    }

    fn recycle_faces(&mut self) {
        for (_, (_, _, _, target)) in self.faces.drain() {
            if self.face_pool.len() < FACE_POOL_MAX {
                self.face_pool.push(target);
            }
        }
    }

    /// Keeps the chosen tile chosen when tiles appear or go, or chooses as
    /// the app opens when there were none.
    fn follow(&mut self, tiles: Vec<Tile>) {
        let chosen = self.shown.get(self.row.focus).cloned();
        let focus = match chosen {
            Some(tile) => {
                tiles.iter().position(|t| *t == tile).unwrap_or(self.row.focus.min(tiles.len().saturating_sub(1)))
            }
            None => launch_focus(&tiles, &self.counts),
        };
        self.row.jump(focus);
        self.shown = tiles;
        self.recycle_faces();
    }

    fn read_current(&mut self, ctx: &mut Ctx) {
        let stamp = Self::stamp(ctx);
        let next_counts = Self::counts(ctx);
        let next_mastered = ctx.progress.mastered_count();
        let next_tiles = Self::tiles(ctx);
        let tiles_changed = next_tiles != self.shown;
        let counts_changed = next_counts != self.counts || next_mastered != self.mastered_total;
        self.counts = next_counts;
        self.mastered_total = next_mastered;
        if tiles_changed {
            self.follow(next_tiles);
        }
        self.read_at = Some(stamp);
        let next_current = ctx.settings.unit.clone().and_then(|path| {
            let (book, episode) = tree::unit(&ctx.tree, &path).map(|(b, e)| (b.clone(), e.clone()))?;
            let lesson = ctx.lesson(&book, &episode.dir);
            let parent = book.path.rsplit_once('/').and_then(|(p, _)| tree::find(&ctx.tree, p)).map(Node::title);
            let mut current = Current {
                label: if episode.extra.label.is_empty() {
                    episode.extra.group.clone()
                } else {
                    episode.extra.label.clone()
                },
                title: episode.title.clone(),
                book: parent.map(|p| format!("{p} {}", book.title())).unwrap_or_else(|| book.title()),
                words: episode.extra.words as usize,
                ..Current::default()
            };
            if let Some(lesson) = lesson {
                current.words = lesson.words.len();
                current.levels = LevelCounts::of(&ctx.progress, lesson.words.iter().map(|w| w.id.as_str()));
                current.images = lesson.words.iter().filter_map(|w| w.image.clone()).take(3).collect();
            } else {
                current.levels.new = current.words;
            }
            Some(current)
        });
        let current_changed = next_current != self.current;
        self.current = next_current;
        if counts_changed || current_changed {
            self.recycle_faces();
        }
    }
}

/// Where the app opens: Review today when words are due, else Continue, else the first language.
fn launch_focus(tiles: &[Tile], counts: &Counts) -> usize {
    let review = tiles.iter().position(|t| *t == Tile::Review).filter(|_| counts.due > 0);
    review
        .or_else(|| tiles.iter().position(|t| matches!(t, Tile::Continue(_))))
        .or_else(|| tiles.iter().position(|t| matches!(t, Tile::Language(_))))
        .unwrap_or(0)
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
        Tile::Review | Tile::Mistakes => 176.0,
        Tile::Language(_) => 150.0,
    }
}

impl Screen for Start {
    fn update(&mut self, ctx: &mut Ctx) -> Nav {
        if self.read_at.as_ref() != Some(&Self::stamp(ctx)) {
            self.read_current(ctx);
        }
        let tiles = self.shown.clone();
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
                Tile::Review => return Nav::Push(Box::new(Review::new(ctx))),
                Tile::Continue(unit) => return Nav::Push(Box::new(UnitPage::new(ctx, unit))),
                Tile::Mistakes => return Nav::Push(Box::new(Mistakes::new(ctx))),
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
        let tiles = self.shown.clone();
        let view_w = Canvas::now().view_w();
        self.row.prepare(tiles.len(), view_w);
        let mut faces = std::mem::take(&mut self.faces);
        let mut pool = std::mem::take(&mut self.face_pool);
        let mut kept = HashMap::with_capacity(faces.len());
        for (index, entry) in faces.drain() {
            if self.row.visible.iter().any(|(i, _)| *i == index) {
                kept.insert(index, entry);
            } else if pool.len() < FACE_POOL_MAX {
                pool.push(entry.3);
            }
        }
        faces = kept;
        let canvas = Canvas::for_target(ctx.px);
        let font_gen = ctx.text.generation();
        let tree_rev = ctx.tree_rev;
        for &(index, _) in &self.row.visible {
            let tile = &tiles[index];
            let size = (ctx.pixels(tile_width(tile) + 2.0 * PAD), ctx.pixels(TILE_H + EDGE + 2.0 * PAD));
            let focused = index == self.row.focus;
            if faces.get(&index).is_some_and(|(active, tr, fg, target)| {
                *active == focused && *tr == tree_rev && *fg == font_gen && target.size() == size
            }) {
                continue;
            }
            let take_from_pool = |pool: &mut Vec<Target>| -> Target {
                if let Some(pos) = pool.iter().position(|t| t.size() == size) {
                    pool.swap_remove(pos)
                } else {
                    Target::new(size.0, size.1)
                }
            };
            let (active, tr, fg, target) =
                faces.entry(index).or_insert_with(|| (focused, tree_rev, font_gen, take_from_pool(&mut pool)));
            if target.size() != size {
                let old = std::mem::replace(target, take_from_pool(&mut pool));
                if pool.len() < FACE_POOL_MAX {
                    pool.push(old);
                }
            }
            target.paint(|| self.draw_tile(ctx, &canvas, tile, focused));
            *active = focused;
            *tr = tree_rev;
            *fg = font_gen;
        }
        self.faces = faces;
        self.face_pool = pool;
    }

    fn draw(&mut self, ctx: &mut Ctx, c: &Canvas) {
        let (cl, cr) = c.content_x(920.0);
        // The app's name and how many words are mastered (shapes batched before text).
        let score = fill("mastered_total", &[&self.mastered_total]);
        let sw = ctx.text.measure(Face::Bold, &score, 15.0) + 52.0;
        let rx = cr - 24.0;
        let lx = cl + 24.0;
        widgets::round(ctx, c, lx, 12.0, 34.0, 34.0, 10.0, cv::PURPLE);
        widgets::cards(c, lx + 17.0, 30.0, 22.0, cv::WHITE, cv::PURPLE);
        widgets::round(ctx, c, rx - sw, 12.0, sw, 34.0, 17.0, cv::rgb(0xfef3c7));
        widgets::star(c, rx - sw + 14.0, 29.0, 9.0, cv::YELLOW);
        c.text_mid(&ctx.text, Face::Title, t("app"), lx + 44.0, 29.0, 23.0, cv::INK);
        c.text_mid(&ctx.text, Face::Bold, &score, rx - sw + 30.0, 29.0, 15.0, cv::rgb(0x92400e));

        let tiles = self.shown.clone();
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
            if let Some((_, _, _, target)) = self.faces.get(&i) {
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
        let counts = self.counts;
        let (color, dark) = match tile {
            Tile::Review if counts.due > 0 => (AMBER, AMBER_DARK),
            Tile::Review => (cv::GREEN, cv::GREEN_DARK),
            Tile::Continue(_) => (cv::PURPLE, cv::PURPLE_DARK),
            Tile::Mistakes => (cv::CORAL, cv::CORAL_DARK),
            Tile::Language(path) => {
                let color = tree::find(&ctx.tree, path)
                    .and_then(|n| cv::parse(n.info.extra.color.as_deref()))
                    .unwrap_or(cv::BLUE);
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
        let cx = x + w / 2.0;
        // A small tile: its icon on a white disc, title, big number, line and chip.
        let small = |ctx: &mut Ctx, title: &str, big: Option<String>, sub: String, chip: &str| {
            let title = ctx.text.fit(Face::Title, title, 22.0, w - 24.0);
            c.text_center(&ctx.text, Face::Title, &title, cx, y + 102.0, 22.0, ink);
            match big {
                Some(num) => c.text_center(&ctx.text, Face::Title, &num, cx, y + 162.0, 62.0, ink),
                None => widgets::check(c, cx, y + 160.0, 64.0, ink),
            }
            let sub = ctx.text.fit(Face::Bold, &sub, 15.0, w - 24.0);
            c.text_center(&ctx.text, Face::Bold, &sub, cx, y + 204.0, 15.0, alpha(ink, 0.94));
            widgets::round(ctx, c, x + 18.0, y + 230.0, w - 36.0, 30.0, 15.0, alpha(cv::WHITE, 0.22));
            let chip = ctx.text.fit(Face::Bold, chip, 13.0, w - 48.0);
            c.text_center(&ctx.text, Face::Bold, &chip, cx, y + 245.0, 13.0, ink);
        };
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
                    let bar_w = 104.0;
                    widgets::level_bar(c, (x + 20.0, y + 251.0, bar_w, 9.0), &cur.levels, Some(color));
                    let mastered = fill("mastered_of", &[&cur.levels.mastered, &cur.words]);
                    let mastered = ctx.text.fit(Face::Bold, &mastered, 14.0, w - 50.0 - bar_w);
                    c.text_mid(&ctx.text, Face::Bold, &mastered, x + 30.0 + bar_w, y + 255.5, 14.0, ink);
                }
            }
            Tile::Review if counts.due > 0 => {
                widgets::disc(ctx, c, cx, y + 54.0, 25.0, cv::WHITE);
                widgets::memory_icon(c, cx + 2.0, y + 54.0, 30.0, color, cv::WHITE);
                small(
                    ctx,
                    t("review_today"),
                    Some(counts.due.to_string()),
                    fill("n_due", &[&counts.due]),
                    t("by_boxes"),
                );
            }
            Tile::Review => {
                widgets::disc(ctx, c, cx, y + 54.0, 25.0, cv::WHITE);
                widgets::check(c, cx, y + 55.0, 30.0, color);
                small(ctx, t("review_today"), None, fill("n_tomorrow", &[&counts.tomorrow]), t("review_done"));
            }
            Tile::Mistakes => {
                widgets::disc(ctx, c, cx, y + 54.0, 25.0, cv::WHITE);
                widgets::mistake_icon(c, cx, y + 54.0, 30.0, color, cv::WHITE);
                let n = counts.mistakes;
                let sub = if n > 0 { fill("n_to_fix", &[&n]) } else { t("mistakes_clear").to_string() };
                small(ctx, t("mistakes_book"), Some(n.to_string()), sub, t("cards_or_print"));
            }
            Tile::Language(path) => {
                if let Some(node) = tree::find(&ctx.tree, path) {
                    c.text_center(&ctx.text, Face::Title, &glyph(node), cx, y + 108.0, 72.0, ink);
                    widgets::spaced(ctx, c, Face::Title, &node.title(), (cx, y + 179.0), 32.0, 3.0, true, ink);
                    let n = fill("n_textbooks", &[&textbooks(node)]);
                    c.text_center(&ctx.text, Face::Bold, &n, cx, y + 212.0, 15.0, alpha(ink, 0.9));
                }
            }
        }
    }
}
