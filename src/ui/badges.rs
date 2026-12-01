//! The badge wall, earned and not, with the one in focus described below;
//! and a badge shown full screen, to show off or to receive a new one.

use super::app::{Ctx, Nav, Screen};
use super::canvas::{self as cv, alpha, rgb, Canvas};
use super::home::badge_key;
use super::input::Button;
use super::text::Face;
use super::widgets;
use wordbook::badges::{self, Badge, ALL};
use wordbook::i18n::{date, fill, t};

const COLS: usize = 6;

pub struct BadgeWall {
    focus: usize,
}

impl BadgeWall {
    pub fn new() -> BadgeWall {
        BadgeWall { focus: 0 }
    }
}

impl Screen for BadgeWall {
    fn update(&mut self, ctx: &mut Ctx) -> Nav {
        let i = &ctx.input;
        if i.pressed(Button::B) {
            return Nav::Pop;
        }
        let n = ALL.len();
        if i.pressed(Button::Left) && self.focus % COLS > 0 {
            self.focus -= 1;
        }
        if i.pressed(Button::Right) && self.focus % COLS < COLS - 1 && self.focus + 1 < n {
            self.focus += 1;
        }
        if i.pressed(Button::Up) && self.focus >= COLS {
            self.focus -= COLS;
        }
        if i.pressed(Button::Down) && self.focus + COLS < n {
            self.focus += COLS;
        }
        let badge = &ALL[self.focus];
        if i.pressed(Button::A) && ctx.stats.badges.contains_key(badge.id) {
            return Nav::Push(Box::new(BadgeShow::new(ctx, vec![badge.id], false)));
        }
        Nav::Stay
    }

    fn draw(&mut self, ctx: &mut Ctx, c: &Canvas) {
        widgets::title(ctx, c, t("my_badges"));
        let count = format!("{} / {}", ctx.stats.badges.len(), ALL.len());
        c.text_right(&ctx.text, Face::Title, &count, 612.0, 31.0, 18.0, cv::PURPLE);
        let col_w = 596.0 / COLS as f32;
        for (k, b) in ALL.iter().enumerate() {
            let cx = 22.0 + col_w * ((k % COLS) as f32 + 0.5);
            let top = 62.0 + (k / COLS) as f32 * 112.0;
            let focused = k == self.focus;
            let earned = ctx.stats.badges.contains_key(b.id);
            let (lift, r) = if focused { (3.0, 40.0) } else { (0.0, 38.0) };
            let cy = top + 40.0 - lift;
            c.circle(cx, cy + 4.0, r + 2.0, if focused { cv::PURPLE_DARK } else { cv::LINE });
            c.circle(cx, cy, r + 2.0, if focused { cv::PURPLE } else { cv::LINE });
            widgets::badge_disc(ctx, c, b, cx, cy, r, earned);
            let name = t(badge_key("badge_", b.id));
            let name = ctx.text.fit(Face::Bold, name, 12.5, col_w - 4.0);
            c.text_center(&ctx.text, Face::Bold, &name, cx, top + 94.0, 12.5, if earned { cv::INK } else { cv::MUTED });
        }
        self.draw_detail(ctx, c);
        let badge = &ALL[self.focus];
        if ctx.stats.badges.contains_key(badge.id) {
            widgets::hints(ctx, c, &[("A", t("show_off")), ("←→↑↓", t("choose")), ("B", t("back"))], false);
        } else {
            widgets::hints(ctx, c, &[("←→↑↓", t("choose")), ("B", t("back"))], false);
        }
    }
}

