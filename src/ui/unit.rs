//! A unit's page: its name, the three modes and a row of its pictures.
//! Left and right choose a mode, A starts it, L and R go to the previous
//! and next unit, X opens the textbooks at this unit, B goes back. A unit
//! not downloaded yet offers its download instead.

use super::app::{Ctx, Nav, Screen};
use super::browse;
use super::canvas::{self as cv, alpha, Canvas};
use super::input::Button;
use super::learn::Learn;
use super::listen::Listen;
use super::practice::Practice;
use super::text::Face;
use super::widgets;
use raylib_sys::Color;
use wordbook::i18n::{fill, size, t};
use wordbook::lesson::Lesson;
use wordbook::tree::{self, here, unit_name, Here, Node};

pub struct UnitPage {
    unit: String,
    focus: usize,
    /// How far each mode has come forward, following the focus.
    lift: [f32; 3],
    lesson: Option<Lesson>,
    read_at: Option<u64>,
}

const MODES: [(&str, Color, Color); 3] = [
    ("listen", cv::TEAL, cv::TEAL_DARK),
    ("learn", cv::BLUE, cv::BLUE_DARK),
    ("practice", cv::PURPLE, cv::PURPLE_DARK),
];

impl UnitPage {
    pub fn new(_ctx: &Ctx, unit: &str) -> UnitPage {
        UnitPage { unit: unit.to_string(), focus: 0, lift: [1.0, 0.0, 0.0], lesson: None, read_at: None }
    }

    fn read(&mut self, ctx: &mut Ctx) {
        self.read_at = Some(ctx.status.finished);
        self.lesson = tree::unit(&ctx.tree, &self.unit)
            .map(|(b, e)| (b.clone(), e.dir.clone()))
            .and_then(|(book, dir)| ctx.lesson(&book, &dir));
    }

