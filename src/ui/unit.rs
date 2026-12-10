//! A unit's page: its name, the three ways to learn it (Listen, Learn,
//! Practice), a row of its pictures ringed in each word's level colour, and
//! a line counting the unit's words at each level. Left and right choose a
//! mode, A starts it, Y prints a portrait A4 worksheet (when downloaded), L
//! and R go to the previous and next unit, X opens the textbooks at this
//! unit, B goes back. A unit not downloaded yet offers its download instead.
//! Reviewing what is due happens only in Review today, on the start page.

use super::app::{Ctx, Nav, Screen};
use super::browse;
use super::canvas::{self as cv, alpha, Canvas};
use super::input::Button;
use super::learn::Learn;
use super::listen::Listen;
use super::practice::Practice;
use super::print::PrintDialog;
use super::text::Face;
use super::widgets;
use raylib_sys::Color;
use wordbook::i18n::{fill, size, t};
use wordbook::lesson::Lesson;
use wordbook::memory::{Level, LevelCounts};
use wordbook::tree::{self, here, unit_name, Here, Node};

pub struct UnitPage {
    unit: String,
    focus: usize,
    /// How far each mode has come forward, following the focus.
    lift: [f32; 3],
    lesson: Option<Lesson>,
    ready: bool,
    seen: usize,
    counts: LevelCounts,
    read_at: Option<(u64, u64)>,
    stats_rev: Option<u64>,
}

const MODES: [(&str, Color, Color); 3] = [
    ("listen", cv::TEAL, cv::TEAL_DARK),
    ("learn", cv::BLUE, cv::BLUE_DARK),
    ("practice", cv::PURPLE, cv::PURPLE_DARK),
];

/// The mode cards: their size, the gap between them, and their top-left corner.
const CARD: f32 = 180.0;
const CARD_GAP: f32 = 16.0;
const CARDS_X: f32 = (cv::W - (3.0 * CARD + 2.0 * CARD_GAP)) / 2.0;
const CARDS_Y: f32 = 138.0;
/// The top of the picture row and of the level line under it.
const PICS_Y: f32 = 352.0;
const STATUS_Y: f32 = 410.0;
/// At most this many pictures, then a `+k`.
const MAX_PICS: usize = 9;

impl UnitPage {
    pub fn new(_ctx: &Ctx, unit: &str) -> UnitPage {
        UnitPage {
            unit: unit.to_string(),
            focus: 0,
            lift: [1.0, 0.0, 0.0],
            lesson: None,
            ready: false,
            seen: 0,
            counts: LevelCounts::default(),
            read_at: None,
            stats_rev: None,
        }
    }

    fn read(&mut self, ctx: &mut Ctx) {
        self.read_at = Some((ctx.tree_rev, ctx.status.finished));
        let found = tree::unit(&ctx.tree, &self.unit).map(|(b, e)| (b.clone(), e.clone()));
        self.ready = found.as_ref().is_some_and(|(b, e)| here(b, e) != Here::Missing);
        self.lesson = found.and_then(|(book, ep)| ctx.lesson(&book, &ep.dir));
        self.stats_rev = None;
        self.refresh_stats(ctx);
    }

    fn refresh_stats(&mut self, ctx: &Ctx) {
        if self.stats_rev == Some(ctx.progress.rev()) {
            return;
        }
        self.stats_rev = Some(ctx.progress.rev());
        self.seen = self.lesson.as_ref().map_or(0, |l| l.words.iter().filter(|w| ctx.progress.seen(&w.id)).count());
        self.counts = self
            .lesson
            .as_ref()
            .map(|l| LevelCounts::of(&ctx.progress, l.words.iter().map(|w| w.id.as_str())))
            .unwrap_or_default();
    }

    fn book(&self, ctx: &Ctx) -> Option<(Node, usize)> {
        let (book, episode) = tree::unit(&ctx.tree, &self.unit)?;
        let k = book.info.episodes.iter().position(|e| e.dir == episode.dir)?;
        Some((book.clone(), k))
    }