impl BadgeWall {
    fn draw_detail(&self, ctx: &mut Ctx, c: &Canvas) {
        let b = &ALL[self.focus];
        let (x, y, w, h) = (28.0, 300.0, 584.0, 108.0);
        c.fill(x, y, w, h, 24.0, cv::SURFACE);
        let earned = ctx.stats.badges.get(b.id).copied();
        widgets::badge_disc(ctx, c, b, x + 62.0, y + h / 2.0, 40.0, earned.is_some());
        let tx = x + 124.0;
        c.text_mid(&ctx.text, Face::Title, t(badge_key("badge_", b.id)), tx, y + 30.0, 23.0, cv::INK);
        c.text_mid(&ctx.text, Face::Body, t(badge_key("about_", b.id)), tx, y + 58.0, 15.0, cv::SOFT);
        match earned {
            Some(day) => {
                widgets::check(c, tx + 7.0, y + 84.0, 14.0, cv::GREEN_DARK);
                c.text_mid(&ctx.text, Face::Bold, &fill("earned_on", &[&date(day)]), tx + 20.0, y + 84.0, 14.0, cv::GREEN_DARK);
            }
            None => {
                let facts = ctx.facts();
                let (have, need) = badges::progress(b, &facts);
                widgets::bar(c, tx, y + 79.0, 220.0, 10.0, have as f32 / need.max(1) as f32, cv::YELLOW);
                c.text_mid(&ctx.text, Face::Title, &format!("{have}/{need}"), tx + 232.0, y + 84.0, 13.0, cv::MUTED);
            }
        }
    }
}

/// Badges shown one by one, full screen. New ones are received with A.
pub struct BadgeShow {
    queue: Vec<&'static str>,
    new: bool,
    shown: f64,
}

impl BadgeShow {
    pub fn new(ctx: &Ctx, queue: Vec<&'static str>, new: bool) -> BadgeShow {
        BadgeShow { queue, new, shown: ctx.time }
    }

    fn badge(&self) -> Option<&'static Badge> {
        self.queue.first().and_then(|id| badges::find(id))
    }
}

impl Screen for BadgeShow {
    fn update(&mut self, ctx: &mut Ctx) -> Nav {
        let i = &ctx.input;
        let next = i.pressed(Button::A) || i.pressed(Button::B);
        if next && ctx.time - self.shown > 0.5 {
            self.queue.remove(0);
            self.shown = ctx.time;
        }
        if self.badge().is_none() {
            return Nav::Pop;
        }
        Nav::Stay
    }

    fn draw(&mut self, ctx: &mut Ctx, c: &Canvas) {
        let Some(b) = self.badge() else { return };
        let since = (ctx.time - self.shown) as f32;
        c.fill(0.0, 0.0, cv::W, cv::H, 0.0, cv::PURPLE_DARK);
        c.circle_gradient(320.0, 182.0, 420.0, rgb(0x9a85ff), cv::PURPLE_DARK);
        widgets::rays(c, 320.0, 170.0, 0.0, 700.0, 20, ctx.time as f32 * 12.0, alpha(cv::WHITE, 0.12));
        let label = if self.new { t("new_badge") } else { t("badge_label") };
        c.text_center(&ctx.text, Face::Bold, label, 320.0, 38.0, 14.0, cv::YELLOW);
        let s = widgets::pop(since / 0.5);
        let r = 100.0 * s;
        c.circle_gradient(320.0, 170.0, r * 1.5, alpha(cv::YELLOW, 0.5), alpha(cv::YELLOW, 0.0));
        c.circle(320.0, 178.0, r, alpha(cv::BLACK, 0.2));
        c.circle(320.0, 170.0, r, cv::YELLOW);
        c.circle(320.0, 170.0, r - 10.0, rgb(b.color));
        if let Some(tex) = ctx.badge_icon(b.icon) {
            let size = r;
            c.texture_fit(&tex, 320.0 - size / 2.0, 170.0 - size / 2.0, size, size, cv::WHITE);
        }
        c.text_center(&ctx.text, Face::Title, t(badge_key("badge_", b.id)), 320.0, 315.0, 38.0, cv::WHITE);
        c.text_center(&ctx.text, Face::Body, t(badge_key("about_", b.id)), 320.0, 357.0, 17.0, alpha(cv::WHITE, 0.9));
        if let Some(&day) = ctx.stats.badges.get(b.id) {
            let line = format!("{} · {}", fill("earned_on", &[&date(day)]), t("app"));
            c.text_center(&ctx.text, Face::Body, &line, 320.0, 388.0, 14.0, alpha(cv::WHITE, 0.65));
        }
        if self.new {
            widgets::confetti(c, since);
            widgets::hints(ctx, c, &[("A", t("keep_it"))], true);
        } else {
            widgets::hints(ctx, c, &[("B", t("back"))], true);
        }
    }
}
