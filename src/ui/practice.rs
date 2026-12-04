//! Practice: hear the word, see its picture and meaning, and spell it on a
//! small keyboard (see wordbook::practice). The D-pad moves on the keys, A
//! presses one, X lights the next letter, Y reads the word again, B leaves.
//! A wrong key flashes red and fills nothing. Each word's first try goes to
//! the history; the result shows how many were right the first time and
//! which need more practice.

use super::app::{Ctx, Nav, Screen};
use super::canvas::{self as cv, alpha, Canvas};
use super::input::Button;
use super::text::Face;
use super::widgets;
use wordbook::i18n::{fill, t};
use wordbook::lesson::{self, Lesson};
use wordbook::practice::{columns, is_han, keyboard, practisable, Round, Spelling};

const FLASH: f64 = 0.38;
const NEXT_AFTER: f64 = 1.3;

pub struct Practice {
    lesson: Lesson,
    chinese: bool,
    /// Decoy characters for Chinese: the characters of the whole book.
    pool: Vec<char>,
    round: Round,
    spelling: Option<Spelling>,
    keys: Vec<char>,
    focus: usize,
    wrong: Option<(usize, f64)>,
    hint: Option<usize>,
    right_at: Option<f64>,
    filled_at: Option<(usize, f64)>,
    choice: usize,
    result_at: f64,
}

fn book_characters(lesson: &Lesson) -> Vec<char> {
    let mut chars: Vec<char> = Vec::new();
    let mut add = |l: &Lesson| {
        for w in &l.words {
            for ch in w.word.chars().filter(|c| is_han(*c)) {
                if !chars.contains(&ch) {
                    chars.push(ch);
                }
            }
        }
    };
    add(lesson);
    if let Some(book) = lesson.dir.parent() {
        if let Ok(entries) = std::fs::read_dir(book) {
            for entry in entries.flatten() {
                if entry.path() != lesson.dir {
                    if let Ok(other) = lesson::load(&entry.path()) {
                        add(&other);
                    }
                }
            }
        }
    }
    chars
}

impl Practice {
    pub fn new(ctx: &mut Ctx, lesson: Lesson) -> Practice {
        let chinese = lesson.chinese();
        let pool = if chinese { book_characters(&lesson) } else { Vec::new() };
        ctx.text.need(&pool.iter().collect::<String>());
        let words: Vec<usize> =
            (0..lesson.words.len()).filter(|&k| practisable(&lesson.words[k].word, chinese)).collect();
        let round = Round::new(&words, &mut ctx.rng);
        let mut p = Practice {
            lesson,
            chinese,
            pool,
            round,
            spelling: None,
            keys: Vec::new(),
            focus: 0,
            wrong: None,
            hint: None,
            right_at: None,
            filled_at: None,
            choice: 0,
            result_at: 0.0,
        };
        p.setup(ctx);
        p
    }

    fn setup(&mut self, ctx: &mut Ctx) {
        self.spelling = None;
        self.right_at = None;
        self.wrong = None;
        self.hint = None;
        self.filled_at = None;
        let Some(k) = self.round.current() else {
            self.result_at = ctx.time;
            return;
        };
        let word = self.lesson.words[k].clone();
        self.spelling = Some(Spelling::new(&word.word, self.chinese));
        self.keys = keyboard(&word.word, self.chinese, &self.pool, &mut ctx.rng);
        self.focus = 0;
        ctx.sound.play([word.audio.clone()]);
    }

    fn press(&mut self, ctx: &mut Ctx, key: usize) {
        let Some(spelling) = self.spelling.as_mut() else { return };
        self.focus = key;
        let at = spelling.at();
        if spelling.press(self.keys[key]) {
            self.hint = None;
            self.filled_at = at.map(|i| (i, ctx.time));
            if spelling.done() {
                self.right_at = Some(ctx.time);
                let clean = spelling.clean();
                let word = self.lesson.words[self.round.current().unwrap_or(0)].clone();
                if let Some(right) = self.round.finish(clean) {
                    ctx.record_practice(&word.id, &self.lesson.id, right);
                }
                ctx.sound.play([word.audio.clone()]);
            }
        } else {
            self.wrong = Some((key, ctx.time));
        }
    }
}

