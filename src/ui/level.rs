//! A lesson: a few words from a word set, each asked the way the memory of
//! it is weakest: see the picture and pick the word, hear it and pick the
//! picture, pick its meaning, fill it into its sentence, or spell it from
//! letter tiles. A word never seen before is shown first. A wrong answer
//! shows the answer and brings the word back three words later; the lesson
//! ends when every word has been answered right, with the experience, the
//! words right the first time, the time taken, and any badges earned.

use super::app::{Ctx, Nav, Screen};
use super::badges::BadgeShow;
use super::canvas::{self as cv, alpha, Canvas};
use super::input::Button;
use super::sheet::{Item, Outcome, Sheet};
use super::text::Face;
use super::widgets;
use raylib_sys::Color;
use std::collections::VecDeque;
use wordbook::game::{self, Kind, Mode, Question, Scope, WordRef};
use wordbook::i18n::{fill, t, unit_label};
use wordbook::lesson::Word;
use wordbook::stats;

const RETRY_GAP: usize = 3;
const SPARE_LETTERS: usize = 2;
const GRID_X: f32 = 64.0;
const GRID_W: f32 = 249.0;
const GRID_H: f32 = 66.0;
const GRID_GAP: f32 = 14.0;
const PIC_X: f32 = 28.0;
const PIC_W: f32 = 137.0;
const PIC_H: f32 = 136.0;
const PIC_GAP: f32 = 12.0;
const FEEDBACK_Y: f32 = 360.0;

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    /// The new words shown one by one, before any word is asked. Nothing
    /// here is scored or reaches the memory curve.
    Learn,
    /// Learning done; A starts the test.
    Ready { at: f64 },
    Ask,
    Reveal { right: bool, at: f64 },
    Result { at: f64 },
}

struct Fx {
    text: String,
    x: f32,
    y: f32,
    born: f64,
}

pub struct Level {
    scope: Scope,
    queue: VecDeque<WordRef>,
    total: usize,
    done: usize,
    q: Question,
    w: Word,
    phase: Phase,
    focus: usize,
    picked: Option<usize>,
    tiles: Vec<char>,
    used: Vec<bool>,
    typed: Vec<(char, usize)>,
    hinted: bool,
    started: f64,
    began: f64,
    seconds: f32,
    answers: usize,
    xp: u32,
    combo: u32,
    results: Vec<(WordRef, bool)>,
    /// The new words to learn before the test, and the one shown.
    learn: Vec<WordRef>,
    card: usize,
    fx: Vec<Fx>,
    shake: f64,
    sheet: Option<(Sheet, f64)>,
    praise: &'static str,
    new_badges: Vec<&'static str>,
    streak: u32,
}

impl Level {
    /// A lesson from the word set `scope`; none when it has no words.
    pub fn start(ctx: &mut Ctx, scope: Scope) -> Option<Level> {
        let (lesson, size, new_left) = (ctx.lesson(), ctx.settings.level_size as usize, ctx.new_left());
        let words = game::pick(&ctx.lessons, scope, lesson, &ctx.progress, ctx.today, size, new_left, &mut ctx.rng);
        let first = *words.first()?;
        let learn: Vec<WordRef> =
            words.iter().copied().filter(|&r| !ctx.progress.word(&game::word(&ctx.lessons, r).id).seen()).collect();
        let mut test = words.clone();
        ctx.rng.shuffle(&mut test);
        if test.len() > 1 && learn.last() == test.first() {
            test.rotate_left(1);
        }
        let mut level = Level {
            scope,
            total: test.len(),
            queue: test.into_iter().collect(),
            done: 0,
            q: Question { word: first, kind: Kind::ToMeaning, options: vec![first], answer: 0, typo: None },
            w: Word::default(),
            phase: Phase::Ask,
            focus: 0,
            picked: None,
            tiles: Vec::new(),
            used: Vec::new(),
            typed: Vec::new(),
            hinted: false,
            started: ctx.time,
            began: ctx.time,
            seconds: 0.0,
            answers: 0,
            xp: 0,
            combo: 0,
            results: Vec::new(),
            learn,
            card: 0,
            fx: Vec::new(),
            shake: -10.0,
            sheet: None,
            praise: "",
            new_badges: Vec::new(),
            streak: 0,
        };
        if level.learn.is_empty() {
            level.next(ctx);
        } else {
            level.phase = Phase::Learn;
            level.show_card(ctx);
        }
        Some(level)
    }

    /// Shows the learning card in `card` and plays the word and its sentence.
    fn show_card(&mut self, ctx: &mut Ctx) {
        self.w = game::word(&ctx.lessons, self.learn[self.card]).clone();
        ctx.sound.play([self.w.audio.clone(), self.w.example_audio.clone()]);
    }

    /// Ends learning and asks the first word of the test.
    fn begin_test(&mut self, ctx: &mut Ctx) {
        self.began = ctx.time;
        self.next(ctx);
    }

