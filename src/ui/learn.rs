//! Learn: one card per word, with its picture, natural phonics breakdown
//! (for English), meaning and example. A card reads its word when it comes.
//! Left and right turn the cards, A toggles phonics on English cards (and keeps
//! advancing on Chinese cards), Y reads the word, X the example. Cards are not
//! scored; they only note what was seen. A unit's cards end by offering
//! Practice; the Mistakes Book's cards end by going back to the book.

use super::app::{Ctx, Nav, Screen};
use super::canvas::{self as cv, Canvas};
use super::input::Button;
use super::practice::Practice;
use super::text::Face;
use super::widgets;
use wordbook::i18n::{fill, t};
use wordbook::lesson::{Lesson, Word};
use wordbook::phonics;

#[derive(Clone, Copy, PartialEq, Eq)]
enum LearnOrigin {
    Unit,
    Mistakes,
}

pub struct Learn {
    lesson: Lesson,
    origin: LearnOrigin,
    i: usize,
    done: bool,
    choice: usize,
    shown_at: f64,
    cached_phonics: Option<(usize, phonics::Phonics)>,
}

impl Learn {
    pub fn new(ctx: &mut Ctx, lesson: Lesson) -> Learn {
        let mut learn = Learn {
            lesson,
            origin: LearnOrigin::Unit,
            i: 0,
            done: false,
            choice: 0,
            shown_at: 0.0,
            cached_phonics: None,
        };
        learn.ensure_text(ctx);
        learn.show(ctx);
        learn
    }

    /// Opens Learn cards for a list of words from the Mistakes Book (`A`).
    pub fn for_mistakes(ctx: &mut Ctx, title: String, chinese: bool, words: Vec<Word>) -> Learn {
        let lesson = Lesson {
            id: "mistakes".into(),
            title,
            target: if chinese { "zh-Hans".into() } else { "en".into() },
            prompt: "zh-Hans".into(),
            dir: std::path::PathBuf::new(),
            words,
        };
        let mut learn = Learn {
            lesson,
            origin: LearnOrigin::Mistakes,
            i: 0,
            done: false,
            choice: 0,
            shown_at: 0.0,
            cached_phonics: None,
        };
        learn.ensure_text(ctx);
        learn.show(ctx);
        learn
    }

    fn ensure_text(&self, ctx: &Ctx) {
        let mut chars = self.lesson.title.clone();
        for w in &self.lesson.words {
            chars.push_str(&w.word);
            chars.push_str(&w.meaning);
            chars.push_str(&w.example);
            chars.push_str(&w.example_meaning);
            if let Some(ph) = &w.phonics {
                if let Some(tip) = &ph.tip {
                    chars.push_str(tip);
                }
            }
        }
        ctx.text.need(&chars);
    }

    fn show(&mut self, ctx: &mut Ctx) {
        self.shown_at = ctx.time;
        let Some(word) = self.lesson.words.get(self.i) else { return };
        ctx.mark_seen(&word.id);
        ctx.sound.play([word.audio.clone()]);
    }
}

impl Screen for Learn {
    fn update(&mut self, ctx: &mut Ctx) -> Nav {
        let i = &ctx.input;
        let n = self.lesson.words.len();
        if i.pressed(Button::B) {
            return Nav::Pop;
        }
        if self.done {
            if i.pressed(Button::Left) || i.pressed(Button::Right) {
                self.choice = 1 - self.choice;
            } else if i.pressed(Button::A) {
                if self.choice == 0 {
                    return match self.origin {
                        LearnOrigin::Unit => Nav::Replace(Box::new(Practice::new(ctx, self.lesson.clone()))),
                        LearnOrigin::Mistakes => Nav::Pop,
                    };
                }
                self.done = false;
                self.i = 0;
                self.show(ctx);
            }
            return Nav::Stay;
        }
        let chinese = self.lesson.chinese();
        if !chinese && i.pressed(Button::A) {
            // English cards: A toggles phonics breakdown and persists to settings.ini.
            ctx.settings.phonics = !ctx.settings.phonics;
            ctx.save_settings();
            return Nav::Stay;
        }
        if i.pressed(Button::Right) || (chinese && i.pressed(Button::A)) {
            if self.i + 1 < n {
                self.i += 1;
                self.show(ctx);
            } else {
                self.done = true;
                ctx.sound.stop();
            }
        } else if i.pressed(Button::Left) && self.i > 0 {
            self.i -= 1;
            self.show(ctx);
        } else if i.pressed(Button::Y) && n > 0 {
            ctx.sound.play([self.lesson.words[self.i].audio.clone()]);
        } else if i.pressed(Button::X) && n > 0 {
            ctx.sound.play([self.lesson.words[self.i].example_audio.clone()]);
        }
        Nav::Stay
    }