    /// The line under the pictures: how many of the unit's words are at each
    /// level, the empty ones left out, after a check when no new word is left.
    fn draw_levels(&self, ctx: &Ctx, c: &Canvas, counts: &LevelCounts, has_next: bool) {
        let cy = STATUS_Y + 8.0;
        let size = 13.0;
        let done =
            (counts.new == 0 && counts.total() > 0)
                .then(|| if has_next { t("unit_done_next") } else { t("unit_done") });
        let parts: Vec<(Level, String)> = Level::SHOWN
            .iter()
            .filter(|l| counts.get(**l) > 0)
            .map(|l| (*l, format!("{} {}", widgets::level_name(*l), counts.get(*l))))
            .collect();
        let gap = 14.0;
        let dot = 9.0;
        let done_w = done.map_or(0.0, |d| 17.0 + ctx.text.measure(Face::Bold, d, size) + gap);
        let parts_w: f32 = parts.iter().map(|(_, s)| dot + 5.0 + ctx.text.measure(Face::Body, s, size)).sum::<f32>()
            + gap * (parts.len() as f32 - 1.0).max(0.0);
        let mut x = (cv::W - done_w - parts_w) / 2.0;
        // Pass 1: check mark + all level dots in ShapeAtlas.
        let mut sx = x;
        if done.is_some() {
            widgets::check(c, sx + 6.0, cy, 15.0, cv::GREEN_DARK);
            sx += done_w;
        }
        for (level, label) in &parts {
            c.circle(sx + dot / 2.0, cy, dot / 2.0, widgets::level_color(*level));
            sx += dot + 5.0 + ctx.text.measure(Face::Body, label, size) + gap;
        }
        // Pass 2: all text labels in FontAtlas.
        if let Some(done) = done {
            x += 17.0;
            x += c.text_mid(&ctx.text, Face::Bold, done, x, cy, size, cv::GREEN_DARK) + gap;
        }
        for (_, label) in parts {
            x += dot + 5.0;
            x += c.text_mid(&ctx.text, Face::Body, &label, x, cy, size, cv::SOFT) + gap;
        }
    }

    fn go_to(&mut self, ctx: &mut Ctx, book: &Node, k: usize) {
        self.unit = format!("{}/{}", book.path, book.info.episodes[k].dir);
        ctx.settings.unit = Some(self.unit.clone());
        ctx.save_settings();
        self.read(ctx);
    }
}

impl Screen for UnitPage {
    fn update(&mut self, ctx: &mut Ctx) -> Nav {
        if self.read_at != Some((ctx.tree_rev, ctx.status.finished)) {
            self.read(ctx);
        }
        self.refresh_stats(ctx);
        let Some((book, k)) = self.book(ctx) else { return Nav::Pop };
        let episode = book.info.episodes[k].clone();
        let follow = 1.0 - (-ctx.dt * 20.0).exp();
        for (m, lift) in self.lift.iter_mut().enumerate() {
            *lift += (if m == self.focus { 1.0 } else { 0.0 } - *lift) * follow;
        }
        let i = &ctx.input;
        if i.pressed(Button::B) {
            return Nav::Pop;
        }
        if i.pressed(Button::X) {
            return Nav::PushAll(browse::stack_to(ctx, &self.unit));
        }
        if i.pressed(Button::L) && k > 0 {
            self.go_to(ctx, &book, k - 1);
            return Nav::Stay;
        }
        if i.pressed(Button::R) && k + 1 < book.info.episodes.len() {
            self.go_to(ctx, &book, k + 1);
            return Nav::Stay;
        }
        if i.pressed(Button::Y) && self.ready {
            if let Some(lesson) = self.lesson.clone() {
                let textbook = book.path.rsplit_once('/').and_then(|(p, _)| tree::find(&ctx.tree, p)).map(Node::title);
                let book_lbl = textbook.map(|t| format!("{t} {}", book.title())).unwrap_or_else(|| book.title());
                let sheet_title = format!("{book_lbl} · {}", unit_name(&episode));
                let slug = format!("{}-{}", book.info.id, episode.dir);
                return Nav::Push(Box::new(PrintDialog::for_unit(ctx, sheet_title, slug, lesson)));
            }
        }
        if i.pressed(Button::Left) {
            self.focus = self.focus.saturating_sub(1);
        } else if i.pressed(Button::Right) {
            self.focus = (self.focus + 1).min(MODES.len() - 1);
        } else if i.pressed(Button::A) {
            if !self.ready {
                ctx.download_unit(&book.path, &episode.dir);
                return Nav::Stay;
            }
            let Some(lesson) = self.lesson.clone() else {
                ctx.toast(t("broken"));
                return Nav::Stay;
            };
            return Nav::Push(match self.focus {
                0 => Box::new(Listen::new(ctx, lesson)),
                1 => Box::new(Learn::new(ctx, lesson)),
                _ => Box::new(Practice::new(ctx, lesson)),
            });
        }
        Nav::Stay
    }