    /// The next word, or the result when every word is done.
    fn next(&mut self, ctx: &mut Ctx) {
        let Some(r) = self.queue.pop_front() else {
            self.finish(ctx);
            return;
        };
        self.w = game::word(&ctx.lessons, r).clone();
        let state = ctx.progress.word(&self.w.id);
        let mut kind = game::kind_for(Mode::Mixed, &self.w, &state, &mut ctx.rng);
        if kind == Kind::Typo {
            kind = Kind::Spell;
        }
        self.q = game::question(&ctx.lessons, r, kind, &mut ctx.rng);
        self.focus = 0;
        self.picked = None;
        self.typed.clear();
        self.hinted = false;
        self.tiles.clear();
        if self.q.kind == Kind::Spell {
            self.tiles = game::bank(&self.w.word, SPARE_LETTERS, &mut ctx.rng);
        }
        self.used = vec![false; self.tiles.len()];
        self.ask(ctx);
    }

    fn ask(&mut self, ctx: &mut Ctx) {
        self.phase = Phase::Ask;
        self.started = ctx.time;
        if matches!(self.q.kind, Kind::Listen | Kind::ToMeaning | Kind::Spell) {
            ctx.sound.play([self.w.audio.clone()]);
        } else {
            ctx.sound.stop();
        }
    }

    fn answer(&mut self, ctx: &mut Ctx, right: bool, at: (f32, f32)) {
        let seconds = (ctx.time - self.started) as f32;
        let letters = game::letters(&self.w.word).len();
        let grade = game::grade(right, self.hinted, seconds, self.q.kind, letters);
        let lesson = ctx.lessons[self.q.word.lesson].id.clone();
        ctx.record(&self.w.id, &lesson, self.q.kind.skill(), grade, Mode::Mixed.name());
        self.answers += 1;
        if !self.results.iter().any(|(r, _)| *r == self.q.word) {
            self.results.push((self.q.word, right));
        }
        let xp = ctx.stats.answer(right);
        if right {
            self.combo += 1;
            self.done += 1;
            self.xp += xp;
            self.fx.push(Fx { text: format!("+{xp}"), x: at.0, y: at.1, born: ctx.time });
            const PRAISE: [&str; 4] = ["praise1", "praise2", "praise3", "praise4"];
            self.praise = t(PRAISE[ctx.rng.below(PRAISE.len())]);
        } else {
            self.combo = 0;
            self.shake = ctx.time;
            let at = RETRY_GAP.min(self.queue.len());
            self.queue.insert(at, self.q.word);
        }
        self.phase = Phase::Reveal { right, at: ctx.time };
        ctx.sound.play([self.w.audio.clone()]);
    }

    fn finish(&mut self, ctx: &mut Ctx) {
        self.seconds = (ctx.time - self.began) as f32;
        let summary = stats::Lesson {
            words: self.results.len(),
            first_try: self.results.iter().filter(|r| r.1).count(),
            answers: self.answers,
            seconds: self.seconds,
        };
        ctx.stats.finish(summary);
        let weak = ctx.progress.words.values().any(|w| w.weak_any());
        if self.scope == Scope::Mistakes && !weak {
            ctx.stats.cleared += 1;
        }
        self.new_badges = ctx.earn();
        self.streak = ctx.progress.streak(ctx.today);
        self.phase = Phase::Result { at: ctx.time };
        ctx.sound.stop();
    }

    fn open_quit(&mut self, ctx: &Ctx) {
        let items = vec![Item::new(t("keep_going"), ""), Item::new(t("quit"), t("quit_sub"))];
        self.sheet = Some((Sheet::new(ctx, t("quit_title"), items, None), ctx.time));
    }

    fn play_word(&self, ctx: &mut Ctx) {
        ctx.sound.play([self.w.audio.clone()]);
    }

    /// Whether the options are pictures in a row rather than words in a grid.
    fn pictures(&self, ctx: &Ctx) -> bool {
        self.q.kind == Kind::Listen && self.q.options.iter().all(|&o| game::word(&ctx.lessons, o).image.is_some())
    }

    fn option_rect(&self, ctx: &Ctx, i: usize) -> (f32, f32, f32, f32) {
        if self.pictures(ctx) {
            (PIC_X + i as f32 * (PIC_W + PIC_GAP), 218.0, PIC_W, PIC_H)
        } else {
            let y = if self.q.kind == Kind::Cloze { 250.0 } else { 234.0 };
            (GRID_X + (i % 2) as f32 * (GRID_W + GRID_GAP), y + (i / 2) as f32 * (GRID_H + GRID_GAP), GRID_W, GRID_H)
        }
    }

    fn choose_input(&mut self, ctx: &mut Ctx) {
        let n = self.q.options.len();
        let row = self.pictures(ctx);
        let i = &ctx.input;
        let (l, r, u, d) = (i.pressed(Button::Left), i.pressed(Button::Right), i.pressed(Button::Up), i.pressed(Button::Down));
        let (a, y) = (i.pressed(Button::A), i.pressed(Button::Y));
        if row {
            if l && self.focus > 0 {
                self.focus -= 1;
            }
            if r && self.focus + 1 < n {
                self.focus += 1;
            }
        } else {
            for (pressed, flip) in [(l || r, 1), (u || d, 2)] {
                let to = self.focus ^ flip;
                if pressed && to < n {
                    self.focus = to;
                }
            }
        }
        if y {
            match self.q.kind {
                Kind::Cloze if self.w.example_audio.is_some() => {
                    ctx.sound.play([self.w.example_audio.clone()]);
                    self.hinted = true;
                }
                _ => self.play_word(ctx),
            }
        }
        if a {
            self.picked = Some(self.focus);
            let (x, y, w, _) = self.option_rect(ctx, self.focus);
            let right = self.focus == self.q.answer;
            self.answer(ctx, right, (x + w / 2.0, y));
        }
    }

