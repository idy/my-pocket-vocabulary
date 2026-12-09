//! Listen reads a word and its optional example once per round, then moves
//! to the next word after the chosen number of rounds. The screen shows the
//! picture, the word, its meaning and the example, lighting what is being
//! read. A pauses and plays, left and right change the word, Y hears it
//! again, and X sets the rounds per word, example playback and sleep timer.
//! Listening continues with the screen locked until the timer expires and
//! puts the handheld to sleep.

use super::app::{Ctx, Nav, Screen};
use super::canvas::{self as cv, alpha, Canvas};
use super::input::Button;
use super::lock::Lock;
use super::text::Face;
use super::widgets;
use wordbook::i18n::{fill, t};
use wordbook::lesson::Lesson;
use wordbook::listen::{Phase, Step};
use wordbook::power::Hold;
use wordbook::settings::{step_in, REPS, TIMERS};

pub struct Listen {
    lesson: Lesson,
    step: Step,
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

impl Listen {
    pub fn new(ctx: &Ctx, lesson: Lesson) -> Listen {
        Listen {
            lesson,
            step: Step::first(0),
            playing: true,
            started: None,
            gap_until: ctx.time + 0.3,
            lock: Lock::default(),
            sheet: None,
            timer_from: ctx.time,
            stopped_by_timer: false,
        }
    }

    fn restart_word(&mut self, ctx: &mut Ctx, word: usize) {
        ctx.sound.stop();
        self.step = Step::first(word);
        self.started = None;
        self.gap_until = ctx.time + 0.2;
    }

    fn finish_step(&mut self, ctx: &Ctx) {
        let words = &self.lesson.words;
        let has_example_audio = words[self.step.word].example_audio.is_some();
        self.started = None;
        self.gap_until = ctx.time + self.step.finish(words.len(), &ctx.settings, has_example_audio);
    }

