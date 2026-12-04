//! Listen: each word read a few times, then its example, then the next
//! word, round and round the unit. The screen shows the picture, the word
//! large, its meaning and the example, lighting what is being read. A
//! pauses and plays, left and right change the word, Y hears it again, X
//! opens the settings: how often each word is read, whether the example is
//! read, and a timer. Listening locks the screen as My Pocket Library does,
//! and the timer stops it and puts the handheld to sleep. Nothing here is
//! scored.

use super::app::{Ctx, Nav, Screen};
use super::canvas::{self as cv, alpha, Canvas};
use super::input::Button;
use super::lock::Lock;
use super::text::Face;
use super::widgets;
use wordbook::i18n::{fill, t};
use wordbook::lesson::Lesson;
use wordbook::power::Hold;
use wordbook::settings::{step_in, REPS, TIMERS};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    Word,
    Example,
}

pub struct Listen {
    lesson: Lesson,
    i: usize,
    rep: u32,
    phase: Phase,
    playing: bool,
    /// The current step's recording has started, at this time.
    started: Option<f64>,
    /// When the next step may start.
    gap_until: f64,
    lock: Lock,
    sheet: Option<usize>,
    timer_from: f64,
    stopped_by_timer: bool,
}

const WORD_GAP: f64 = 0.65;
const EXAMPLE_GAP: f64 = 0.8;
const NEXT_GAP: f64 = 0.4;

impl Listen {
    pub fn new(ctx: &Ctx, lesson: Lesson) -> Listen {
        Listen {
            lesson,
            i: 0,
            rep: 0,
            phase: Phase::Word,
            playing: true,
            started: None,
            gap_until: ctx.time + 0.3,
            lock: Lock::default(),
            sheet: None,
            timer_from: ctx.time,
            stopped_by_timer: false,
        }
    }

    fn restart_word(&mut self, ctx: &mut Ctx) {
        ctx.sound.stop();
        self.rep = 0;
        self.phase = Phase::Word;
        self.started = None;
        self.gap_until = ctx.time + 0.2;
    }

    /// Plays the next step when its turn comes, and moves on when it ends.
    fn run(&mut self, ctx: &mut Ctx) {
        let n = self.lesson.words.len();
        if n == 0 || !self.playing {
            return;
        }
        let word = &self.lesson.words[self.i];
        match self.started {
            None if ctx.time >= self.gap_until => {
                let path = match self.phase {
                    Phase::Word => word.audio.clone(),
                    Phase::Example => word.example_audio.clone(),
                };
                ctx.sound.play([path]);
                self.started = Some(ctx.time);
            }
            Some(at) => {
                // A step without a recording, or without a player to play
                // it, is still shown for a moment.
                let silent = wordbook::gst::available().is_err()
                    || match self.phase {
                        Phase::Word => word.audio.is_none(),
                        Phase::Example => word.example_audio.is_none(),
                    };
                if ctx.sound.busy() || ctx.time - at < if silent { 1.2 } else { 0.3 } {
                    return;
                }
                self.started = None;
                let has_example = ctx.settings.example && word.example_audio.is_some();
                match self.phase {
                    Phase::Word if self.rep + 1 < ctx.settings.reps => {
                        self.rep += 1;
                        self.gap_until = ctx.time + WORD_GAP;
                    }
                    Phase::Word if has_example => {
                        self.phase = Phase::Example;
                        self.gap_until = ctx.time + WORD_GAP;
                    }
                    _ => {
                        let gap = if self.phase == Phase::Example { EXAMPLE_GAP } else { WORD_GAP };
                        self.i = (self.i + 1) % n;
                        self.rep = 0;
                        self.phase = Phase::Word;
                        self.gap_until = ctx.time + gap + NEXT_GAP;
                    }
                }
            }
            None => {}
        }
    }

    fn sheet_keys(&mut self, ctx: &mut Ctx, row: usize) -> usize {
        let i = &ctx.input;
        let rows = 3;
        let mut row = row;
        if i.pressed(Button::Up) {
            row = row.saturating_sub(1);
        } else if i.pressed(Button::Down) {
            row = (row + 1).min(rows - 1);
        } else if i.pressed(Button::Left) || i.pressed(Button::Right) {
            let step = if i.pressed(Button::Left) { -1 } else { 1 };
            match row {
                0 => ctx.settings.reps = step_in(&REPS, ctx.settings.reps, step),
                1 => ctx.settings.example = step > 0,
                _ => {
                    ctx.settings.timer = step_in(&TIMERS, ctx.settings.timer, step);
                    self.timer_from = ctx.time;
                }
            }
            ctx.save_settings();
        }
        row
    }
}