    fn ask_input(&mut self, ctx: &mut Ctx, b: bool) {
        match self.q.kind {
            Kind::Spell => self.spell_input(ctx),
            _ if b => self.open_quit(ctx),
            _ => self.choose_input(ctx),
        }
    }

    /// Takes back wrong letters and places the next right one.
    fn hint_letter(&mut self) {
        let expected = game::letters(&self.w.word);
        let good = self.typed.iter().zip(&expected).take_while(|(t, e)| game::same(t.0, **e)).count();
        while self.typed.len() > good {
            if let Some((_, k)) = self.typed.pop() {
                self.used[k] = false;
            }
        }
        let Some(&want) = expected.get(good) else { return };
        if let Some(k) = (0..self.tiles.len()).find(|&k| !self.used[k] && game::same(self.tiles[k], want)) {
            self.typed.push((want, k));
            self.used[k] = true;
            self.hinted = true;
            self.move_to_free();
        }
    }

    /// Moves the focus off a tile already used.
    fn move_to_free(&mut self) {
        let n = self.tiles.len();
        if n == 0 || !self.used[self.focus] {
            return;
        }
        if let Some(k) = (1..n).map(|d| (self.focus + d) % n).find(|&k| !self.used[k]) {
            self.focus = k;
        }
    }

    fn spell_input(&mut self, ctx: &mut Ctx) {
        let i = &ctx.input;
        let (l, r) = (i.pressed(Button::Left), i.pressed(Button::Right));
        let (a, b, x, y) = (i.pressed(Button::A), i.pressed(Button::B), i.pressed(Button::X), i.pressed(Button::Y));
        let n = self.tiles.len();
        if (l || r) && n > 0 {
            let step = if l { n - 1 } else { 1 };
            if let Some(k) = (1..=n).map(|s| (self.focus + s * step) % n).find(|&k| !self.used[k]) {
                self.focus = k;
            }
        }
        if a && n > 0 && !self.used[self.focus] {
            let expected = game::letters(&self.w.word);
            let ch = self.tiles[self.focus];
            let shown = match expected.get(self.typed.len()) {
                Some(&want) if game::same(ch, want) => want,
                _ => ch,
            };
            self.typed.push((shown, self.focus));
            self.used[self.focus] = true;
            self.move_to_free();
        }
        if b {
            match self.typed.pop() {
                Some((_, k)) => {
                    self.used[k] = false;
                    self.focus = k;
                }
                None => {
                    self.open_quit(ctx);
                    return;
                }
            }
        }
        if x {
            self.hint_letter();
        }
        if y {
            self.play_word(ctx);
        }
        let expected = game::letters(&self.w.word);
        if self.typed.len() >= expected.len() {
            let right = self.typed.iter().zip(&expected).all(|(t, e)| game::same(t.0, *e));
            self.answer(ctx, right, (320.0, 200.0));
        }
    }
}

impl Screen for Level {
    fn update(&mut self, ctx: &mut Ctx) -> Nav {
        let now = ctx.time;
        self.fx.retain(|f| now - f.born < 1.0);
        if let Some((sheet, opened)) = &mut self.sheet {
            let opened = *opened;
            match sheet.update(ctx) {
                Outcome::Pick(1) => return Nav::Pop,
                Outcome::Pick(_) | Outcome::Close => {
                    self.sheet = None;
                    let paused = ctx.time - opened;
                    self.started += paused;
                    self.began += paused;
                }
                Outcome::Stay => {}
            }
            return Nav::Stay;
        }
        let result = matches!(self.phase, Phase::Result { .. });
        if ctx.input.pressed(Button::Start) && !result {
            self.open_quit(ctx);
            return Nav::Stay;
        }
        let i = &ctx.input;
        let (a, b, y) = (i.pressed(Button::A), i.pressed(Button::B), i.pressed(Button::Y));
        match self.phase {
            Phase::Learn => {
                let (l, r) = (ctx.input.pressed(Button::Left), ctx.input.pressed(Button::Right));
                let last = self.card + 1 >= self.learn.len();
                if (a || r) && !last {
                    self.card += 1;
                    self.show_card(ctx);
                } else if a {
                    ctx.sound.stop();
                    self.phase = Phase::Ready { at: ctx.time };
                } else if l && self.card > 0 {
                    self.card -= 1;
                    self.show_card(ctx);
                } else if y {
                    self.show_card(ctx);
                } else if b {
                    self.open_quit(ctx);
                }
            }
            Phase::Ready { at } => {
                if a && ctx.time - at > 0.3 {
                    self.begin_test(ctx);
                } else if b {
                    self.card = self.learn.len() - 1;
                    self.phase = Phase::Learn;
                    self.show_card(ctx);
                }
            }
            Phase::Ask => {
                if a && ctx.right_answers {
                    match self.q.kind {
                        Kind::Spell => {
                            let expected = game::letters(&self.w.word);
                            while self.typed.len() + 1 < expected.len() {
                                self.hint_letter();
                            }
                            self.hinted = false;
                            let want = expected[self.typed.len()];
                            if let Some(k) = (0..self.tiles.len()).find(|&k| !self.used[k] && game::same(self.tiles[k], want)) {
                                self.focus = k;
                            }
                        }
                        _ => self.focus = self.q.answer,
                    }
                }
                self.ask_input(ctx, b);
            }
            Phase::Reveal { at, .. } => {
                if a && ctx.time - at > 0.3 {
                    self.next(ctx);
                } else if y {
                    self.play_word(ctx);
                } else if b {
                    self.open_quit(ctx);
                }
            }
            Phase::Result { at } => {
                if (a || b) && ctx.time - at > 0.8 {
                    if self.new_badges.is_empty() {
                        return Nav::Pop;
                    }
                    let badges = std::mem::take(&mut self.new_badges);
                    return Nav::Replace(Box::new(BadgeShow::new(ctx, badges, true)));
                }
            }
        }
        Nav::Stay
    }