    fn book(&self, ctx: &Ctx) -> Option<(Node, usize)> {
        let (book, episode) = tree::unit(&ctx.tree, &self.unit)?;
        let k = book.info.episodes.iter().position(|e| e.dir == episode.dir)?;
        Some((book.clone(), k))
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
        if self.read_at != Some(ctx.status.finished) {
            self.read(ctx);
        }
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
        if i.pressed(Button::Left) {
            self.focus = self.focus.saturating_sub(1);
        } else if i.pressed(Button::Right) {
            self.focus = (self.focus + 1).min(2);
        } else if i.pressed(Button::A) {
            if here(&book, &episode) == Here::Missing {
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
        let Some((book, k)) = self.book(ctx) else { return };
        let episode = book.info.episodes[k].clone();
        let textbook = book.path.rsplit_once('/').and_then(|(p, _)| tree::find(&ctx.tree, p)).map(Node::title);
        let crumb = textbook.map(|t| format!("{t} {}", book.title())).unwrap_or_else(|| book.title());
        let crumb = ctx.text.fit(Face::Bold, &crumb, 16.0, 440.0);
        c.text_mid(&ctx.text, Face::Bold, &crumb, 24.0, 29.0, 16.0, cv::MUTED);
        let chip = t("pick_textbook");
        let cw = ctx.text.measure(Face::Bold, chip, 15.0) + 48.0;
        widgets::round(ctx, c, 616.0 - cw, 12.0, cw, 34.0, 17.0, cv::SURFACE);
        widgets::glyph(ctx, c, "X", 621.0 - cw, 29.0);
        c.text_mid(&ctx.text, Face::Bold, chip, 652.0 - cw, 29.0, 15.0, cv::PURPLE_DARK);

        // The unit's name, with its neighbours on L and R.
        let label = if episode.label.is_empty() { episode.group.clone() } else { episode.label.clone() };
        c.text_center(&ctx.text, Face::Bold, &label, cv::W / 2.0, 82.0, 18.0, cv::PURPLE);
        let title = ctx.text.fit(Face::Title, &episode.title, 32.0, 380.0);
        c.text_center(&ctx.text, Face::Title, &title, cv::W / 2.0, 116.0, 32.0, cv::INK);
        if k > 0 {
            let prev = ctx.text.fit(Face::Bold, unit_name(&book.info.episodes[k - 1]), 14.0, 90.0);
            let w = widgets::glyph(ctx, c, "L", 22.0, 102.0);
            c.text_mid(&ctx.text, Face::Bold, &prev, 28.0 + w, 102.0, 14.0, cv::MUTED);
        }
        if k + 1 < book.info.episodes.len() {
            let next = ctx.text.fit(Face::Bold, unit_name(&book.info.episodes[k + 1]), 14.0, 90.0);
            let x = c.text_right(&ctx.text, Face::Bold, &next, 592.0, 102.0, 14.0, cv::MUTED);
            let _ = x;
            widgets::glyph(ctx, c, "R", 600.0, 102.0);
        }

        let state = here(&book, &episode);
        let ready = state != Here::Missing;
        let words = self.lesson.as_ref().map_or(episode.words as usize, |l| l.words.len());
        let noun = if self.lesson.as_ref().is_some_and(Lesson::chinese) { "n_chars" } else { "n_words" };
        let (seen, learned) = self.lesson.as_ref().map_or((0, 0), |l| {
            (
                l.words.iter().filter(|w| ctx.progress.seen(&w.id)).count(),
                l.words.iter().filter(|w| ctx.progress.learned(&w.id)).count(),
            )
        });
        let subs = [
            fill(noun, &[&words]),
            if seen > 0 { fill("seen_of", &[&seen, &words]) } else { t("not_seen").to_string() },
            if learned > 0 { fill("learned_of", &[&learned, &words]) } else { t("not_practised").to_string() },
        ];
        // The modes, as the prototype: resting ones smaller and faded, the
        // chosen one raised with a white gap and a ring round it and its edge.
        let mut order = [0usize, 1, 2];
        order.sort_by(|a, b| self.lift[*a].total_cmp(&self.lift[*b]));
        for m in order {
            let (key, color, dark) = MODES[m];
            let lift = if ready { self.lift[m] } else { 0.0 };
            let (w, h, r) = (176.0, 196.0, 30.0);
            let cx = 124.0 + m as f32 * 196.0;
            let (x, y) = (cx - w / 2.0, 156.0);
            let c = &c.zoomed(0.94 + 0.09 * lift, cx, y + h / 2.0, -4.0 * lift);
            let (color, dark) = if ready { (color, dark) } else { (cv::rgb(0x9a98a8), cv::rgb(0x76748a)) };
            let depth = 7.0 + 2.0 * lift;
            if lift > 0.01 {
                widgets::round(ctx, c, x - 9.0, y - 9.0, w + 18.0, h + depth + 18.0, r + 9.0, cv::faded(color, lift));
                widgets::round(ctx, c, x - 5.0, y - 5.0, w + 10.0, h + depth + 10.0, r + 5.0, cv::WHITE);
            }
            widgets::round(ctx, c, x, y, w, h + depth, r, dark);
            widgets::round(ctx, c, x, y, w, h, r, color);
            let icon_y = y + 62.0;
            match m {
                0 => widgets::headphones(c, cx, icon_y, 68.0, cv::WHITE),
                1 => widgets::cards(c, cx, icon_y, 68.0, cv::WHITE, color),
                _ => widgets::keyboard(c, cx, icon_y, 68.0, cv::WHITE, color),
            }
            widgets::spaced(ctx, c, Face::Title, t(key), (cx, y + 126.0), 34.0, 3.0, true, cv::WHITE);
            c.text_center(&ctx.text, Face::Bold, &subs[m], cx, y + 162.0, 15.0, alpha(cv::WHITE, 0.92));
            let veil = if ready { 0.3 * (1.0 - lift) } else { 0.72 };
            if veil > 0.005 {
                widgets::round(ctx, c, x, y, w, h + depth, r, alpha(cv::WHITE, veil));
            }
        }

        if let Some(lesson) = &self.lesson {
            let pics: Vec<_> = lesson.words.iter().filter_map(|w| w.image.clone()).take(9).collect();
            let total = pics.len() as f32 * 46.0 + (pics.len() as f32 - 1.0).max(0.0) * 9.0;
            for (n, pic) in pics.iter().enumerate() {
                let x = (cv::W - total) / 2.0 + n as f32 * 55.0;
                widgets::round(ctx, c, x, 374.0, 46.0, 46.0, 13.0, cv::LINE);
                widgets::photo(ctx, c, Some(pic), (x + 2.0, 376.0, 42.0, 42.0), 11.0);
            }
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
        let a = if ready { t("start_mode") } else { t("download") };
        widgets::hints(
            ctx,
            c,
            &[
                ("A", a),
                ("←→", t("choose")),
                ("L", t("prev_unit")),
                ("R", t("next_unit")),
                ("X", t("pick_textbook")),
                ("B", t("back")),
            ],
            false,
        );
    }
}