impl Screen for Listen {
    fn update(&mut self, ctx: &mut Ctx) -> Nav {
        if self.lock.update(ctx, self.playing) {
            self.run(ctx);
            return Nav::Stay;
        }
        if ctx.settings.timer > 0 && self.playing && ctx.time - self.timer_from > ctx.settings.timer as f64 * 60.0 {
            self.playing = false;
            self.stopped_by_timer = true;
            ctx.sound.stop();
            ctx.power.sleep_now();
        }
        if let Some(row) = self.sheet {
            let i = &ctx.input;
            if i.pressed(Button::A) || i.pressed(Button::B) || i.pressed(Button::X) {
                self.sheet = None;
            } else {
                self.sheet = Some(self.sheet_keys(ctx, row));
            }
            self.run(ctx);
            return Nav::Stay;
        }
        let n = self.lesson.words.len();
        let i = &ctx.input;
        if i.pressed(Button::B) {
            return Nav::Pop;
        }
        if i.pressed(Button::A) {
            self.playing = !self.playing;
            if self.playing {
                self.stopped_by_timer = false;
                self.timer_from = ctx.time;
                self.restart_word(ctx);
            } else {
                ctx.sound.stop();
                self.started = None;
            }
        } else if (i.pressed(Button::Left) || i.pressed(Button::Right)) && n > 0 {
            self.i = if i.pressed(Button::Left) { (self.i + n - 1) % n } else { (self.i + 1) % n };
            self.restart_word(ctx);
        } else if i.pressed(Button::Y) && n > 0 {
            if self.playing {
                self.restart_word(ctx);
            } else {
                ctx.sound.play([self.lesson.words[self.i].audio.clone()]);
            }
        } else if i.pressed(Button::X) {
            self.sheet = Some(0);
        }
        self.run(ctx);
        Nav::Stay
    }

    fn hold(&self) -> Hold {
        self.lock.hold(self.playing)
    }

