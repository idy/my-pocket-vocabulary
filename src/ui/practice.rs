//! Practice and the 10-key spelling session it shares with Review today,
//! the only two places the app asks for spelling.
//!
//! Hear the word, see its picture and meaning, and spell it on a small
//! keyboard (see wordbook::practice). The D-pad moves on the keys, A presses
//! one, X lights the next letter, Y reads the word again, B leaves. A wrong
//! key flashes red and fills nothing. Each word's first try goes to the
//! history under the active mode (`practice` or `review`); a word missed at
//! its first try is due again today, which Practice's result page says.

use super::app::{Ctx, Nav, Screen};
use super::canvas::{self as cv, alpha, Canvas};
use super::input::Button;
use super::text::Face;
use super::widgets;
use raylib_sys::Color;
use wordbook::i18n::{fill, t};
use wordbook::lesson::{self, Lesson, Word};
use wordbook::practice::{columns, is_han, keyboard, practisable, Round, Spelling};

const FLASH: f64 = 0.38;
const NEXT_AFTER: f64 = 1.3;

/// One item in a spelling session (strictly single-language within one session).
#[derive(Clone, Debug)]
pub struct SpellItem {
    pub word: Word,
    pub lesson_id: String,
    pub unit_caption: Option<String>,
}

/// Action returned by `SpellSession::update` so wrapper screens (`Practice`,
/// `Review`) can handle restart or `L/R` scope changes.
pub enum SpellOutcome {
    Stay,
    Pop,
    Restart,
    SwitchScope(i32),
}

/// Reusable 10/12-key spelling interaction engine shared by Practice and Review today.
pub struct SpellSession {
    pub title: String,
    pub scope_pill: Option<String>,
    pub mode: &'static str,
    pub accent: Color,
    pub accent_dark: Color,
    pub show_boxes: bool,
    pub allow_scope_switch: bool,
    pub items: Vec<SpellItem>,
    pub chinese: bool,
    pub pool: Vec<char>,
    pub round: Round,
    spelling: Option<Spelling>,
    keys: Vec<char>,
    focus: usize,
    wrong: Option<(usize, f64)>,
    hint: Option<usize>,
    right_at: Option<f64>,
    filled_at: Option<(usize, f64)>,
    choice: usize,
    result_at: f64,
    /// Number of active mistakes graduated (`box >= 2`) during this round.
    pub cleared_mistakes: usize,
}

