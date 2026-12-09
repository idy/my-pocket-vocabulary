//! The listening lock, as in My Pocket Library (Copyright (c) 2026 idy, MIT).
//! While Listen plays and no button is pressed for eight seconds, the
//! screen locks and goes dark, and the power service turns the backlight off
//! without sleeping. Volume keys work without lighting the screen. Any other
//! button, the power key included, lights it for three seconds with "Hold A
//! to unlock"; holding A for two seconds fills a ring and unlocks. Letting
//! go early runs the ring back.

use super::app::Ctx;
use super::canvas::{self as cv, alpha, Canvas};
use super::input::Button;
use super::text::Face;
use super::widgets::{ease, pop};
use wordbook::i18n::t;
use wordbook::power::{Hold, PowerEvent};

pub const LOCK_AFTER: f64 = 8.0;
pub const HOLD_SECONDS: f32 = 2.0;
pub const WAKE_SECONDS: f64 = 3.0;

#[derive(Default)]
pub struct Lock {
    pub locked: bool,
    idle: f64,
    wake_until: f64,
    /// The unlock ring, 0–1.
    ring: f32,
    now: f64,
    warned: bool,
}

impl Lock {
    pub fn lock_now(&mut self, ctx: &mut Ctx) {
        self.locked = true;
        self.wake_until = 0.0;
        self.ring = 0.0;
        if !ctx.power.available() && !self.warned {
            self.warned = true;
            ctx.toast(t("no_power"));
        }
    }

    /// Follows the controls; true while locked, when the screen must not act
    /// on them.
    pub fn update(&mut self, ctx: &mut Ctx, playing: bool) -> bool {
        self.now = ctx.time;
        let dt = ctx.dt;
        if !self.locked {
            if ctx.input.any() || ctx.input.any_down() || !playing {
                self.idle = 0.0;
            } else {
                self.idle += dt as f64;
            }
            if playing && self.idle >= LOCK_AFTER {
                self.lock_now(ctx);
            }
            return false;
        }
        let power = ctx.power_events.contains(&PowerEvent::PowerKey) || ctx.input.pressed(Button::Power);
        if ctx.input.any() || power {
            self.wake_until = ctx.time + WAKE_SECONDS;
        }
        let a = ctx.input.held(Button::A);
        if a > 0.0 && ctx.time < self.wake_until + 0.5 {
            self.ring = (a / HOLD_SECONDS).min(1.0);
            self.wake_until = self.wake_until.max(ctx.time + 1.0);
            if a >= HOLD_SECONDS {
                self.locked = false;
                self.idle = 0.0;
                self.ring = 0.0;
            }
        } else {
            self.ring = (self.ring - dt * 1.5).max(0.0);
        }
        true
    }

    pub fn dark(&self) -> bool {
        self.locked && self.now >= self.wake_until && self.ring == 0.0
    }

    pub fn hold(&self, playing: bool) -> Hold {
        match (self.locked, self.dark(), playing) {
            (true, true, _) => Hold::ScreenOff,
            (true, false, _) => Hold::Lit,
            (false, _, true) => Hold::Awake,
            _ => Hold::None,
        }
    }

    /// The lock screen over Listen: black while dark, the unlock ring when lit.
    pub fn draw(&self, ctx: &mut Ctx, c: &Canvas, detail: &str) {
        if !self.locked {
            return;
        }
        c.fill(c.left(), c.top(), c.view_w(), c.view_h(), 0.0, cv::BLACK);
        if self.dark() {
            return;
        }
        let lit = (WAKE_SECONDS - (self.wake_until - self.now)) as f32;
        let e = ease(lit / 0.35);
        let dy = (1.0 - e) * 18.0;
        let (cx, cy) = (cv::W / 2.0, 216.0);
        let breathe = 1.0 + 0.04 * (self.now as f32 * 3.0).sin() * (1.0 - self.ring);
        let grow = 1.0 + 0.08 * self.ring;
        c.ring(cx, cy, 58.0, 68.0, 0.0, 360.0, alpha(cv::WHITE, 0.14 * e));
        if self.ring > 0.0 {
            c.ring(cx, cy, 58.0, 68.0, -90.0, -90.0 + 360.0 * self.ring, cv::GREEN);
        }
        let r = 46.0 * breathe * grow * (0.7 + 0.3 * pop(lit / 0.4));
        c.circle(cx, cy, r, if self.ring > 0.0 { cv::GREEN } else { cv::GREEN_DARK });
        c.text_center(&ctx.text, Face::Title, "A", cx, cy + 1.0, 46.0 * grow, cv::WHITE);
        let wiggle = (lit * 18.0).sin() * 6.0 * (1.0 - (lit / 0.6).clamp(0.0, 1.0));
        c.text_center(&ctx.text, Face::Bold, t("unlock_hint"), cx + wiggle, 334.0 + dy, 30.0, alpha(cv::WHITE, e));
        ctx.text.need(detail);
        let detail = ctx.text.fit(Face::Body, detail, 18.0, 580.0);
        c.text_center(&ctx.text, Face::Body, &detail, cx, 378.0 + dy, 18.0, alpha(cv::MUTED, e));
    }
}