    fn resume(&mut self, ctx: &mut Ctx) {
        self.read(ctx);
    }

    fn draw(&mut self, ctx: &mut Ctx, c: &Canvas) {
        if self.read_at != Some((ctx.tree_rev, ctx.status.finished)) {
            self.read(ctx);
        }
        self.refresh_stats(ctx);
        let Some((book, k)) = self.book(ctx) else { return };
        let episode = book.info.episodes[k].clone();
        let (cl, cr) = c.content_x(920.0);
        let textbook = book.path.rsplit_once('/').and_then(|(p, _)| tree::find(&ctx.tree, p)).map(Node::title);
        let crumb = textbook.map(|t| format!("{t} {}", book.title())).unwrap_or_else(|| book.title());
        let chip = t("pick_textbook");
        let cw = ctx.text.measure(Face::Bold, chip, 15.0) + 48.0;
        let rx = cr - 24.0;
        let lx = cl + 24.0;
        let crumb = ctx.text.fit(Face::Bold, &crumb, 16.0, (rx - cw - 16.0 - lx).max(200.0));
        c.text_mid(&ctx.text, Face::Bold, &crumb, lx, 29.0, 16.0, cv::MUTED);
        widgets::round(ctx, c, rx - cw, 12.0, cw, 34.0, 17.0, cv::SURFACE);
        widgets::glyph(ctx, c, "X", rx - cw + 8.0, 29.0);
        c.text_mid(&ctx.text, Face::Bold, chip, rx - cw + 38.0, 29.0, 15.0, cv::SOFT);

        let name = unit_name(&episode);
        let title = if episode.extra.label.is_empty() || episode.title.is_empty() {
            String::new()
        } else {
            episode.title.clone()
        };
        if title.is_empty() {
            let label = ctx.text.fit(Face::Title, name, 34.0, 580.0);
            c.text_center(&ctx.text, Face::Title, &label, cv::W / 2.0, 92.0, 34.0, cv::INK);
        } else {
            c.text_center(&ctx.text, Face::Bold, name, cv::W / 2.0, 70.0, 16.0, cv::MUTED);
            let title = ctx.text.fit(Face::Title, &title, 34.0, 580.0);
            c.text_center(&ctx.text, Face::Title, &title, cv::W / 2.0, 102.0, 34.0, cv::INK);
        }

        let ready = self.ready;
        let words = self.lesson.as_ref().map_or(episode.extra.words as usize, |l| l.words.len());
        let chinese = self.lesson.as_ref().is_some_and(Lesson::chinese);
        let noun = if chinese { "n_chars" } else { "n_words" };
        let seen = self.seen;
        let counts = self.counts;
        let subs = [
            fill(noun, &[&words]),
            if seen > 0 {
                fill("seen_of", &[&seen, &words])
            } else if !chinese {
                t("learn_phonics_sub").to_string()
            } else {
                t("not_seen").to_string()
            },
            if counts.new > 0 { fill("new_left", &[&counts.new]) } else { t("no_new_left").to_string() },
        ];

        // Three square mode cards, the chosen one lifted forward.
        let mut order: [usize; 3] = [0, 1, 2];
        order.sort_by(|a, b| self.lift[*a].total_cmp(&self.lift[*b]));
        for m in order {
            let (key, color, dark) = MODES[m];
            let lift = if ready { self.lift[m] } else { 0.0 };
            let (w, h, r) = (CARD, CARD, 24.0);
            let (x, y) = (CARDS_X + m as f32 * (CARD + CARD_GAP), CARDS_Y);
            let cx = x + w / 2.0;
            let c = &c.zoomed(0.97 + 0.06 * lift, cx, y + h / 2.0, -4.0 * lift);
            let (color, dark) = if ready { (color, dark) } else { (cv::rgb(0x9a98a8), cv::rgb(0x76748a)) };
            let depth = 6.0;
            if lift > 0.01 {
                widgets::round(
                    ctx,
                    c,
                    x - 8.5,
                    y - 8.5,
                    w + 17.0,
                    h + depth + 17.0,
                    r + 8.5,
                    cv::faded(color, 0.72 * lift),
                );
                widgets::round(ctx, c, x - 4.0, y - 4.0, w + 8.0, h + depth + 8.0, r + 4.0, cv::WHITE);
            }
            widgets::round(ctx, c, x, y, w, h + depth, r, dark);
            widgets::round(ctx, c, x, y, w, h, r, color);
            let icon_y = y + 56.0;
            match m {
                0 => widgets::headphones(c, cx, icon_y, 54.0, cv::WHITE),
                1 => widgets::cards(c, cx, icon_y, 54.0, cv::WHITE, color),
                _ => widgets::keyboard(c, cx, icon_y, 54.0, cv::WHITE, color),
            }
            let title_lbl = t(key);
            let title_sz = widgets::fit_size(&ctx.text, Face::Title, title_lbl, 27.0, 18.0, w - 20.0);
            c.text_center(&ctx.text, Face::Title, title_lbl, cx, y + 109.0, title_sz, cv::WHITE);
            let sub = ctx.text.fit(Face::Bold, &subs[m], 13.5, w - 20.0);
            c.text_center(&ctx.text, Face::Bold, &sub, cx, y + 144.0, 13.5, alpha(cv::WHITE, 0.92));
            let veil = if ready { 0.18 * (1.0 - lift) } else { 0.72 };
            if veil > 0.005 {
                widgets::round(ctx, c, x, y, w, h + depth, r, alpha(cv::WHITE, veil));
            }
        }

        if let Some(lesson) = &self.lesson {
            // The first pictures, each ringed in its word's level colour, then how many more.
            // Pass 1: all level rings in one ShapeAtlas batch; Pass 2: all photos.
            let shown = lesson.words.len().min(MAX_PICS);
            let more = lesson.words.len() - shown;
            let slots = shown + usize::from(more > 0);
            let (size, gap) = (46.0, 9.0);
            let total = slots as f32 * size + (slots as f32 - 1.0).max(0.0) * gap;
            let x0 = (cv::W - total) / 2.0;
            for (n, word) in lesson.words.iter().take(shown).enumerate() {
                let at = (x0 + n as f32 * (size + gap), PICS_Y, size, size);
                let level = ctx.progress.level(&word.id);
                widgets::level_ring(ctx, c, at, 13.0, 3.0, level);
            }
            for (n, word) in lesson.words.iter().take(shown).enumerate() {
                let at = (x0 + n as f32 * (size + gap), PICS_Y, size, size);
                widgets::photo(ctx, c, word.image.as_deref(), at, 13.0);
            }
            if more > 0 {
                let cx = x0 + shown as f32 * (size + gap) + size / 2.0;
                let label = format!("+{more}");
                c.text_center(&ctx.text, Face::Title, &label, cx, PICS_Y + size / 2.0, 15.0, cv::MUTED);
            }
            self.draw_levels(ctx, c, &counts, k + 1 < book.info.episodes.len());
        }

        if !ready {
            let (x, y, w, h) = (150.0, 196.0, 340.0, 116.0);
            widgets::soft_shadow(ctx, c, (x, y, w, h), 24.0, 12.0, 34.0, alpha(cv::INK, 0.2));
            widgets::round(ctx, c, x, y, w, h, 24.0, cv::WHITE);
            match ctx.status.wanted(&book.path, &episode.dir) {
                Some(p) => {
                    c.text_center(&ctx.text, Face::Title, t("downloading"), cv::W / 2.0, y + 40.0, 22.0, cv::INK);
                    widgets::bar(c, x + 60.0, y + 70.0, w - 120.0, 12.0, p.unwrap_or(0.0), cv::PURPLE);
                }
                None => {
                    c.text_center(&ctx.text, Face::Title, t("unit_missing"), cv::W / 2.0, y + 40.0, 22.0, cv::INK);
                    let s = format!("{} · {}", t("download"), size(episode.size()));
                    let sw = ctx.text.measure(Face::Bold, &s, 17.0) + 26.0;
                    let gx = (cv::W - sw) / 2.0;
                    widgets::glyph(ctx, c, "A", gx, y + 80.0);
                    c.text_mid(&ctx.text, Face::Bold, &s, gx + 26.0, y + 80.0, 17.0, cv::SOFT);
                }
            }
        }

        if ready {
            widgets::hints(
                ctx,
                c,
                &[
                    ("A", t("start_mode")),
                    ("←→", t("choose")),
                    ("Y", t("print_sheet")),
                    ("L/R", t("switch_unit")),
                    ("X", t("pick_textbook")),
                    ("B", t("back")),
                ],
                false,
            );
        } else {
            widgets::hints(
                ctx,
                c,
                &[("A", t("download")), ("L/R", t("switch_unit")), ("X", t("pick_textbook")), ("B", t("back"))],
                false,
            );
        }
    }
}
