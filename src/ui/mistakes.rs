//! The Mistakes Book: a book to look at, learn again from and print, not a
//! place to spell. It lists the words at the mistake level (missed on a day
//! after their first, and not yet spelled right on two days: `lapses > 0 &&
//! box < 2`), strictly isolated by language via `L/R` scopes. Mistakes are
//! cleared by spelling them in Review today.
//!
//! Controls:
//! - `↑/↓`: browse mistake list (sorted by lapses desc, most recent first)
//! - `L/R`: switch single-language scope (all books / per book / other language)
//! - `A`: go through the scope's mistakes as phonics or character cards (`Learn`)
//! - `Y`: open the Mistakes Print Worksheet modal
//! - `B`: back

use super::app::{Ctx, Nav, Screen};
use super::canvas::{self as cv, Canvas};
use super::input::Button;
use super::learn::Learn;
use super::print::PrintDialog;
use super::text::Face;
use super::widgets;
use wordbook::i18n::{fill, t};
use wordbook::memory::{FilterScope, IndexedWord, MemoryState, SenseIndex};
use wordbook::phonics;
use wordbook::worksheet::WorksheetItem;

const VISIBLE_ROWS: usize = 6;

pub struct Mistakes {
    scopes: Vec<FilterScope>,
    scope_idx: usize,
    entries: Vec<(IndexedWord, MemoryState)>,
    focus: usize,
    scroll: usize,
    cached_phonics: Option<(String, phonics::Phonics)>,
}

impl Mistakes {
    pub fn new(ctx: &mut Ctx) -> Mistakes {
        let mut m = Mistakes {
            scopes: Vec::new(),
            scope_idx: 0,
            entries: Vec::new(),
            focus: 0,
            scroll: 0,
            cached_phonics: None,
        };
        m.refresh(ctx, true);
        m
    }

    fn refresh(&mut self, ctx: &mut Ctx, pick_initial_lang: bool) {
        let prev_scope = self.scopes.get(self.scope_idx).cloned();
        let all = ctx.index.mistake_entries(&ctx.progress);
        self.scopes = ctx.index.scopes_for(&all);
        if self.scopes.is_empty() {
            self.entries.clear();
            self.focus = 0;
            self.scroll = 0;
            return;
        }
        if pick_initial_lang {
            self.scope_idx = SenseIndex::initial_scope(&self.scopes, ctx.settings.unit.as_deref());
        } else if let Some(prev) = prev_scope {
            self.scope_idx = self
                .scopes
                .iter()
                .position(|s| *s == prev)
                .or_else(|| self.scopes.iter().position(|s| s.lang_path == prev.lang_path))
                .unwrap_or(0);
        } else {
            self.scope_idx = self.scope_idx.min(self.scopes.len() - 1);
        }
        let scope = &self.scopes[self.scope_idx];
        self.entries = all.into_iter().filter(|(it, _)| scope.matches(it)).map(|(it, st)| (it.clone(), st)).collect();
        self.focus = self.focus.min(self.entries.len().saturating_sub(1));
        self.keep_visible();
        self.ensure_text(ctx);
    }

    fn ensure_text(&self, ctx: &Ctx) {
        let mut chars = String::new();
        for s in &self.scopes {
            chars.push_str(&s.label());
        }
        for (it, _) in &self.entries {
            chars.push_str(&it.word.word);
            chars.push_str(&it.word.meaning);
            chars.push_str(&it.unit_caption());
            if let Some(ph) = &it.word.phonics {
                if let Some(tip) = &ph.tip {
                    chars.push_str(tip);
                }
            }
        }
        ctx.text.need(&chars);
    }

    fn keep_visible(&mut self) {
        if self.focus < self.scroll {
            self.scroll = self.focus;
        } else if self.focus >= self.scroll + VISIBLE_ROWS {
            self.scroll = self.focus + 1 - VISIBLE_ROWS;
        }
    }

    fn current_scope(&self) -> Option<&FilterScope> {
        self.scopes.get(self.scope_idx)
    }
}

impl Screen for Mistakes {
    fn resume(&mut self, ctx: &mut Ctx) {
        self.refresh(ctx, false);
    }