impl Screen for Practice {
    fn update(&mut self, ctx: &mut Ctx) -> Nav {
        if self.round.words == 0 {
            ctx.toast(t("nothing_to_practise"));
            return Nav::Pop;
        }
        let i = &ctx.input;
        if i.pressed(Button::B) {
            return Nav::Pop;
        }
        if self.round.over() && self.right_at.is_none_or(|at| ctx.time - at > NEXT_AFTER) {
            if self.spelling.is_some() {
                self.spelling = None;
                self.result_at = ctx.time;
            }
            if i.pressed(Button::Left) || i.pressed(Button::Right) {
                self.choice = 1 - self.choice;
            } else if i.pressed(Button::A) {
                if self.choice == 1 {
                    return Nav::Pop;
                }
                let words: Vec<usize> = (0..self.lesson.words.len())
                    .filter(|&k| practisable(&self.lesson.words[k].word, self.chinese))
                    .collect();
                self.round = Round::new(&words, &mut ctx.rng);
                self.choice = 0;
                self.setup(ctx);
            }
            return Nav::Stay;
        }
        if let Some(at) = self.right_at {
            if ctx.time - at > NEXT_AFTER {
                self.setup(ctx);
            }
            return Nav::Stay;
        }
        if self.wrong.is_some_and(|(_, at)| ctx.time - at > FLASH) {
            self.wrong = None;
        }
        let n = self.keys.len();
        let cols = columns(n);
        let col = self.focus % cols;
        if i.pressed(Button::Left) && col > 0 {
            self.focus -= 1;
        } else if i.pressed(Button::Right) && col + 1 < cols && self.focus + 1 < n {
            self.focus += 1;
        } else if i.pressed(Button::Up) && self.focus >= cols {
            self.focus -= cols;
        } else if i.pressed(Button::Down) && self.focus + cols < n {
            self.focus += cols;
        } else if i.pressed(Button::A) {
            self.press(ctx, self.focus);
        } else if i.pressed(Button::X) {
            if let Some(want) = self.spelling.as_mut().and_then(Spelling::hint) {
                self.hint = self.keys.iter().position(|k| k.to_lowercase().next() == Some(want));
                if let Some(k) = self.hint {
                    self.focus = k;
                }
            }
        } else if i.pressed(Button::Y) {
            if let Some(k) = self.round.current() {
                ctx.sound.play([self.lesson.words[k].audio.clone()]);
            }
        }
        Nav::Stay
    }