impl SpellSession {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        ctx: &mut Ctx,
        title: String,
        scope_pill: Option<String>,
        mode: &'static str,
        accent: Color,
        accent_dark: Color,
        show_boxes: bool,
        allow_scope_switch: bool,
        items: Vec<SpellItem>,
        chinese: bool,
        pool: Vec<char>,
    ) -> SpellSession {
        let mut chars = title.clone();
        if let Some(p) = &scope_pill {
            chars.push_str(p);
        }
        for c in &pool {
            chars.push(*c);
        }
        for it in &items {
            chars.push_str(&it.word.word);
            chars.push_str(&it.word.meaning);
            chars.push_str(&it.word.example);
            if let Some(u) = &it.unit_caption {
                chars.push_str(u);
            }
        }
        ctx.text.need(&chars);

        let indices: Vec<usize> = (0..items.len()).filter(|&k| practisable(&items[k].word.word, chinese)).collect();
        let round = Round::new(&indices, &mut ctx.rng);
        let mut s = SpellSession {
            title,
            scope_pill,
            mode,
            accent,
            accent_dark,
            show_boxes,
            allow_scope_switch,
            items,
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
            cleared_mistakes: 0,
        };
        s.setup(ctx);
        s
    }

    pub fn is_empty(&self) -> bool {
        self.round.words == 0
    }

    /// Whether the round is over and its result page is showing.
    pub fn showing_result(&self) -> bool {
        self.spelling.is_none() && self.round.over()
    }

    pub fn restart(&mut self, ctx: &mut Ctx) {
        let indices: Vec<usize> =
            (0..self.items.len()).filter(|&k| practisable(&self.items[k].word.word, self.chinese)).collect();
        self.round = Round::new(&indices, &mut ctx.rng);
        self.choice = 0;
        self.cleared_mistakes = 0;
        self.setup(ctx);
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
        let word = self.items[k].word.clone();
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
                let item = self.items[self.round.current().unwrap_or(0)].clone();
                if let Some(right) = self.round.finish(clean) {
                    let was_mistake = ctx.progress.is_mistake(&item.word.id);
                    ctx.record_mode(&item.word.id, &item.lesson_id, self.mode, right);
                    if was_mistake && !ctx.progress.is_mistake(&item.word.id) {
                        self.cleared_mistakes += 1;
                    }
                }
                ctx.sound.play([item.word.audio.clone()]);
            }
        } else {
            self.wrong = Some((key, ctx.time));
        }
    }

    pub fn update(&mut self, ctx: &mut Ctx) -> SpellOutcome {
        let i = &ctx.input;
        if i.pressed(Button::B) {
            return SpellOutcome::Pop;
        }
        if self.allow_scope_switch {
            if i.pressed(Button::L) {
                return SpellOutcome::SwitchScope(-1);
            }
            if i.pressed(Button::R) {
                return SpellOutcome::SwitchScope(1);
            }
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
                    return SpellOutcome::Pop;
                }
                return SpellOutcome::Restart;
            }
            return SpellOutcome::Stay;
        }
        if let Some(at) = self.right_at {
            if ctx.time - at > NEXT_AFTER {
                self.setup(ctx);
            }
            return SpellOutcome::Stay;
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
        } else if i.pressed(Button::A) && n > 0 {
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
                ctx.sound.play([self.items[k].word.audio.clone()]);
            }
        }
        SpellOutcome::Stay
    }

    pub fn draw(&mut self, ctx: &mut Ctx, c: &Canvas, restart_label: &str, back_label: &str) {
        if self.spelling.is_none() {
            self.draw_result(ctx, c, restart_label, back_label);
            return;
        }
        let Some(k) = self
            .round
            .current()
            .or_else(|| self.right_at.and(self.round.first_right.last().copied()))
            .or_else(|| self.right_at.and(self.round.slipped.last().copied()))
        else {
            return;
        };
        let (cl, cr) = c.content_x(920.0);
        let item = self.items[k].clone();
        let word = &item.word;
        let (pos, total) = self.round.progress();
        let done = pos + usize::from(self.right_at.is_some() && !self.round.over());
        let tw = ctx.text.measure(Face::Title, &self.title, 22.0);
        let bar_x = (cl + 24.0 + tw + 14.0).max(cl + 104.0);
        let pill_info = self.scope_pill.as_ref().map(|pill| {
            let text = ctx.text.fit(Face::Bold, pill, 12.5, 190.0);
            let pw = ctx.text.measure(Face::Bold, &text, 12.5) + 22.0;
            let px = cr - 24.0 - pw;
            (text, pw, px)
        });
        let right_edge = pill_info.as_ref().map_or(cr - 24.0, |(_, _, px)| px - 10.0);
        let count = format!("{} / {total}", (pos + 1).min(total));
        let count_left = right_edge - ctx.text.measure(Face::Bold, &count, 15.0);
        let bar_w = (count_left - 12.0 - bar_x).max(60.0);

        // Prompt geometry.
        let meaning = if self.chinese { blank(&word.meaning, &word.word) } else { word.meaning.clone() };
        let size = widgets::fit_size(&ctx.text, Face::Title, &meaning, 30.0, 18.0, 340.0);
        let min_block = if self.show_boxes { 230.0 } else { 150.0 };
        let mw = ctx.text.measure(Face::Title, &meaning, size).max(min_block);
        let x0 = ((cv::W - (128.0 + 22.0 + mw)) / 2.0).max(36.0);
        let right_max = ((cr - 24.0) - (x0 + 150.0)).max(160.0);
        let meaning_y = if self.show_boxes && !self.chinese { 98.0 } else { 108.0 };
        let sp_y = if self.show_boxes && !self.chinese { 176.0 } else { 172.0 };
        let mem_state = if self.show_boxes && !self.chinese { ctx.progress.memory_state(&word.id) } else { None };

        // Slot geometry.
        let spelling = self.spelling.as_ref().unwrap();
        let n = spelling.chars.len();
        let slot = ((600.0 - (n as f32 - 1.0) * 6.0) / n as f32).clamp(14.0, 50.0);
        let gap_w = |i: usize| if spelling.chars[i] == ' ' { 16.0 } else { slot };
        let total_w: f32 = (0..n).map(gap_w).sum::<f32>() + (n as f32 - 1.0) * 6.0;
        let slot_x0 = (cv::W - total_w) / 2.0;
        let fs = slot * if self.chinese { 0.72 } else { 0.62 };
        let won = self.right_at.is_some();

        // Keyboard geometry.
        let keys = self.keys.len();
        let cols = columns(keys);
        let rows = keys.div_ceil(cols);
        let kw = if cols == 5 { 100.0 } else { 86.0 };
        let kh = if rows <= 2 { 58.0 } else { 42.0 };
        let grid_w = cols as f32 * kw + (cols as f32 - 1.0) * 10.0;
        let ky = if rows <= 2 { 296.0 } else { 288.0 };
        let key_font = if rows <= 2 { 30.0 } else { 24.0 } * if self.chinese { 1.05 } else { 1.0 };

        // ---- Pass 1: ALL shapes in one ShapeAtlas RL_QUADS batch ----
        widgets::bar(c, bar_x, 24.0, bar_w, 13.0, done as f32 / total.max(1) as f32, self.accent);
        if let Some((_, pw, px)) = &pill_info {
            c.fill(*px, 16.0, *pw, 28.0, 14.0, alpha(self.accent, 0.14));
        }
        c.fill(x0 - 2.0, 66.0, 132.0, 132.0, 24.0, cv::LINE);
        if let Some(st) = mem_state {
            widgets::box_dots(c, x0 + 150.0 + 65.0, 143.0, st.box_idx, st.is_mistake());
        }
        c.circle(x0 + 171.0, sp_y, 19.0, cv::rgb(0xfef3c7));
        widgets::speaker(c, x0 + 171.0, sp_y, 22.0, cv::rgb(0xb45309), ctx.time, ctx.sound.busy());

        // Slot frames.
        let mut sx_cur = slot_x0;
        for i in 0..n {
            let w = gap_w(i);
            if spelling.chars[i] != ' ' && spelling.typed(i) {
                let popping = self
                    .filled_at
                    .filter(|(idx, at)| *idx == i && ctx.time - at < 0.25)
                    .map(|(_, at)| widgets::pop(((ctx.time - at) / 0.25) as f32));
                let grow = popping.unwrap_or(1.0);
                let (sw, sh) = (w * grow, 58.0 * grow);
                let (sx, sy) = (sx_cur + (w - sw) / 2.0, 211.0 + (58.0 - sh) / 2.0);
                let current = !won && spelling.at() == Some(i);
                let (rim, fill) = if won {
                    (cv::GREEN, cv::GREEN_SOFT)
                } else if current {
                    (self.accent, cv::WHITE)
                } else {
                    (cv::LINE, cv::WHITE)
                };
                if current {
                    c.fill(sx - 4.0, sy - 4.0, sw + 8.0, sh + 8.0, 15.0, alpha(self.accent, 0.22));
                }
                c.fill(sx, sy, sw, sh, 12.0, rim);
                c.fill(sx + 3.0, sy + 3.0, sw - 6.0, sh - 6.0, 9.0, fill);
            }
            sx_cur += w + 6.0;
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

        // Keyboard key backgrounds (all 10–12 keys in one ShapeAtlas pass).
        for k in 0..keys {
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
            if wrong.is_some() {
                widgets::block(c, x, y, kw, kh, 16.0, cv::CORAL, cv::CORAL_DARK, 5.0);
            } else if focused {
                widgets::block(c, x, y, kw, kh, 16.0, self.accent, self.accent_dark, 5.0);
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
            }
        }

        // ---- Pass 2: word illustration texture ----
        widgets::picture(ctx, c, word.image.as_deref(), x0, 68.0, 128.0, 128.0, 22.0);

        // ---- Pass 3: ALL text in FontAtlas ----
        c.text_mid(&ctx.text, Face::Title, &self.title, cl + 24.0, 31.0, 22.0, cv::INK);
        if let Some((text, pw, px)) = &pill_info {
            c.text_center(&ctx.text, Face::Bold, text, px + pw / 2.0, 30.0, 12.5, self.accent_dark);
        }
        c.text_right(&ctx.text, Face::Bold, &count, right_edge, 31.0, 15.0, cv::MUTED);
        c.text_mid(&ctx.text, Face::Title, &meaning, x0 + 150.0, meaning_y, size, cv::INK);
        if self.chinese && !word.example.is_empty() {
            let ex = ctx.text.fit(Face::Bold, &blank(&word.example, &word.word), 16.0, right_max);
            c.text_mid(&ctx.text, Face::Bold, &ex, x0 + 150.0, 136.0, 16.0, cv::MUTED);
        } else if let Some(st) = mem_state {
            let box_lbl = fill("box_n", &[&st.box_idx]);
            let sub = match &item.unit_caption {
                Some(u) => format!("{box_lbl} · {u}"),
                None => box_lbl,
            };
            let sub = ctx.text.fit(Face::Bold, &sub, 13.5, right_max);
            c.text_mid(&ctx.text, Face::Bold, &sub, x0 + 150.0, 127.0, 13.5, cv::MUTED);
        }

        // Slot letters.
        let mut buf = [0u8; 4];
        let mut sx_cur = slot_x0;
        for i in 0..n {
            let w = gap_w(i);
            let ch = spelling.chars[i].encode_utf8(&mut buf);
            if spelling.chars[i] != ' ' {
                if !spelling.typed(i) {
                    c.text_center(&ctx.text, Face::Title, ch, sx_cur + w / 2.0, 240.0, fs, cv::INK);
                } else if spelling.filled[i] {
                    let popping = self
                        .filled_at
                        .filter(|(idx, at)| *idx == i && ctx.time - at < 0.25)
                        .map(|(_, at)| widgets::pop(((ctx.time - at) / 0.25) as f32));
                    let grow = popping.unwrap_or(1.0);
                    let ink = if won { cv::GREEN_DARK } else { self.accent_dark };
                    c.text_center(&ctx.text, Face::Title, ch, sx_cur + w / 2.0, 240.0, fs * grow, ink);
                }
            }
            sx_cur += w + 6.0;
        }

        // Keyboard key labels.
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
            let ink = if wrong.is_some() || focused { cv::WHITE } else { cv::INK };
            let label = key.encode_utf8(&mut buf);
            c.text_center(&ctx.text, Face::Title, label, x + kw / 2.0, y + kh / 2.0, key_font, ink);
        }

        let mut hints: Vec<(&str, &str)> =
            vec![("A", t("press")), ("↑↓←→", t("move")), ("X", t("hint")), ("Y", t("hear_again"))];
        if self.allow_scope_switch {
            hints.push(("L/R", t("scope")));
        }
        hints.push(("B", t("quit")));
        widgets::hints(ctx, c, &hints, false);
    }

    fn draw_result(&mut self, ctx: &mut Ctx, c: &Canvas, restart_label: &str, back_label: &str) {
        let stars = self.round.stars();
        let since = (ctx.time - self.result_at) as f32;
        let mut slipped: Vec<String> = self.round.slipped.iter().map(|&k| self.items[k].word.word.clone()).collect();
        slipped.dedup();
        let widths: Vec<f32> = slipped.iter().take(6).map(|w| ctx.text.measure(Face::Bold, w, 16.0) + 24.0).collect();
        let by = 356.0;

        // Pass 1: stars + slipped pill backgrounds + buttons + confetti in ShapeAtlas.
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
        let chip_start = if !widths.is_empty() {
            let total: f32 = widths.iter().sum::<f32>() + 8.0 * (widths.len() as f32 - 1.0);
            let start = (cv::W - total.min(600.0)) / 2.0;
            let mut x = start;
            for w in &widths {
                c.fill(x, 278.0, *w, 30.0, 12.0, cv::CORAL_SOFT);
                x += w + 8.0;
            }
            start
        } else {
            0.0
        };
        for k in 0..2 {
            let x = cv::W / 2.0 - 179.0 + k as f32 * 188.0;
            if k == self.choice {
                widgets::block(c, x, by, 170.0, 58.0, 18.0, self.accent, self.accent_dark, 5.0);
            } else {
                widgets::card(c, x, by, 170.0, 58.0, 18.0, false);
            }
        }
        if stars == 3 {
            widgets::confetti(c, since);
        }

        // Pass 2: all text in FontAtlas.
        let title = match stars {
            3 => t("result_3"),
            2 => t("result_2"),
            _ => t("result_1"),
        };
        c.text_center(&ctx.text, Face::Title, title, cv::W / 2.0, 192.0, 34.0, cv::INK);
        let right = fill("first_right", &[&self.round.first_right.len(), &self.round.words]);
        let summary = if self.mode == "review" && self.cleared_mistakes > 0 {
            format!("{right} · {}", fill("cleared_count", &[&self.cleared_mistakes]))
        } else {
            right
        };
        c.text_center(&ctx.text, Face::Bold, &summary, cv::W / 2.0, 230.0, 18.0, cv::SOFT);
        if !slipped.is_empty() {
            c.text_center(&ctx.text, Face::Bold, t("to_practise"), cv::W / 2.0, 264.0, 14.0, cv::MUTED);
            let mut x = chip_start;
            for (w, word) in widths.iter().zip(slipped.iter()) {
                c.text_center(&ctx.text, Face::Bold, word, x + w / 2.0, 293.0, 16.0, cv::CORAL_DARK);
                x += w + 8.0;
            }
            if self.mode == "practice" {
                let added = fill("to_review_today", &[&self.round.slipped.len()]);
                let added = ctx.text.fit(Face::Bold, &added, 14.5, 600.0);
                c.text_center(&ctx.text, Face::Bold, &added, cv::W / 2.0, 326.0, 14.5, cv::rgb(0xd97706));
            }
        }
        for (k, label) in [restart_label, back_label].iter().enumerate() {
            let x = cv::W / 2.0 - 179.0 + k as f32 * 188.0;
            let ink = if k == self.choice { cv::WHITE } else { cv::INK };
            c.text_center(&ctx.text, Face::Title, label, x + 85.0, by + 29.0, 21.0, ink);
        }
        widgets::hints(ctx, c, &[("A", t("ok")), ("←→", t("choose")), ("B", t("back"))], false);
    }
}