    /// Plays the next step when its turn comes, and moves on when it ends.
    fn run(&mut self, ctx: &mut Ctx) {
        let n = self.lesson.words.len();
        if n == 0 || !self.playing {
            return;
        }
        let word = &self.lesson.words[self.step.word];
        match self.started {
            None if ctx.time >= self.gap_until => {
                let path = match self.step.phase {
                    Phase::Word => word.audio.clone(),
                    Phase::Example => word.example_audio.clone(),
                };
                ctx.sound.play([path]);
                self.started = Some(ctx.time);
            }
            Some(at) => {
                // A step without a recording, or without a player to play
                // it, is still shown for a moment.
                let silent = !ctx.sound.available()
                    || match self.step.phase {
                        Phase::Word => word.audio.is_none(),
                        Phase::Example => word.example_audio.is_none(),
                    };
                if ctx.sound.busy() || ctx.time - at < if silent { 1.2 } else { 0.3 } {
                    return;
                }
                self.finish_step(ctx);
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
                1 => {
                    ctx.settings.example = step > 0;
                    if self.playing && !ctx.settings.example && self.step.phase == Phase::Example {
                        ctx.sound.stop();
                        self.finish_step(ctx);
                    }
                }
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
        if ctx.settings.timer > 0 && self.playing && ctx.time - self.timer_from >= ctx.settings.timer as f64 * 60.0 {
            self.playing = false;
            self.stopped_by_timer = true;
            self.started = None;
            ctx.sound.stop();
            ctx.power.sleep_now();
            return Nav::Stay;
        }
        if self.lock.update(ctx, self.playing) {
            self.run(ctx);
            return Nav::Stay;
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
                self.restart_word(ctx, self.step.word);
            } else {
                ctx.sound.stop();
                self.started = None;
            }
        } else if (i.pressed(Button::Left) || i.pressed(Button::Right)) && n > 0 {
            let word = if i.pressed(Button::Left) { (self.step.word + n - 1) % n } else { (self.step.word + 1) % n };
            self.restart_word(ctx, word);
        } else if i.pressed(Button::Y) && n > 0 {
            if self.playing {
                self.restart_word(ctx, self.step.word);
            } else {
                ctx.sound.play([self.lesson.words[self.step.word].audio.clone()]);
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
        let (vl, vt, vw, vh) = (c.left(), c.top(), c.view_w(), c.view_h());
        let (cl, cr) = c.content_x(920.0);
        c.gradient_v(vl, vt, vw, vh, cv::rgb(0x22c7b6), cv::TEAL_DEEP);
        c.circle_gradient(180.0, 40.0, 260.0, alpha(cv::rgb(0x5be0d0), 0.6), alpha(cv::rgb(0x5be0d0), 0.0));
        let n = self.lesson.words.len();
        let w = c.text_mid(&ctx.text, Face::Title, t("listen"), cl + 24.0, 31.0, 23.0, cv::WHITE);
        let unit = ctx.text.fit(Face::Bold, &self.lesson.title, 15.0, (cr - cl - 160.0 - w).max(200.0));
        c.text_mid(&ctx.text, Face::Bold, &unit, cl + 34.0 + w, 33.0, 15.0, alpha(cv::WHITE, 0.85));
        if n > 0 {
            let count = format!("{} / {n}", self.step.word + 1);
            c.text_right(&ctx.text, Face::Bold, &count, cr - 24.0, 31.0, 16.0, alpha(cv::WHITE, 0.85));
            let word = self.lesson.words[self.step.word].clone();
            let chinese = self.lesson.chinese();
            c.fill(246.0, 66.0, 148.0, 148.0, 32.0, alpha(cv::BLACK, 0.13));
            c.fill(246.0, 60.0, 148.0, 148.0, 32.0, cv::WHITE);
            widgets::picture(ctx, c, word.image.as_deref(), 252.0, 66.0, 136.0, 136.0, 26.0);
            if !self.playing {
                c.fill(252.0, 66.0, 136.0, 136.0, 26.0, alpha(cv::rgb(0x0a2825), 0.45));
                c.fill(298.0, 108.0, 14.0, 52.0, 5.0, cv::WHITE);
                c.fill(328.0, 108.0, 14.0, 52.0, 5.0, cv::WHITE);
            }
            let reps = ctx.settings.reps;
            let dots = reps as f32 * 20.0 - 8.0;
            for r in 0..reps {
                let on = self.playing && r < self.step.round;
                c.circle(
                    cv::W / 2.0 - dots / 2.0 + 6.0 + r as f32 * 20.0,
                    326.0,
                    6.0,
                    alpha(cv::WHITE, if on { 1.0 } else { 0.32 }),
                );
            }
            let reading = self.playing && self.step.phase == Phase::Word;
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
            if !word.example.is_empty() {
                let lit = self.playing && self.step.phase == Phase::Example;
                let a = if lit { 1.0 } else { 0.55 };
                let drawn_lines = widgets::highlighted(
                    ctx,
                    c,
                    &word.example,
                    &word.word,
                    chinese,
                    (cv::W / 2.0, 360.0),
                    19.0,
                    560.0,
                    (alpha(cv::WHITE, a), alpha(cv::rgb(0xfff3b0), a)),
                    2,
                    true,
                );
                if !chinese && !word.example_meaning.is_empty() {
                    let tr_y = if drawn_lines <= 1 { 392.0 } else { 414.0 };
                    let tr = ctx.text.fit(Face::Bold, &word.example_meaning, 15.0, 560.0);
                    c.text_center(&ctx.text, Face::Bold, &tr, cv::W / 2.0, tr_y, 15.0, alpha(cv::WHITE, 0.85 * a));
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
    c.fill(c.left(), c.top(), c.view_w(), c.view_h(), 0.0, alpha(cv::INK, 0.45));
    let (x, y, w) = (70.0, 196.0, 500.0);
    c.shadow(x, y, w, 234.0, 26.0, 10.0, 26.0, alpha(cv::INK, 0.28), true);
    c.fill(x, y, w, 234.0, 26.0, cv::WHITE);
    let s = &ctx.settings;
    let values = [
        s.reps.to_string(),
        (if s.example { t("yes_read") } else { t("no_read") }).to_string(),
        if s.timer == 0 { t("timer_off").to_string() } else { fill("timer_n", &[&s.timer]) },
    ];
    let labels = [t("reps"), t("read_example"), t("timer")];
    let right = x + w - 34.0;
    // Pass 1: focus highlight + arrows in ShapeAtlas.
    for (k, value) in values.iter().enumerate() {
        let ry = y + 56.0 + k as f32 * 54.0;
        if k == focus {
            c.fill(x + 14.0, ry, w - 28.0, 48.0, 14.0, cv::TEAL);
            c.fill(x + 17.0, ry + 3.0, w - 34.0, 42.0, 11.0, cv::SURFACE);
        }
        let vx = right - 16.0 - ctx.text.measure(Face::Bold, value, 19.0);
        let tri = |cx: f32, left: bool| {
            let d = if left { -1.0 } else { 1.0 };
            c.triangle((cx - 5.0 * d, ry + 17.0), (cx - 5.0 * d, ry + 31.0), (cx + 6.0 * d, ry + 24.0), cv::MUTED);
        };
        tri(right, false);
        tri(vx - 14.0, true);
    }
    // Pass 2: all text in FontAtlas.
    c.text_mid(&ctx.text, Face::Title, t("listen_settings"), x + 24.0, y + 30.0, 20.0, cv::INK);
    for (k, (label, value)) in labels.iter().zip(values.iter()).enumerate() {
        let ry = y + 56.0 + k as f32 * 54.0;
        c.text_mid(&ctx.text, Face::Bold, label, x + 32.0, ry + 24.0, 19.0, cv::INK);
        c.text_right(&ctx.text, Face::Bold, value, right - 16.0, ry + 24.0, 19.0, cv::TEAL_DARK);
    }
    widgets::hints(ctx, c, &[("↑↓", t("choose")), ("←→", t("adjust")), ("A", t("ok"))], false);
}