    fn draw(&mut self, ctx: &mut Ctx, c: &Canvas) {
        match self.phase {
            Phase::Result { at } => self.draw_result(ctx, c, at),
            Phase::Learn => {
                self.draw_top(ctx, c);
                self.draw_learn(ctx, c);
            }
            Phase::Ready { at } => {
                self.draw_top(ctx, c);
                self.draw_ready(ctx, c, at);
            }
            phase => {
                self.draw_top(ctx, c);
                let lift = match phase {
                    Phase::Reveal { at, .. } => 24.0 * widgets::ease((ctx.time - at) as f32 / 0.25),
                    _ => 0.0,
                };
                c.clip(0.0, 44.0, cv::W, cv::H - 44.0);
                match self.q.kind {
                    Kind::Spell => self.draw_spell(ctx, c, lift),
                    _ => {
                        self.draw_prompt(ctx, c, lift);
                        self.draw_options(ctx, c, lift);
                    }
                }
                c.unclip();
                self.draw_fx(ctx, c);
                if let Phase::Reveal { right, at } = phase {
                    self.draw_feedback(ctx, c, right, at);
                }
            }
        }
        if !matches!(self.phase, Phase::Reveal { .. }) {
            self.draw_hints(ctx, c);
        }
        if let Some((sheet, _)) = &self.sheet {
            sheet.draw(ctx, c);
        }
    }
}

impl Level {
    fn shake_x(&self, time: f64) -> f32 {
        let t = (time - self.shake) as f32;
        if (0.0..0.4).contains(&t) {
            (t * 52.0).sin() * 8.0 * (1.0 - t / 0.4)
        } else {
            0.0
        }
    }

    fn draw_top(&self, ctx: &Ctx, c: &Canvas) {
        widgets::cross(c, 32.0, 30.0, 22.0, cv::MUTED);
        let (frac, color) = if matches!(self.phase, Phase::Learn | Phase::Ready { .. }) {
            ((self.card + 1) as f32 / self.learn.len().max(1) as f32, cv::YELLOW)
        } else {
            (self.done as f32 / self.total.max(1) as f32, cv::PURPLE)
        };
        widgets::bar(c, 54.0, 22.0, 498.0, 16.0, frac, color);
        if self.combo >= 2 {
            let s = format!("×{}", self.combo);
            c.text_right(&ctx.text, Face::Title, &s, 612.0, 30.0, 18.0, cv::ORANGE);
        }
    }

    fn picture(&self, ctx: &mut Ctx, c: &Canvas, w: &Word, x: f32, y: f32, s: f32) -> bool {
        let Some(tex) = w.image.as_ref().and_then(|p| ctx.image(p)) else { return false };
        c.fill(x, y, s, s, 16.0, cv::PICTURE);
        c.texture_fit(&tex, x, y, s, s, cv::WHITE);
        true
    }

    fn ask_line(&self, ctx: &Ctx, c: &Canvas, s: &str, cy: f32) {
        c.text_center(&ctx.text, Face::Bold, s, 320.0, cy, 18.0, cv::INK);
    }