pub fn book_characters(lesson: &Lesson) -> Vec<char> {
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

/// Standard unit Practice screen.
pub struct Practice {
    session: SpellSession,
}

impl Practice {
    pub fn new(ctx: &mut Ctx, lesson: Lesson) -> Practice {
        let chinese = lesson.chinese();
        let pool = if chinese { book_characters(&lesson) } else { Vec::new() };
        let items: Vec<SpellItem> = lesson
            .words
            .into_iter()
            .map(|word| SpellItem { word, lesson_id: lesson.id.clone(), unit_caption: None })
            .collect();
        let session = SpellSession::new(
            ctx,
            t("practice").to_string(),
            None,
            "practice",
            cv::PURPLE,
            cv::PURPLE_DARK,
            false,
            false,
            items,
            chinese,
            pool,
        );
        Practice { session }
    }
}

impl Screen for Practice {
    fn update(&mut self, ctx: &mut Ctx) -> Nav {
        if self.session.is_empty() {
            ctx.toast(t("nothing_to_practise"));
            return Nav::Pop;
        }
        match self.session.update(ctx) {
            SpellOutcome::Stay => Nav::Stay,
            SpellOutcome::Pop => Nav::Pop,
            SpellOutcome::Restart => {
                self.session.restart(ctx);
                Nav::Stay
            }
            SpellOutcome::SwitchScope(_) => Nav::Stay,
        }
    }

    fn draw(&mut self, ctx: &mut Ctx, c: &Canvas) {
        self.session.draw(ctx, c, t("practise_again"), t("back"));
    }
}

/// `text` with the word's characters left blank, for a Chinese prompt.
fn blank(text: &str, word: &str) -> String {
    text.chars().map(|c| if is_han(c) && word.contains(c) { '＿' } else { c }).collect()
}