    fn draw(&mut self, ctx: &mut Ctx, c: &Canvas) {
        if self.spelling.is_none() {
            self.draw_result(ctx, c);
            return;
        }
        let Some(k) = self.round.current().or_else(|| self.right_at.and(self.round.first_right.last().copied())) else {
            return;
        };
        let word = self.lesson.words[k].clone();
        let (pos, total) = self.round.progress();
        let done = pos + usize::from(self.right_at.is_some() && !self.round.over());
        c.text_mid(&ctx.text, Face::Title, t("practice"), 24.0, 31.0, 23.0, cv::INK);
        widgets::bar(c, 104.0, 24.0, 440.0, 13.0, done as f32 / total.max(1) as f32, cv::PURPLE);
        let count = format!("{} / {total}", (pos + 1).min(total));
        c.text_right(&ctx.text, Face::Bold, &count, 616.0, 31.0, 16.0, cv::MUTED);

        // The prompt: picture, meaning and the speaker.
        let meaning = if self.chinese { blank(&word.meaning, &word.word) } else { word.meaning.clone() };
        let size = widgets::fit_size(&ctx.text, Face::Title, &meaning, 32.0, 18.0, 360.0);
        let mw = ctx.text.measure(Face::Title, &meaning, size).max(60.0);
        let x0 = (cv::W - (128.0 + 22.0 + mw)) / 2.0;
        c.fill(x0 - 2.0, 66.0, 132.0, 132.0, 24.0, cv::LINE);
        widgets::picture(ctx, c, word.image.as_deref(), x0, 68.0, 128.0, 128.0, 22.0);
        c.text_mid(&ctx.text, Face::Title, &meaning, x0 + 150.0, 112.0, size, cv::INK);
        if self.chinese && !word.example.is_empty() {
            let ex = ctx.text.fit(Face::Bold, &blank(&word.example, &word.word), 17.0, 360.0);
            c.text_mid(&ctx.text, Face::Bold, &ex, x0 + 150.0, 142.0, 17.0, cv::MUTED);
        }
        c.circle(x0 + 171.0, 172.0, 21.0, cv::rgb(0xfef3c7));
        widgets::speaker(c, x0 + 171.0, 172.0, 24.0, cv::rgb(0xb45309), ctx.time, ctx.sound.busy());

        // The slots.
        let spelling = self.spelling.clone().unwrap_or_else(|| Spelling::new(&word.word, self.chinese));
        let n = spelling.chars.len();
        let slot = ((600.0 - (n as f32 - 1.0) * 6.0) / n as f32).clamp(14.0, 50.0);
        let gap_w = |i: usize| if spelling.chars[i] == ' ' { 16.0 } else { slot };
        let total_w: f32 = (0..n).map(gap_w).sum::<f32>() + (n as f32 - 1.0) * 6.0;
        let mut x = (cv::W - total_w) / 2.0;
        let fs = slot * if self.chinese { 0.72 } else { 0.62 };
        let won = self.right_at.is_some();
        for i in 0..n {
            let w = gap_w(i);
            let ch = spelling.chars[i].to_string();
            if spelling.chars[i] == ' ' {
                x += w + 6.0;
                continue;
            }
            if !spelling.typed(i) {
                c.text_center(&ctx.text, Face::Title, &ch, x + w / 2.0, 240.0, fs, cv::INK);
                x += w + 6.0;
                continue;
            }
            let popping = self
                .filled_at
                .filter(|(k, at)| *k == i && ctx.time - at < 0.25)
                .map(|(_, at)| widgets::pop(((ctx.time - at) / 0.25) as f32));
            let grow = popping.unwrap_or(1.0);
            let (sw, sh) = (w * grow, 58.0 * grow);
            let (sx, sy) = (x + (w - sw) / 2.0, 211.0 + (58.0 - sh) / 2.0);
            let current = !won && spelling.at() == Some(i);
            let (rim, fill) = if won {
                (cv::GREEN, cv::GREEN_SOFT)
            } else if current {
                (cv::PURPLE, cv::WHITE)
            } else {
                (cv::LINE, cv::WHITE)
            };
            if current {
                c.fill(sx - 4.0, sy - 4.0, sw + 8.0, sh + 8.0, 15.0, cv::rgb(0xe4ddff));
            }
            c.fill(sx, sy, sw, sh, 12.0, rim);
            c.fill(sx + 3.0, sy + 3.0, sw - 6.0, sh - 6.0, 9.0, fill);
            if spelling.filled[i] {
                let ink = if won { cv::GREEN_DARK } else { cv::PURPLE_DARK };
                c.text_center(&ctx.text, Face::Title, &ch, x + w / 2.0, 240.0, fs * grow, ink);
            }
            x += w + 6.0;
        }
        if let Some(at) = self.right_at {
            let t = ((ctx.time - at) / 1.0) as f32;
            if t < 1.0 {
                for s in 0..3 {
                    let cx = cv::W / 2.0 - 40.0 + s as f32 * 40.0;
                    widgets::star(c, cx, 190.0 - t * 30.0, 14.0 * (1.0 + 0.3 * t), alpha(cv::YELLOW, 1.0 - t));
                }
            }
        }

        // The keyboard.
        let keys = self.keys.len();
        let cols = columns(keys);
        let rows = keys.div_ceil(cols);
        let kw = if cols == 5 { 100.0 } else { 86.0 };
        let kh = if rows <= 2 { 58.0 } else { 42.0 };
        let grid_w = cols as f32 * kw + (cols as f32 - 1.0) * 10.0;
        let ky = if rows <= 2 { 296.0 } else { 288.0 };
        let font = if rows <= 2 { 30.0 } else { 24.0 } * if self.chinese { 1.05 } else { 1.0 };
        for (k, key) in self.keys.iter().enumerate() {
            let (col, row) = (k % cols, k / cols);
            let x = (cv::W - grid_w) / 2.0 + col as f32 * (kw + 10.0);
            let mut y = ky + row as f32 * (kh + 10.0);
            let wrong = self.wrong.filter(|(w, _)| *w == k);
            let shake = wrong.map_or(0.0, |(_, at)| {
                ((ctx.time - at) * 60.0).sin() as f32 * 6.0 * (1.0 - ((ctx.time - at) / FLASH) as f32).max(0.0)
            });
            let focused = k == self.focus && !won;
            if focused {
                y -= 2.0;
            }
            let x = x + shake;
            let label = key.to_string();
            if wrong.is_some() {
                widgets::block(c, x, y, kw, kh, 16.0, cv::CORAL, cv::CORAL_DARK, 5.0);
                c.text_center(&ctx.text, Face::Title, &label, x + kw / 2.0, y + kh / 2.0, font, cv::WHITE);
            } else if focused {
                widgets::block(c, x, y, kw, kh, 16.0, cv::PURPLE, cv::PURPLE_DARK, 5.0);
                c.text_center(&ctx.text, Face::Title, &label, x + kw / 2.0, y + kh / 2.0, font, cv::WHITE);
            } else {
                if self.hint == Some(k) {
                    let pulse = 0.5 + 0.5 * (ctx.time * 7.0).sin() as f32;
                    c.fill(
                        x - 6.0 * pulse,
                        y - 6.0 * pulse,
                        kw + 12.0 * pulse,
                        kh + 12.0 * pulse,
                        20.0,
                        alpha(cv::YELLOW, 0.9 - 0.6 * pulse),
                    );
                }
                widgets::card(c, x, y, kw, kh, 16.0, false);
                c.text_center(&ctx.text, Face::Title, &label, x + kw / 2.0, y + kh / 2.0, font, cv::INK);
            }
        }
        widgets::hints(
            ctx,
            c,
            &[("A", t("press")), ("←→", t("move")), ("X", t("hint")), ("Y", t("hear_again")), ("B", t("quit"))],
            false,
        );
    }
}