    fn update(&mut self, ctx: &mut Ctx) -> Nav {
        let i = &ctx.input;
        if i.pressed(Button::B) {
            return Nav::Pop;
        }
        if self.entries.is_empty() {
            return Nav::Stay;
        }
        if i.pressed(Button::Up) && self.focus > 0 {
            self.focus -= 1;
            self.keep_visible();
        } else if i.pressed(Button::Down) && self.focus + 1 < self.entries.len() {
            self.focus += 1;
            self.keep_visible();
        } else if self.scopes.len() > 1 && i.pressed(Button::L) {
            self.scope_idx = (self.scope_idx + self.scopes.len() - 1) % self.scopes.len();
            self.focus = 0;
            self.scroll = 0;
            self.refresh(ctx, false);
        } else if self.scopes.len() > 1 && i.pressed(Button::R) {
            self.scope_idx = (self.scope_idx + 1) % self.scopes.len();
            self.focus = 0;
            self.scroll = 0;
            self.refresh(ctx, false);
        } else if i.pressed(Button::A) {
            let Some(scope) = self.current_scope().cloned() else { return Nav::Stay };
            let words: Vec<_> = self.entries.iter().map(|(it, _)| it.word.clone()).collect();
            return Nav::Push(Box::new(Learn::for_mistakes(ctx, scope.label(), scope.chinese, words)));
        } else if i.pressed(Button::Y) {
            let Some(scope) = self.current_scope().cloned() else { return Nav::Stay };
            let items: Vec<WorksheetItem> = self
                .entries
                .iter()
                .map(|(it, st)| WorksheetItem { word: it.word.clone(), lapses: st.lapses })
                .collect();
            let sheet_title = format!("{} · {}", t("mistakes_title"), scope.label());
            let slug = format!("mistakes-{}", scope.lang_path);
            return Nav::Push(Box::new(PrintDialog::for_mistakes(ctx, sheet_title, slug, scope.chinese, items)));
        }
        Nav::Stay
    }

