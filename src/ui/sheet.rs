//! A sheet sliding up from the bottom with a title and a list of choices,
//! the current one ticked. Up and down move, A chooses, B closes.

use super::app::Ctx;
use super::canvas::{self as cv, alpha, Canvas};
use super::input::Button;
use super::text::Face;
use super::widgets;
use wordbook::i18n::t;

const ROW: f32 = 46.0;
const GAP: f32 = 7.0;
const VISIBLE: usize = 6;

pub struct Item {
    pub title: String,
    pub sub: String,
    /// Shown but not chosen.
    pub off: bool,
}

impl Item {
    pub fn new(title: impl Into<String>, sub: impl Into<String>) -> Item {
        Item { title: title.into(), sub: sub.into(), off: false }
    }
}

pub enum Outcome {
    Stay,
    Close,
    Pick(usize),
}

pub struct Sheet {
    pub title: String,
    pub items: Vec<Item>,
    pub focus: usize,
    pub checked: Option<usize>,
    top: usize,
    opened: f64,
}

impl Sheet {
    pub fn new(ctx: &Ctx, title: impl Into<String>, items: Vec<Item>, checked: Option<usize>) -> Sheet {
        let focus = checked.filter(|&i| i < items.len()).unwrap_or(0);
        let top = focus.saturating_sub(VISIBLE - 1);
        Sheet { title: title.into(), items, focus, checked, top, opened: ctx.time }
    }

    pub fn update(&mut self, ctx: &Ctx) -> Outcome {
        let i = &ctx.input;
        let n = self.items.len();
        if i.pressed(Button::B) || i.pressed(Button::Start) {
            return Outcome::Close;
        }
        let step = if i.pressed(Button::Up) { n - 1 } else if i.pressed(Button::Down) { 1 } else { 0 };
        if step > 0 && n > 0 {
            let mut f = self.focus;
            for _ in 0..n {
                f = (f + step) % n;
                if !self.items[f].off {
                    break;
                }
            }
            self.focus = f;
            if self.focus < self.top {
                self.top = self.focus;
            } else if self.focus >= self.top + VISIBLE {
                self.top = self.focus + 1 - VISIBLE;
            }
        }
        if i.pressed(Button::A) && n > 0 && !self.items[self.focus].off {
            return Outcome::Pick(self.focus);
        }
        Outcome::Stay
    }

    pub fn draw(&self, ctx: &Ctx, c: &Canvas) {
        let since = (ctx.time - self.opened) as f32;
        c.fill(0.0, 0.0, cv::W, cv::H, 0.0, alpha(cv::INK, 0.45 * (since / 0.15).min(1.0)));
        let shown = self.items.len().min(VISIBLE);
        let h = 20.0 + 40.0 + shown as f32 * (ROW + GAP) + 34.0;
        let y = cv::H - h * widgets::ease(since / 0.25);
        c.fill(0.0, y, cv::W, h + 30.0, 28.0, cv::WHITE);
        c.text_mid(&ctx.text, Face::Title, &self.title, 32.0, y + 36.0, 22.0, cv::INK);
        if self.items.len() > VISIBLE {
            let s = format!("{}/{}", self.focus + 1, self.items.len());
            c.text_right(&ctx.text, Face::Bold, &s, 608.0, y + 36.0, 14.0, cv::MUTED);
        }
        for (row, k) in (self.top..self.items.len()).take(VISIBLE).enumerate() {
            let item = &self.items[k];
            let ry = y + 60.0 + row as f32 * (ROW + GAP);
            let focused = k == self.focus;
            if focused {
                widgets::outlined(c, 32.0, ry, 576.0, ROW, 14.0, cv::SURFACE, cv::PURPLE, cv::PURPLE_DARK, 3.0);
            } else {
                widgets::outlined(c, 32.0, ry, 576.0, ROW, 14.0, cv::WHITE, cv::LINE, cv::WHITE, 0.0);
            }
            let fade = if item.off { 0.45 } else { 1.0 };
            let cy = ry + ROW / 2.0;
            let tw = c.text_mid(&ctx.text, Face::Bold, &item.title, 50.0, cy, 17.0, alpha(cv::INK, fade));
            let right = if self.checked == Some(k) { 560.0 } else { 590.0 };
            if !item.sub.is_empty() {
                let sub = ctx.text.fit(Face::Body, &item.sub, 13.0, (right - 62.0 - tw).max(0.0));
                c.text_mid(&ctx.text, Face::Body, &sub, 62.0 + tw, cy, 13.0, alpha(cv::MUTED, fade));
            }
            if self.checked == Some(k) {
                widgets::check(c, 582.0, cy, 22.0, cv::GREEN);
            }
        }
        widgets::hints(ctx, c, &[("A", t("choose")), ("↑↓", t("move")), ("B", t("back"))], false);
    }
}