    fn draw_prompt(&self, ctx: &mut Ctx, c: &Canvas, lift: f32) {
        let w = self.w.clone();
        match self.q.kind {
            Kind::Listen => {
                let (cx, cy) = (320.0, 111.0 - lift);
                let playing = ctx.sound.busy();
                let s = if playing { 1.0 + 0.05 * (ctx.time as f32 * 8.0).sin().abs() } else { 1.0 };
                c.circle(cx, cy + 6.0, 52.0 * s, cv::PURPLE_DARK);
                c.circle(cx, cy, 52.0 * s, cv::PURPLE);
                widgets::speaker(c, cx + 4.0, cy, 52.0, cv::WHITE, ctx.time, playing);
                let key = if self.pictures(ctx) { "prompt_listen" } else { "prompt_listen_word" };
                self.ask_line(ctx, c, t(key), 193.0 - lift);
            }
            Kind::ToMeaning => {
                let size = widgets::fit_size(&ctx.text, Face::Title, &w.word, 64.0, 32.0, 560.0);
                c.text_center(&ctx.text, Face::Title, &w.word, 320.0, 112.0 - lift, size, cv::INK);
                let ww = ctx.text.measure(Face::Title, &w.word, size);
                widgets::speaker(c, 320.0 + ww / 2.0 + 28.0, 112.0 - lift, 30.0, cv::PURPLE, ctx.time, ctx.sound.busy());
                self.ask_line(ctx, c, t("prompt_to_meaning"), 200.0 - lift);
            }
            Kind::Cloze => {
                let (x, y, cw, h) = (40.0, 66.0 - lift, 560.0, 160.0);
                c.fill(x, y, cw, h, 22.0, cv::SURFACE);
                let (before, after) = game::blank(&w.example, &w.word).unwrap_or_default();
                let revealed = matches!(self.phase, Phase::Reveal { .. });
                let gap = if revealed { w.word.clone() } else { String::new() };
                let size = 26.0;
                let gw = ctx.text.measure(Face::Bold, &gap, size).max(110.0);
                let total = ctx.text.measure(Face::Body, &before, size) + gw + ctx.text.measure(Face::Body, &after, size);
                let size = if total > cw - 48.0 { (size * (cw - 48.0) / total).max(16.0) } else { size };
                let gw = ctx.text.measure(Face::Bold, &gap, size).max(110.0 * size / 26.0);
                let total = ctx.text.measure(Face::Body, &before, size) + gw + ctx.text.measure(Face::Body, &after, size);
                let cy = y + 62.0;
                let mut tx = 320.0 - total / 2.0;
                tx += c.text_mid(&ctx.text, Face::Body, &before, tx, cy, size, cv::INK);
                c.fill(tx + 4.0, cy + size * 0.55, gw - 8.0, 4.0, 2.0, cv::PURPLE);
                c.text_center(&ctx.text, Face::Bold, &gap, tx + gw / 2.0, cy, size, cv::GREEN_DARK);
                tx += gw;
                c.text_mid(&ctx.text, Face::Body, &after, tx, cy, size, cv::INK);
                let tr = ctx.text.fit(Face::Body, &w.example_meaning, 15.0, cw - 48.0);
                c.text_center(&ctx.text, Face::Body, &tr, 320.0, y + 116.0, 15.0, cv::MUTED);
            }
            _ => {
                if !self.picture(ctx, c, &w, 255.0, 52.0 - lift, 136.0) {
                    let size = widgets::fit_size(&ctx.text, Face::Title, &w.meaning, 44.0, 24.0, 560.0);
                    c.text_center(&ctx.text, Face::Title, &w.meaning, 320.0, 116.0 - lift, size, cv::INK);
                }
                self.ask_line(ctx, c, t("prompt_to_word"), 209.0 - lift);
            }
        }
    }

    fn draw_options(&self, ctx: &mut Ctx, c: &Canvas, lift: f32) {
        let revealing = matches!(self.phase, Phase::Reveal { .. });
        let pictures = self.pictures(ctx);
        let shake = self.shake_x(ctx.time);
        for (i, &o) in self.q.options.clone().iter().enumerate() {
            let (x, y, w, h) = self.option_rect(ctx, i);
            let y = y - lift;
            let focused = i == self.focus && self.phase == Phase::Ask;
            let right = i == self.q.answer;
            let wrong_pick = revealing && self.picked == Some(i) && !right;
            let x = if wrong_pick { x + shake } else { x };
            let (fill, rim, edge, ink, fade) = if revealing && right {
                (cv::GREEN, cv::GREEN, cv::GREEN_DARK, cv::WHITE, 1.0)
            } else if wrong_pick {
                (cv::CORAL, cv::CORAL, cv::CORAL_DARK, cv::WHITE, 1.0)
            } else if revealing {
                (cv::WHITE, cv::LINE, cv::LINE, cv::INK, 0.3)
            } else if focused {
                (cv::WHITE, cv::PURPLE, cv::PURPLE, cv::PURPLE, 1.0)
            } else {
                (cv::WHITE, cv::LINE, cv::LINE, cv::INK, 1.0)
            };
            let y = if focused { y - 2.0 } else { y };
            widgets::outlined(c, x, y, w, h, 18.0, fill, alpha(rim, fade), alpha(edge, fade), 4.0);
            let word = game::word(&ctx.lessons, o).clone();
            if pictures {
                let inset = if revealing && (right || wrong_pick) { 6.0 } else { 10.0 };
                c.fill(x + inset, y + inset, w - 2.0 * inset, h - 2.0 * inset, 12.0, alpha(cv::WHITE, fade));
                if let Some(tex) = word.image.as_ref().and_then(|p| ctx.image(p)) {
                    c.texture_fit(&tex, x + inset, y + inset, w - 2.0 * inset, h - 2.0 * inset, alpha(cv::WHITE, fade));
                }
                continue;
            }
            let (label, face, size) = if self.q.kind == Kind::ToMeaning {
                (word.meaning.clone(), Face::Bold, 22.0)
            } else {
                (word.word.clone(), Face::Title, 26.0)
            };
            let size = widgets::fit_size(&ctx.text, face, &label, size, 14.0, w - 24.0);
            c.text_center(&ctx.text, face, &label, x + w / 2.0, y + h / 2.0, size, alpha(ink, fade));
        }
    }