    fn draw(&mut self, ctx: &mut Ctx, c: &Canvas) {
        let (cl, cr) = c.content_x(920.0);
        let rx = cr - 24.0;
        let lx = cl + 24.0;
        let count = self.entries.len();
        let header = match self.current_scope() {
            Some(scope) => format!("{} · {} ({count})", t("mistakes_title"), scope.lang_title),
            None => t("mistakes_title").to_string(),
        };
        let pill_info = self.current_scope().map(|scope| {
            let pill = if self.scopes.len() > 1 { format!("L/R {}", scope.label()) } else { scope.label() };
            let pill = ctx.text.fit(Face::Bold, &pill, 13.0, 230.0);
            let pw = ctx.text.measure(Face::Bold, &pill, 13.0) + 22.0;
            let px = rx - pw;
            (pill, pw, px)
        });
        let header_max = pill_info.as_ref().map_or(rx - lx, |(_, _, px)| (px - 12.0 - lx).max(200.0));
        let header = ctx.text.fit(Face::Title, &header, 21.0, header_max);

        if self.entries.is_empty() {
            if let Some((_, pw, px)) = &pill_info {
                c.fill(*px, 15.0, *pw, 30.0, 15.0, cv::CORAL_SOFT);
            }
            c.circle(cv::W / 2.0, 196.0, 48.0, cv::GREEN_DARK);
            c.circle(cv::W / 2.0, 190.0, 48.0, cv::GREEN);
            widgets::check(c, cv::W / 2.0, 190.0, 52.0, cv::WHITE);
            c.text_mid(&ctx.text, Face::Title, &header, lx, 30.0, 21.0, cv::INK);
            if let Some((pill, pw, px)) = &pill_info {
                c.text_center(&ctx.text, Face::Bold, pill, px + pw / 2.0, 30.0, 13.0, cv::CORAL_DARK);
            }
            c.text_center(&ctx.text, Face::Title, t("no_mistakes"), cv::W / 2.0, 282.0, 24.0, cv::INK);
            widgets::hints_off(ctx, c, &[("Y", t("print_mistakes")), ("B", t("back"))], &["Y"]);
            return;
        }

        // Responsive two-pane layout: 294 + 14 + 284 = 592 on 4:3, expanding evenly on wide screens.
        let total_w = (rx - lx).max(592.0);
        let gap = 14.0;
        let list_w = ((total_w - gap) * 0.50).round();
        let dw = total_w - gap - list_w;
        let (list_x, list_y) = (lx, 58.0);
        let (dx, dy, dh) = (list_x + list_w + gap, 58.0, 362.0);
        let dcx = dx + dw / 2.0;
        let row_h = 56.0;
        let row_gap = 5.0;
        let end = (self.scroll + VISIBLE_ROWS).min(self.entries.len());

        // Precompute visible row badges & positions so shapes batch cleanly before photos & text.
        let mut row_badges: Vec<(f32, f32, f32, String)> = Vec::with_capacity(end - self.scroll);
        for (slot, idx) in (self.scroll..end).enumerate() {
            let y = list_y + slot as f32 * (row_h + row_gap);
            let badge = fill("miss_count", &[&self.entries[idx].1.lapses]);
            let bw = ctx.text.measure(Face::Bold, &badge, 11.5) + 12.0;
            let bx = list_x + list_w - bw - 10.0;
            row_badges.push((y, bx, bw, badge));
        }

        // ---- Pass 1: ALL shapes in one ShapeAtlas batch ----
        if let Some((_, pw, px)) = &pill_info {
            c.fill(*px, 15.0, *pw, 30.0, 15.0, cv::CORAL_SOFT);
        }
        for (slot, idx) in (self.scroll..end).enumerate() {
            let (y, bx, bw, _) = &row_badges[slot];
            let focused = idx == self.focus;
            if focused {
                widgets::outlined(
                    c,
                    list_x,
                    *y,
                    list_w,
                    row_h,
                    14.0,
                    cv::rgb(0xfff1f2),
                    cv::CORAL,
                    cv::CORAL_DARK,
                    3.0,
                );
            } else {
                widgets::outlined(c, list_x, *y, list_w, row_h, 14.0, cv::SURFACE, cv::LINE, cv::LINE, 2.0);
            }
            c.fill(*bx, *y + 17.0, *bw, 22.0, 11.0, cv::CORAL_SOFT);
        }
        if self.entries.len() > VISIBLE_ROWS {
            let track_h = VISIBLE_ROWS as f32 * (row_h + row_gap) - row_gap;
            let thumb_h = (track_h * VISIBLE_ROWS as f32 / self.entries.len() as f32).max(24.0);
            let frac = self.scroll as f32 / (self.entries.len() - VISIBLE_ROWS) as f32;
            let ty = list_y + (track_h - thumb_h) * frac;
            c.fill(list_x + list_w + 4.0, list_y, 4.0, track_h, 2.0, cv::LINE);
            c.fill(list_x + list_w + 4.0, ty, 4.0, thumb_h, 2.0, cv::CORAL);
        }
        widgets::card(c, dx, dy, dw, dh, 22.0, false);
        let (wx, wy, ww, wh) = (dx + 14.0, dy + 318.0, dw - 28.0, 28.0);
        if self.entries.get(self.focus).is_some() {
            c.fill(wx, wy, ww, wh, 12.0, cv::rgb(0xfff3d6));
        }

        // ---- Pass 2: ALL photos ----
        for (slot, idx) in (self.scroll..end).enumerate() {
            let y = row_badges[slot].0;
            let img = self.entries[idx].0.word.image.clone();
            widgets::picture(ctx, c, img.as_deref(), list_x + 8.0, y + 8.0, 40.0, 40.0, 9.0);
        }
        if let Some((cur, _)) = self.entries.get(self.focus) {
            let img = cur.word.image.clone();
            widgets::picture(ctx, c, img.as_deref(), dcx - 64.0, dy + 14.0, 128.0, 128.0, 18.0);
        }

        // ---- Pass 3: ALL text ----
        c.text_mid(&ctx.text, Face::Title, &header, lx, 30.0, 21.0, cv::INK);
        if let Some((pill, pw, px)) = &pill_info {
            c.text_center(&ctx.text, Face::Bold, pill, px + pw / 2.0, 30.0, 13.0, cv::CORAL_DARK);
        }
        for (slot, idx) in (self.scroll..end).enumerate() {
            let (it, _) = &self.entries[idx];
            let (y, bx, bw, badge) = &row_badges[slot];
            let text_w = (bx - (list_x + 58.0) - 6.0).max(60.0);
            let word_lbl = ctx.text.fit(Face::Title, &it.word.word, 17.0, text_w);
            c.text_mid(&ctx.text, Face::Title, &word_lbl, list_x + 56.0, *y + 21.0, 17.0, cv::INK);
            let compact_unit = if it.unit_label.is_empty() {
                it.book_title.clone()
            } else {
                format!("{} · {}", it.unit_label, it.book_title)
            };
            let sub_lbl = ctx.text.fit(Face::Bold, &compact_unit, 11.5, text_w);
            c.text_mid(&ctx.text, Face::Bold, &sub_lbl, list_x + 56.0, *y + 40.0, 11.5, cv::MUTED);
            c.text_center(&ctx.text, Face::Bold, badge, bx + bw / 2.0, *y + 28.0, 11.5, cv::CORAL_DARK);
        }
        if let Some((cur, st)) = self.entries.get(self.focus).cloned() {
            if cur.chinese {
                let sz = widgets::fit_size(&ctx.text, Face::Title, &cur.word.word, 48.0, 22.0, dw - 28.0);
                c.text_center(&ctx.text, Face::Title, &cur.word.word, dcx, dy + 174.0, sz, cv::INK);
                let meaning = ctx.text.fit(Face::Bold, &cur.word.meaning, 17.0, dw - 28.0);
                c.text_center(&ctx.text, Face::Bold, &meaning, dcx, dy + 222.0, 17.0, cv::SOFT);
            } else {
                if self.cached_phonics.as_ref().is_none_or(|(id, _)| *id != cur.word.id) {
                    self.cached_phonics =
                        Some((cur.word.id.clone(), phonics::analyze(&cur.word.word, cur.word.phonics.as_ref())));
                }
                let ph = &self.cached_phonics.as_ref().unwrap().1;
                widgets::draw_phonics_word(ctx, c, ph, (dcx, dy + 170.0), 32.0, 18.0, dw - 26.0, true, true);
                widgets::draw_phonics_tags(ctx, c, &ph.tags, (dcx, dy + 210.0), dw - 24.0, true);
                let meaning = ctx.text.fit(Face::Bold, &cur.word.meaning, 18.0, dw - 28.0);
                c.text_center(&ctx.text, Face::Bold, &meaning, dcx, dy + 242.0, 18.0, cv::SOFT);
            }
            let unit_line = ctx.text.fit(Face::Bold, &cur.unit_caption(), 12.5, dw - 24.0);
            c.text_center(&ctx.text, Face::Bold, &unit_line, dcx, dy + 272.0, 12.5, cv::MUTED);
            let clear_msg = if st.days_to_clear_mistake() <= 1 { t("clear_one") } else { t("clear_two") };
            let clear_msg = ctx.text.fit(Face::Bold, clear_msg, 12.5, dw - 24.0);
            c.text_center(&ctx.text, Face::Bold, &clear_msg, dcx, dy + 296.0, 12.5, cv::CORAL_DARK);
            let where_ = ctx.text.fit(Face::Bold, t("spell_in_review"), 12.0, ww - 12.0);
            c.text_center(&ctx.text, Face::Bold, &where_, dcx, wy + wh / 2.0, 12.0, cv::rgb(0x92400e));
        }

        let chinese = self.current_scope().is_some_and(|s| s.chinese);
        let a_lbl = if chinese { t("word_cards") } else { t("phonics_cards") };
        let mut hints = vec![("A", a_lbl), ("Y", t("print_mistakes")), ("↑↓", t("browse"))];
        if self.scopes.len() > 1 {
            hints.push(("L/R", t("scope")));
        }
        hints.push(("B", t("back")));
        widgets::hints(ctx, c, &hints, false);
    }
}