impl Practice {
    fn draw_result(&mut self, ctx: &mut Ctx, c: &Canvas) {
        let stars = self.round.stars();
        let since = (ctx.time - self.result_at) as f32;
        for s in 0..3 {
            let cx = cv::W / 2.0 - 90.0 + s as f32 * 90.0;
            let on = (s as u32) < stars;
            let grow = if on { widgets::pop((since - s as f32 * 0.15) / 0.4).max(0.01) } else { 1.0 };
            if on {
                widgets::star(c, cx, 118.0, 42.0 * grow, cv::YELLOW_DARK);
                widgets::star(c, cx, 112.0, 42.0 * grow, cv::YELLOW);
            } else {
                widgets::star(c, cx, 112.0, 42.0, cv::LINE);
            }
        }
        let title = match stars {
            3 => t("result_3"),
            2 => t("result_2"),
            _ => t("result_1"),
        };
        c.text_center(&ctx.text, Face::Title, title, cv::W / 2.0, 196.0, 34.0, cv::INK);
        let right = fill("first_right", &[&self.round.first_right.len(), &self.round.words]);
        c.text_center(&ctx.text, Face::Bold, &right, cv::W / 2.0, 234.0, 19.0, cv::SOFT);
        let mut slipped: Vec<String> = self.round.slipped.iter().map(|&k| self.lesson.words[k].word.clone()).collect();
        slipped.dedup();
        if !slipped.is_empty() {
            c.text_center(&ctx.text, Face::Bold, t("to_practise"), cv::W / 2.0, 266.0, 14.0, cv::MUTED);
            let widths: Vec<f32> =
                slipped.iter().take(6).map(|w| ctx.text.measure(Face::Bold, w, 16.0) + 24.0).collect();
            let total: f32 = widths.iter().sum::<f32>() + 8.0 * (widths.len() as f32 - 1.0);
            let mut x = (cv::W - total.min(600.0)) / 2.0;
            for (w, word) in widths.iter().zip(slipped.iter()) {
                c.fill(x, 280.0, *w, 30.0, 12.0, cv::CORAL_SOFT);
                c.text_center(&ctx.text, Face::Bold, word, x + w / 2.0, 295.0, 16.0, cv::CORAL_DARK);
                x += w + 8.0;
            }
        }
        for (k, label) in [t("practise_again"), t("back")].iter().enumerate() {
            let x = cv::W / 2.0 - 179.0 + k as f32 * 188.0;
            let focused = k == self.choice;
            if focused {
                widgets::block(c, x, 346.0, 170.0, 58.0, 18.0, cv::PURPLE, cv::PURPLE_DARK, 5.0);
            } else {
                widgets::card(c, x, 346.0, 170.0, 58.0, 18.0, false);
            }
            let ink = if focused { cv::WHITE } else { cv::INK };
            c.text_center(&ctx.text, Face::Title, label, x + 85.0, 375.0, 22.0, ink);
        }
        if stars == 3 {
            widgets::confetti(c, since);
        }
        widgets::hints(ctx, c, &[("A", t("ok")), ("←→", t("choose")), ("B", t("back"))], false);
    }
}

/// `text` with the word's characters left blank, for a Chinese prompt.
fn blank(text: &str, word: &str) -> String {
    text.chars().map(|c| if is_han(c) && word.contains(c) { '＿' } else { c }).collect()
}