    fn draw_spell(&self, ctx: &mut Ctx, c: &Canvas, lift: f32) {
        let w = self.w.clone();
        let has_picture = self.picture(ctx, c, &w, 103.0, 50.0 - lift, 116.0);
        let tx = if has_picture { 250.0 } else { 320.0 - ctx.text.measure(Face::Title, &w.meaning, 32.0) / 2.0 };
        let size = widgets::fit_size(&ctx.text, Face::Title, &w.meaning, 32.0, 20.0, 600.0 - tx);
        c.text_mid(&ctx.text, Face::Title, &w.meaning, tx, 98.0 - lift, size, cv::INK);
        let sub = format!("{} · Y {}", t("prompt_spell"), t("sound"));
        c.text_mid(&ctx.text, Face::Body, &sub, tx + 2.0, 136.0 - lift, 15.0, cv::MUTED);

        let expected = game::letters(&w.word);
        let n = expected.len();
        let slot = ((600.0 - (n as f32 - 1.0) * 8.0) / n as f32).min(46.0);
        let x0 = 320.0 - (n as f32 * slot + (n as f32 - 1.0) * 8.0) / 2.0 + self.shake_x(ctx.time);
        let revealing = matches!(self.phase, Phase::Reveal { .. });
        for k in 0..n {
            let x = x0 + k as f32 * (slot + 8.0);
            let typed = self.typed.get(k).map(|t| t.0);
            let ok = typed.is_some_and(|ch| game::same(ch, expected[k]));
            let (line, ink) = if revealing {
                if ok {
                    (cv::GREEN, cv::GREEN)
                } else {
                    (cv::CORAL, cv::CORAL)
                }
            } else if k == self.typed.len() {
                (cv::PURPLE, cv::INK)
            } else {
                (cv::LINE, cv::INK)
            };
            c.fill(x, 252.0 - lift, slot, 4.0, 2.0, line);
            if let Some(ch) = typed {
                let size = (slot * 0.82).min(38.0);
                c.text_center(&ctx.text, Face::Title, &ch.to_string(), x + slot / 2.0, 222.0 - lift, size, ink);
            }
        }
        if revealing {
            return;
        }
        let m = self.tiles.len();
        let tile = ((600.0 - (m as f32 - 1.0) * 8.0) / m as f32).min(50.0);
        let x0 = 320.0 - (m as f32 * tile + (m as f32 - 1.0) * 8.0) / 2.0;
        for (k, &ch) in self.tiles.iter().enumerate() {
            if self.used[k] {
                continue;
            }
            let x = x0 + k as f32 * (tile + 8.0);
            let focused = k == self.focus;
            let y = if focused { 293.0 } else { 296.0 };
            let (rim, ink) = if focused { (cv::PURPLE, cv::PURPLE) } else { (cv::LINE, cv::INK) };
            widgets::outlined(c, x, y, tile, 58.0, 14.0, cv::WHITE, rim, rim, 4.0);
            c.text_center(&ctx.text, Face::Title, &ch.to_string(), x + tile / 2.0, y + 28.0, (tile * 0.56).min(28.0), ink);
        }
    }

    fn draw_ready(&self, ctx: &Ctx, c: &Canvas, at: f64) {
        let p = widgets::pop((ctx.time - at) as f32 / 0.4);
        let (cx, cy) = (320.0, 170.0);
        widgets::rays(c, cx, cy, 70.0, 112.0, 18, ctx.time as f32 * 20.0, alpha(cv::YELLOW, 0.28));
        c.circle(cx, cy + 6.0, 70.0 * p, cv::GREEN_DARK);
        c.circle(cx, cy, 70.0 * p, cv::GREEN);
        widgets::check(c, cx, cy, 70.0 * p, cv::WHITE);
        c.text_center(&ctx.text, Face::Title, t("learned_title"), 320.0, 296.0, 32.0, cv::INK);
        let sub = fill("learned_sub", &[&self.learn.len(), &self.total]);
        c.text_center(&ctx.text, Face::Body, &sub, 320.0, 336.0, 17.0, cv::MUTED);
    }

    fn draw_learn(&self, ctx: &mut Ctx, c: &Canvas) {
        let w = self.w.clone();
        let label = fill("learn_n", &[&(self.card + 1), &self.learn.len()]);
        let lw = ctx.text.measure(Face::Bold, &label, 13.0) + 24.0;
        c.fill(320.0 - lw / 2.0, 52.0, lw, 24.0, 12.0, cv::YELLOW);
        c.text_center(&ctx.text, Face::Bold, &label, 320.0, 64.0, 13.0, cv::INK);
        if self.card > 0 {
            widgets::chevron(c, 36.0, 196.0, -28.0, 4.0, cv::LINE);
        }
        if self.card + 1 < self.learn.len() {
            widgets::chevron(c, 604.0, 196.0, 28.0, 4.0, cv::LINE);
        }
        let pic = self.picture(ctx, c, &w, 250.0, 86.0, 140.0);
        let top = if pic { 258.0 } else { 150.0 };
        let size = widgets::fit_size(&ctx.text, Face::Title, &w.word, 48.0, 24.0, 480.0);
        c.text_center(&ctx.text, Face::Title, &w.word, 320.0, top, size, cv::INK);
        let ww = ctx.text.measure(Face::Title, &w.word, size);
        widgets::speaker(c, 320.0 + ww / 2.0 + 30.0, top, 30.0, cv::PURPLE, ctx.time, ctx.sound.busy());
        c.text_center(&ctx.text, Face::Bold, &w.meaning, 320.0, top + 40.0, 20.0, cv::SOFT);
        if !w.example.is_empty() {
            let ex = ctx.text.fit(Face::Body, &w.example, 16.0, 560.0);
            c.text_center(&ctx.text, Face::Body, &ex, 320.0, top + 78.0, 16.0, cv::INK);
            let tr = ctx.text.fit(Face::Body, &w.example_meaning, 14.0, 560.0);
            c.text_center(&ctx.text, Face::Body, &tr, 320.0, top + 102.0, 14.0, cv::MUTED);
        }
    }