    fn draw(&mut self, ctx: &mut Ctx, c: &Canvas) {
        c.gradient_v(0.0, 0.0, cv::W, cv::H, cv::rgb(0x22c7b6), cv::TEAL_DEEP);
        c.circle_gradient(180.0, 40.0, 260.0, alpha(cv::rgb(0x5be0d0), 0.6), alpha(cv::rgb(0x5be0d0), 0.0));
        let n = self.lesson.words.len();
        let w = c.text_mid(&ctx.text, Face::Title, t("listen"), 24.0, 31.0, 23.0, cv::WHITE);
        let unit = ctx.text.fit(Face::Bold, &self.lesson.title, 15.0, 360.0);
        c.text_mid(&ctx.text, Face::Bold, &unit, 34.0 + w, 33.0, 15.0, alpha(cv::WHITE, 0.85));
        if n > 0 {
            let count = format!("{} / {n}", self.i + 1);
            c.text_right(&ctx.text, Face::Bold, &count, 616.0, 31.0, 16.0, alpha(cv::WHITE, 0.85));
            let word = self.lesson.words[self.i].clone();
            let chinese = self.lesson.chinese();
            c.fill(246.0, 66.0, 148.0, 148.0, 32.0, alpha(cv::BLACK, 0.13));
            c.fill(246.0, 60.0, 148.0, 148.0, 32.0, cv::WHITE);
            widgets::picture(ctx, c, word.image.as_deref(), 252.0, 66.0, 136.0, 136.0, 26.0);
            if !self.playing {
                c.fill(252.0, 66.0, 136.0, 136.0, 26.0, alpha(cv::rgb(0x0a2825), 0.45));
                c.fill(298.0, 108.0, 14.0, 52.0, 5.0, cv::WHITE);
                c.fill(328.0, 108.0, 14.0, 52.0, 5.0, cv::WHITE);
            }
            let reading = self.playing && self.phase == Phase::Word;
            let base = if chinese { 74.0 } else { 58.0 };
            let size = widgets::fit_size(
                &ctx.text,
                Face::Title,
                &word.word,
                base * if reading { 1.06 } else { 1.0 },
                24.0,
                580.0,
            );
            c.text_center(&ctx.text, Face::Title, &word.word, cv::W / 2.0, 252.0, size, cv::WHITE);
            let meaning = ctx.text.fit(Face::Bold, &word.meaning, 24.0, 580.0);
            c.text_center(&ctx.text, Face::Bold, &meaning, cv::W / 2.0, 296.0, 24.0, alpha(cv::WHITE, 0.92));
            let reps = ctx.settings.reps;
            let dots = reps as f32 * 20.0 - 8.0;
            for r in 0..reps {
                let on = reading && r <= self.rep;
                c.circle(
                    cv::W / 2.0 - dots / 2.0 + 6.0 + r as f32 * 20.0,
                    326.0,
                    6.0,
                    alpha(cv::WHITE, if on { 1.0 } else { 0.32 }),
                );
            }
            if !word.example.is_empty() {
                let lit = self.playing && self.phase == Phase::Example;
                let a = if lit { 1.0 } else { 0.55 };
                widgets::highlighted(
                    ctx,
                    c,
                    &word.example,
                    &word.word,
                    chinese,
                    (cv::W / 2.0, 364.0),
                    19.0,
                    560.0,
                    (alpha(cv::WHITE, a), alpha(cv::rgb(0xfff3b0), a)),
                    2,
                    true,
                );
                if !chinese && !word.example_meaning.is_empty() {
                    let tr = ctx.text.fit(Face::Bold, &word.example_meaning, 15.0, 560.0);
                    c.text_center(&ctx.text, Face::Bold, &tr, cv::W / 2.0, 418.0, 15.0, alpha(cv::WHITE, 0.85 * a));
                }
            }
        }
        let play = if self.playing { t("pause") } else { t("play") };
        widgets::hints(
            ctx,
            c,
            &[("A", play), ("←→", t("other_word")), ("Y", t("hear_again")), ("X", t("settings")), ("B", t("back"))],
            true,
        );
        if let Some(row) = self.sheet {
            draw_sheet(ctx, c, row);
        }
        let detail = if self.stopped_by_timer { t("timer_done") } else { t("locked") };
        self.lock.draw(ctx, c, detail);
    }
}

fn draw_sheet(ctx: &mut Ctx, c: &Canvas, focus: usize) {
    c.fill(0.0, 0.0, cv::W, cv::H, 0.0, alpha(cv::INK, 0.45));
    let (x, y, w) = (70.0, 196.0, 500.0);
    c.fill(x, y, w, 234.0, 26.0, cv::WHITE);
    c.text_mid(&ctx.text, Face::Title, t("listen_settings"), x + 24.0, y + 30.0, 20.0, cv::INK);
    let s = &ctx.settings;
    let values = [
        fill("reps_n", &[&s.reps]),
        (if s.example { t("yes_read") } else { t("no_read") }).to_string(),
        if s.timer == 0 { t("timer_off").to_string() } else { fill("timer_n", &[&s.timer]) },
    ];
    for (k, (label, value)) in [t("reps"), t("read_example"), t("timer")].iter().zip(values.iter()).enumerate() {
        let ry = y + 56.0 + k as f32 * 54.0;
        if k == focus {
            c.fill(x + 14.0, ry, w - 28.0, 48.0, 14.0, cv::TEAL);
            c.fill(x + 17.0, ry + 3.0, w - 34.0, 42.0, 11.0, cv::SURFACE);
        }
        c.text_mid(&ctx.text, Face::Bold, label, x + 32.0, ry + 24.0, 19.0, cv::INK);
        let right = x + w - 34.0;
        let tri = |cx: f32, left: bool| {
            let d = if left { -1.0 } else { 1.0 };
            c.triangle((cx - 5.0 * d, ry + 17.0), (cx - 5.0 * d, ry + 31.0), (cx + 6.0 * d, ry + 24.0), cv::MUTED);
        };
        tri(right, false);
        let vx = c.text_right(&ctx.text, Face::Bold, value, right - 16.0, ry + 24.0, 19.0, cv::TEAL_DARK);
        tri(vx - 14.0, true);
    }
    widgets::hints(ctx, c, &[("↑↓", t("choose")), ("←→", t("adjust")), ("A", t("ok"))], false);
}