    fn draw(&mut self, ctx: &mut Ctx, c: &Canvas) {
        let (cl, cr) = c.content_x(920.0);
        let n = self.lesson.words.len().max(1);
        let at = if self.done { n } else { self.i + 1 };
        let chinese = self.lesson.chinese();
        let header = match (self.origin, chinese) {
            (LearnOrigin::Mistakes, _) => t("learn_mistakes"),
            (LearnOrigin::Unit, false) if ctx.settings.phonics => t("learn_phonics"),
            _ => t("learn"),
        };
        let hw = ctx.text.measure(Face::Title, header, 22.0);
        let bar_x = (cl + 24.0 + hw + 14.0).max(cl + 104.0);
        let count_str = format!("{at} / {n}");
        let count_w = ctx.text.measure(Face::Bold, &count_str, 16.0);
        let bar_w = (cr - 24.0 - count_w - 14.0 - bar_x).max(160.0);
        widgets::bar(c, bar_x, 24.0, bar_w, 13.0, at as f32 / n as f32, cv::BLUE);
        c.text_mid(&ctx.text, Face::Title, header, cl + 24.0, 31.0, 22.0, cv::INK);
        c.text_right(&ctx.text, Face::Bold, &count_str, cr - 24.0, 31.0, 16.0, cv::MUTED);

        if self.done {
            c.circle(cv::W / 2.0, 186.0, 50.0, cv::BLUE_DARK);
            c.circle(cv::W / 2.0, 180.0, 50.0, cv::BLUE);
            widgets::check(c, cv::W / 2.0, 180.0, 56.0, cv::WHITE);
            let primary = match self.origin {
                LearnOrigin::Unit => t("go_practice"),
                LearnOrigin::Mistakes => t("back_to_mistakes"),
            };
            let labels = [primary, t("see_again")];
            for k in 0..2 {
                let x = cv::W / 2.0 - 179.0 + k as f32 * 188.0;
                if k == self.choice {
                    widgets::block(c, x, 344.0, 170.0, 58.0, 18.0, cv::PURPLE, cv::PURPLE_DARK, 5.0);
                } else {
                    widgets::card(c, x, 344.0, 170.0, 58.0, 18.0, false);
                }
            }
            c.text_center(&ctx.text, Face::Title, t("learn_done"), cv::W / 2.0, 270.0, 32.0, cv::INK);
            c.text_center(
                &ctx.text,
                Face::Bold,
                &fill("all_seen", &[&self.lesson.words.len()]),
                cv::W / 2.0,
                306.0,
                18.0,
                cv::MUTED,
            );
            for (k, label) in labels.iter().enumerate() {
                let x = cv::W / 2.0 - 179.0 + k as f32 * 188.0;
                let ink = if k == self.choice { cv::WHITE } else { cv::INK };
                c.text_center(&ctx.text, Face::Title, label, x + 85.0, 373.0, 22.0, ink);
            }
            widgets::hints(ctx, c, &[("A", t("ok")), ("←→", t("choose")), ("B", t("back"))], false);
            return;
        }

        let Some(word) = self.lesson.words.get(self.i).cloned() else { return };
        let lift = (1.0 - widgets::ease(((ctx.time - self.shown_at) / 0.2) as f32)) * 10.0;
        // Pass 1: card shell + speaker icon in ShapeAtlas.
        widgets::card(c, 26.0, 66.0 + lift, 588.0, 232.0, 28.0, false);
        if chinese {
            c.circle(283.0, 247.0 + lift, 21.0, cv::rgb(0xfef3c7));
            widgets::speaker(c, 283.0, 247.0 + lift, 24.0, cv::rgb(0xb45309), ctx.time, ctx.sound.busy());
        } else {
            c.circle(282.0, 254.0 + lift, 20.0, cv::rgb(0xfef3c7));
            widgets::speaker(c, 282.0, 254.0 + lift, 22.0, cv::rgb(0xb45309), ctx.time, ctx.sound.busy());
        }
        // Pass 2: word illustration texture.
        widgets::picture(ctx, c, word.image.as_deref(), 46.0, 86.0 + lift, 192.0, 192.0, 22.0);

        // Pass 3: phonics / word / tags / meaning / example.
        if chinese {
            let size = widgets::fit_size(&ctx.text, Face::Title, &word.word, 104.0, 22.0, 330.0);
            c.text_mid(&ctx.text, Face::Title, &word.word, 262.0, 140.0 + lift, size, cv::INK);
            let meaning = ctx.text.fit(Face::Bold, &word.meaning, 28.0, 330.0);
            c.text_mid(&ctx.text, Face::Bold, &meaning, 262.0, 202.0 + lift, 28.0, cv::SOFT);
        } else {
            if self.cached_phonics.as_ref().is_none_or(|(idx, _)| *idx != self.i) {
                self.cached_phonics = Some((self.i, phonics::analyze(&word.word, word.phonics.as_ref())));
            }
            let ph = &self.cached_phonics.as_ref().unwrap().1;
            let show_ph = ctx.settings.phonics;
            widgets::draw_phonics_word(ctx, c, ph, (262.0, 118.0 + lift), 48.0, 22.0, 332.0, false, show_ph);
            if show_ph {
                widgets::draw_phonics_tags(ctx, c, &ph.tags, (262.0, 168.0 + lift), 332.0, false);
            } else {
                let chip = ctx.text.fit(Face::Bold, t("phonics_whole"), 12.5, 332.0);
                let cw = ctx.text.measure(Face::Bold, &chip, 12.5) + 16.0;
                c.fill(262.0, 157.0 + lift, cw, 22.0, 11.0, cv::SURFACE);
                c.text_center(&ctx.text, Face::Bold, &chip, 262.0 + cw / 2.0, 168.0 + lift, 12.5, cv::MUTED);
            }
            let meaning = ctx.text.fit(Face::Bold, &word.meaning, 24.0, 332.0);
            c.text_mid(&ctx.text, Face::Bold, &meaning, 262.0, 207.0 + lift, 24.0, cv::SOFT);
        }

        if !word.example.is_empty() {
            let drawn_lines = widgets::highlighted(
                ctx,
                c,
                &word.example,
                &word.word,
                chinese,
                (36.0, 336.0),
                21.0,
                568.0,
                (cv::INK, cv::BLUE_DARK),
                2,
                false,
            );
            if !chinese && !word.example_meaning.is_empty() {
                let tr_y = if drawn_lines <= 1 { 374.0 } else { 402.0 };
                let tr = ctx.text.fit(Face::Bold, &word.example_meaning, 16.0, 568.0);
                c.text_mid(&ctx.text, Face::Bold, &tr, 36.0, tr_y, 16.0, cv::MUTED);
            }
        }

        if chinese {
            widgets::hints(
                ctx,
                c,
                &[("←→", t("page")), ("Y", t("read_word")), ("X", t("read_sentence")), ("B", t("back"))],
                false,
            );
        } else {
            widgets::hints(
                ctx,
                c,
                &[
                    ("←→", t("page")),
                    ("A", t("phonics_toggle")),
                    ("Y", t("read_word")),
                    ("X", t("read_sentence")),
                    ("B", t("back")),
                ],
                false,
            );
        }
    }
}