    fn draw_fx(&self, ctx: &Ctx, c: &Canvas) {
        for f in &self.fx {
            let age = (ctx.time - f.born) as f32;
            let y = f.y - 10.0 - age * 50.0;
            let a = (1.0 - age).clamp(0.0, 1.0);
            c.text_center(&ctx.text, Face::Title, &f.text, f.x, y + 2.0, 32.0, alpha(cv::WHITE, a));
            c.text_center(&ctx.text, Face::Title, &f.text, f.x, y, 32.0, alpha(cv::rgb(0xffb020), a));
        }
    }

    fn draw_feedback(&self, ctx: &mut Ctx, c: &Canvas, right: bool, at: f64) {
        let y = FEEDBACK_Y + (cv::H - FEEDBACK_Y) * (1.0 - widgets::ease((ctx.time - at) as f32 / 0.22));
        let (bg, ink, button, edge) = if right {
            (cv::GREEN_SOFT, cv::GREEN_DARK, cv::GREEN, cv::GREEN_DARK)
        } else {
            (cv::CORAL_SOFT, cv::CORAL_DARK, cv::CORAL, cv::CORAL_DARK)
        };
        c.fill(0.0, y, cv::W, cv::H - y + 4.0, 0.0, bg);
        let w = self.w.clone();
        let mut tx = 30.0;
        if let Some(tex) = w.image.as_ref().and_then(|p| ctx.image(p)) {
            c.fill(30.0, y + 20.0, 80.0, 80.0, 16.0, cv::WHITE);
            c.texture_fit(&tex, 30.0, y + 20.0, 80.0, 80.0, cv::WHITE);
            tx = 128.0;
        }
        let title = if !right {
            t("answer_is").to_string()
        } else if self.combo >= 3 {
            fill("combo_n", &[&self.combo])
        } else {
            self.praise.to_string()
        };
        c.text_mid(&ctx.text, Face::Title, &title, tx, y + 38.0, 24.0, ink);
        let ww = c.text_mid(&ctx.text, Face::Title, &w.word, tx, y + 72.0, 18.0, cv::INK);
        let meaning = format!(" · {}", w.meaning);
        c.text_mid(&ctx.text, Face::Body, &meaning, tx + ww, y + 72.0, 16.0, cv::INK);
        if !w.example.is_empty() {
            let ex = ctx.text.fit(Face::Body, &w.example, 14.0, 466.0 - tx - 12.0);
            c.text_mid(&ctx.text, Face::Body, &ex, tx, y + 96.0, 14.0, cv::SOFT);
        }
        let (bx, by) = (472.0, y + 34.0);
        widgets::block(c, bx, by, 138.0, 52.0, 16.0, button, edge, 5.0);
        let label = if right { t("next") } else { t("got_it") };
        let lw = ctx.text.measure(Face::Bold, label, 18.0) + 26.0;
        let lx = bx + (138.0 - lw) / 2.0;
        c.circle(lx + 9.0, by + 26.0, 10.0, cv::WHITE);
        c.text_center(&ctx.text, Face::Bold, "A", lx + 9.0, by + 26.0, 11.0, ink);
        c.text_mid(&ctx.text, Face::Bold, label, lx + 26.0, by + 26.0, 18.0, cv::WHITE);
    }

    fn draw_hints(&self, ctx: &Ctx, c: &Canvas) {
        let h: Vec<(&str, &str)> = match self.phase {
            Phase::Learn if self.card + 1 >= self.learn.len() => {
                vec![("A", t("start_test")), ("←", t("turn_page")), ("Y", t("listen")), ("B", t("quit"))]
            }
            Phase::Learn => vec![("A", t("next_card")), ("←→", t("turn_page")), ("Y", t("listen")), ("B", t("quit"))],
            Phase::Ready { .. } => vec![("A", t("start_test")), ("B", t("back"))],
            Phase::Result { .. } => vec![("A", t("done"))],
            _ if self.q.kind == Kind::Spell => {
                vec![("A", t("place")), ("B", t("delete")), ("←→", t("letters")), ("X", t("hint")), ("Y", t("sound"))]
            }
            _ if self.pictures(ctx) => vec![("A", t("choose")), ("←→", t("move")), ("Y", t("listen")), ("B", t("quit"))],
            _ => vec![("A", t("choose")), ("←→↑↓", t("move")), ("Y", t("sound")), ("B", t("quit"))],
        };
        widgets::hints(ctx, c, &h, false);
    }

