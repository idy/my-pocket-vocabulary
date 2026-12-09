//! Review today: the one place where words learned before are spelled
//! again. It is opened from the start page's tile and holds every
//! downloaded word that is due, strictly one language at a time (L/R
//! switches language and textbook). Rounds of 12 put the lowest boxes and
//! the most overdue first; a word missed today drops to box 0 and comes back
//! in the next round. When nothing is due, or a round leaves nothing due,
//! the done page says how many words come tomorrow. Reuses `SpellSession`
//! and appends `m: "review"` records to `history.jsonl`.

use super::app::{Ctx, Nav, Screen};
use super::canvas::{self as cv, Canvas};
use super::input::Button;
use super::practice::{SpellItem, SpellOutcome, SpellSession};
use super::text::Face;
use super::widgets;
use wordbook::i18n::{fill, t};
use wordbook::memory::{FilterScope, SenseIndex};
use wordbook::practice::practisable;

const MAX_ROUND: usize = 12;
const AMBER: raylib_sys::Color = cv::rgb(0xf59e0b);
const AMBER_DARK: raylib_sys::Color = cv::rgb(0xd97706);

pub struct Review {
    scopes: Vec<FilterScope>,
    scope_idx: usize,
    /// The round being spelled; none on the done page.
    session: Option<SpellSession>,
    /// Mistakes cleared by the finished rounds of this visit.
    cleared: usize,
}

impl Review {
    pub fn new(ctx: &mut Ctx) -> Review {
        let due = ctx.index.due_entries(&ctx.progress, wordbook::today());
        let scopes = ctx.index.scopes_for(&due);
        let scope_idx = SenseIndex::initial_scope(&scopes, ctx.settings.unit.as_deref());
        let mut r = Review { scopes, scope_idx, session: None, cleared: 0 };
        r.build_session(ctx);
        r
    }

    /// Starts the next round in the chosen scope, or the done page when nothing is due.
    fn build_session(&mut self, ctx: &mut Ctx) {
        self.end_round();
        let due = ctx.index.due_entries(&ctx.progress, wordbook::today());
        self.scopes = ctx.index.scopes_for(&due);
        if self.scopes.is_empty() {
            return;
        }
        self.scope_idx = self.scope_idx.min(self.scopes.len() - 1);
        let scope = self.scopes[self.scope_idx].clone();
        let items: Vec<SpellItem> = due
            .into_iter()
            .filter(|(it, _)| scope.matches(it) && practisable(&it.word.word, scope.chinese))
            .take(MAX_ROUND)
            .map(|(it, _)| SpellItem {
                word: it.word.clone(),
                lesson_id: it.lesson_id.clone(),
                unit_caption: Some(if it.unit_label.is_empty() {
                    it.book_title.clone()
                } else {
                    format!("{} · {}", it.unit_label, it.book_title)
                }),
            })
            .collect();
        if items.is_empty() {
            return;
        }
        let pool = if scope.chinese { ctx.index.han_pool(scope.book_path.as_deref()).to_vec() } else { Vec::new() };
        let pill = if self.scopes.len() > 1 { format!("L/R {}", scope.label()) } else { scope.label() };
        self.session = Some(SpellSession::new(
            ctx,
            t("review_title").to_string(),
            Some(pill),
            "review",
            AMBER,
            AMBER_DARK,
            true,
            self.scopes.len() > 1,
            items,
            scope.chinese,
            pool,
        ));
    }

    /// Closes the round, keeping the count of mistakes it cleared.
    fn end_round(&mut self) {
        if let Some(old) = self.session.take() {
            self.cleared += old.cleared_mistakes;
        }
    }

    fn draw_done(&self, ctx: &mut Ctx, c: &Canvas) {
        let (cl, _) = c.content_x(920.0);
        c.circle(cv::W / 2.0, 150.0, 48.0, cv::GREEN_DARK);
        c.circle(cv::W / 2.0, 144.0, 48.0, cv::GREEN);
        widgets::check(c, cv::W / 2.0, 144.0, 52.0, cv::WHITE);
        let x = (cv::W - 170.0) / 2.0;
        widgets::block(c, x, 346.0, 170.0, 58.0, 18.0, cv::GREEN, cv::GREEN_DARK, 5.0);
        c.text_mid(&ctx.text, Face::Title, t("review_title"), cl + 24.0, 30.0, 21.0, cv::INK);
        c.text_center(&ctx.text, Face::Title, t("no_due"), cv::W / 2.0, 242.0, 30.0, cv::INK);
        let tomorrow = ctx.index.due_on(&ctx.progress, ctx.today + 1);
        let mut line = fill("n_tomorrow", &[&tomorrow]);
        if self.cleared > 0 {
            line = format!("{line} · {}", fill("cleared_count", &[&self.cleared]));
        }
        c.text_center(&ctx.text, Face::Bold, &line, cv::W / 2.0, 284.0, 17.0, cv::SOFT);
        c.text_center(&ctx.text, Face::Title, t("back_home"), x + 85.0, 375.0, 20.0, cv::WHITE);
        widgets::hints(ctx, c, &[("A", t("back")), ("B", t("back"))], false);
    }
}

impl Screen for Review {
    fn update(&mut self, ctx: &mut Ctx) -> Nav {
        let Some(session) = self.session.as_mut() else {
            if ctx.input.pressed(Button::B) || ctx.input.pressed(Button::A) {
                return Nav::Pop;
            }
            return Nav::Stay;
        };
        let nav = match session.update(ctx) {
            SpellOutcome::Stay => Nav::Stay,
            SpellOutcome::Pop => return Nav::Pop,
            SpellOutcome::Restart => {
                self.build_session(ctx);
                Nav::Stay
            }
            SpellOutcome::SwitchScope(delta) => {
                if self.scopes.len() > 1 {
                    let len = self.scopes.len() as i32;
                    self.scope_idx = (self.scope_idx as i32 + delta).rem_euclid(len) as usize;
                    self.build_session(ctx);
                }
                Nav::Stay
            }
        };
        // A round that leaves nothing due ends today's review on the done page.
        if self.session.as_ref().is_some_and(SpellSession::showing_result)
            && ctx.index.due_count(&ctx.progress, wordbook::today()) == 0
        {
            self.end_round();
        }
        nav
    }

    fn draw(&mut self, ctx: &mut Ctx, c: &Canvas) {
        match self.session.as_mut() {
            Some(session) => session.draw(ctx, c, t("review_again"), t("back")),
            None => self.draw_done(ctx, c),
        }
    }
}