    fn draw_result(&self, ctx: &mut Ctx, c: &Canvas, at: f64) {
        let since = (ctx.time - at) as f32;
        c.fill(0.0, 0.0, cv::W, 196.0, 0.0, cv::PURPLE);
        c.clip(0.0, 0.0, cv::W, 196.0);
        widgets::rays(c, 320.0, 100.0, 0.0, 520.0, 20, ctx.time as f32 * 10.0, alpha(cv::WHITE, 0.1));
        c.unclip();
        let s = widgets::pop(since / 0.45);
        c.text_center(&ctx.text, Face::Title, t("lesson_done"), 320.0, 62.0, 40.0 * s, cv::WHITE);
        let set = match self.scope {
            Scope::Review => t("today_review").to_string(),
            Scope::Mistakes => t("scope_mistakes").to_string(),
            Scope::All => t("scope_all").to_string(),
            Scope::Unit => ctx
                .lesson()
                .and_then(|l| unit_label(&ctx.lessons[l].id))
                .unwrap_or_else(|| t("scope_unit").to_string()),
        };
        let sub = fill("result_sub", &[&set, &self.results.len()]);
        c.text_center(&ctx.text, Face::Body, &sub, 320.0, 111.0, 16.0, alpha(cv::WHITE, 0.85));

        let first = self.results.iter().filter(|r| r.1).count();
        let pct = (first * 100).checked_div(self.results.len()).unwrap_or(0);
        let secs = self.seconds.round() as u32;
        let tiles: [(&str, String, Color, Color); 3] = [
            (t("xp"), format!("+{}", self.xp), cv::YELLOW, cv::YELLOW_DARK),
            (t("first_try"), format!("{pct}%"), cv::GREEN, cv::GREEN_DARK),
            (t("time"), format!("{}:{:02}", secs / 60, secs % 60), cv::BLUE, cv::BLUE_DARK),
        ];
        let w = (552.0 - 28.0) / 3.0;
        for (k, (label, value, color, dark)) in tiles.iter().enumerate() {
            let p = widgets::pop((since - 0.1 * k as f32) / 0.4);
            if p <= 0.01 {
                continue;
            }
            let (tw, th) = (w * p, 96.0 * p);
            let x = 44.0 + k as f32 * (w + 14.0) + (w - tw) / 2.0;
            let y = 142.0 + (96.0 - th) / 2.0;
            c.fill(x, y, tw, th, 18.0, *color);
            c.fill(x + 3.0, y + 28.0, tw - 6.0, th - 31.0, 15.0, cv::WHITE);
            c.fill(x + 3.0, y + 28.0, tw - 6.0, 16.0, 0.0, cv::WHITE);
            c.text_center(&ctx.text, Face::Bold, label, x + tw / 2.0, y + 15.0, 13.0 * p, cv::WHITE);
            c.text_center(&ctx.text, Face::Title, value, x + tw / 2.0, y + 63.0 * p, 30.0 * p, *dark);
        }
        self.draw_chips(ctx, c, since);
        if self.streak > 0 && since > 1.0 {
            let p = widgets::pop((since - 1.0) / 0.4);
            let s = fill("streak_up", &[&self.streak]);
            let sw = ctx.text.measure(Face::Title, &s, 22.0 * p);
            widgets::flame(ctx, c, 320.0 - sw / 2.0 - 16.0, 372.0, 26.0 * p);
            c.text_center(&ctx.text, Face::Title, &s, 320.0 + 8.0, 373.0, 22.0 * p, cv::ORANGE);
        }
        widgets::confetti(c, since);
    }

    fn draw_chips(&self, ctx: &Ctx, c: &Canvas, since: f32) {
        let chips: Vec<(String, bool)> =
            self.results.iter().map(|(r, ok)| (game::word(&ctx.lessons, *r).word.clone(), *ok)).collect();
        let width = |s: &str| ctx.text.measure(Face::Bold, s, 14.0) + 44.0;
        let mut rows: Vec<Vec<usize>> = vec![Vec::new()];
        let mut used = 0.0;
        for (k, (word, _)) in chips.iter().enumerate() {
            let w = width(word);
            if used + w > 560.0 && !rows.last().unwrap().is_empty() {
                rows.push(Vec::new());
                used = 0.0;
            }
            rows.last_mut().unwrap().push(k);
            used += w + 8.0;
        }
        for (r, row) in rows.iter().enumerate().take(2) {
            let total: f32 = row.iter().map(|&k| width(&chips[k].0) + 8.0).sum::<f32>() - 8.0;
            let mut x = 320.0 - total / 2.0;
            let y = 270.0 + r as f32 * 38.0;
            for &k in row {
                let a = ((since - 0.4 - k as f32 * 0.06) / 0.3).clamp(0.0, 1.0);
                let (word, ok) = &chips[k];
                let w = width(word);
                let (bg, ink) = if *ok { (cv::GREEN_SOFT, cv::GREEN_DARK) } else { (cv::CORAL_SOFT, cv::CORAL_DARK) };
                c.fill(x, y, w, 30.0, 12.0, alpha(bg, a));
                if *ok {
                    widgets::check(c, x + 16.0, y + 15.0, 13.0, alpha(ink, a));
                } else {
                    widgets::cross(c, x + 16.0, y + 15.0, 13.0, alpha(ink, a));
                }
                c.text_mid(&ctx.text, Face::Bold, word, x + 28.0, y + 15.0, 14.0, alpha(ink, a));
                x += w + 8.0;
            }
        }
    }
}
