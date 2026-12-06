//! Spaced-repetition Memory Review screen: either cross-book from the Start
//! page's "Review today" tile (strictly isolated by language, switchable with
//! L/R) or scoped to a single unit from the Unit page's 4th "Memory" card.
//! Reuses `SpellSession` and appends `m: "review"` records to `history.jsonl`.

use super::app::{Ctx, Nav, Screen};
use super::canvas::{self as cv, Canvas};
use super::input::Button;
use super::practice::{book_characters, SpellItem, SpellOutcome, SpellSession};
use super::text::Face;
use super::widgets;
use wordbook::i18n::t;
use wordbook::lesson::Lesson;
use wordbook::memory::{due_sort_key, FilterScope, MemoryState, SenseIndex};
use wordbook::practice::practisable;

const MAX_ROUND: usize = 12;
const AMBER: raylib_sys::Color = cv::rgb(0xf59e0b);
const AMBER_DARK: raylib_sys::Color = cv::rgb(0xd97706);

enum ReviewKind {
    Global { scopes: Vec<FilterScope>, scope_idx: usize },
    Unit(Lesson),
}

pub struct Review {
    kind: ReviewKind,
    session: Option<SpellSession>,
}

impl Review {
    /// Global review opened from the Start page's "Review today" tile.
    pub fn global(ctx: &mut Ctx) -> Review {
        let today = wordbook::today();
        let due = ctx.index.due_entries(&ctx.progress, today);
        let scopes = ctx.index.scopes_for(&due);
        let scope_idx = SenseIndex::initial_scope(&scopes, ctx.settings.unit.as_deref());
        let mut r = Review { kind: ReviewKind::Global { scopes, scope_idx }, session: None };
        r.build_session(ctx);
        r
    }

    /// Unit-scoped memory review opened from the Unit page's 4th "Memory" card.
    pub fn for_unit(ctx: &mut Ctx, lesson: Lesson) -> Review {
        let mut r = Review { kind: ReviewKind::Unit(lesson), session: None };
        r.build_session(ctx);
        r
    }

    fn build_session(&mut self, ctx: &mut Ctx) {
        let today = wordbook::today();
        match &mut self.kind {
            ReviewKind::Global { scopes, scope_idx } => {
                let due = ctx.index.due_entries(&ctx.progress, today);
                *scopes = ctx.index.scopes_for(&due);
                if scopes.is_empty() {
                    self.session = None;
                    return;
                }
                *scope_idx = (*scope_idx).min(scopes.len() - 1);
                let scope = scopes[*scope_idx].clone();
                let mut items: Vec<SpellItem> = due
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
                    self.session = None;
                    return;
                }
                items.truncate(MAX_ROUND);
                let pool =
                    if scope.chinese { ctx.index.han_pool(scope.book_path.as_deref()).to_vec() } else { Vec::new() };
                let pill = if scopes.len() > 1 { format!("L/R {}", scope.label()) } else { scope.label() };
                self.session = Some(SpellSession::new(
                    ctx,
                    t("review_title").to_string(),
                    Some(pill),
                    "review",
                    AMBER,
                    AMBER_DARK,
                    true,
                    scopes.len() > 1,
                    items,
                    scope.chinese,
                    pool,
                ));
            }
            ReviewKind::Unit(lesson) => {
                let chinese = lesson.chinese();
                let pool = if chinese { book_characters(lesson) } else { Vec::new() };
                // Prioritize due and mistake words in this unit; if all caught up, consolidate lowest-box words.
                let mut urgent: Vec<(&wordbook::lesson::Word, MemoryState)> = lesson
                    .words
                    .iter()
                    .filter(|w| practisable(&w.word, chinese))
                    .filter_map(|w| {
                        let st = ctx.progress.memory_state(&w.id)?;
                        (st.is_due(today) || st.is_mistake()).then_some((w, st))
                    })
                    .collect();
                urgent.sort_by_key(|(w, st)| due_sort_key(&w.id, st));

                let chosen: Vec<SpellItem> = if !urgent.is_empty() {
                    urgent
                        .into_iter()
                        .take(MAX_ROUND)
                        .map(|(w, _)| SpellItem { word: w.clone(), lesson_id: lesson.id.clone(), unit_caption: None })
                        .collect()
                } else {
                    let mut all: Vec<(&wordbook::lesson::Word, u8)> = lesson
                        .words
                        .iter()
                        .filter(|w| practisable(&w.word, chinese))
                        .map(|w| (w, ctx.progress.memory_state(&w.id).map_or(0, |s| s.box_idx)))
                        .collect();
                    all.sort_by_key(|(_, b)| *b);
                    all.into_iter()
                        .take(MAX_ROUND)
                        .map(|(w, _)| SpellItem { word: w.clone(), lesson_id: lesson.id.clone(), unit_caption: None })
                        .collect()
                };
                if chosen.is_empty() {
                    self.session = None;
                    return;
                }
                self.session = Some(SpellSession::new(
                    ctx,
                    t("review_title").to_string(),
                    None,
                    "review",
                    AMBER,
                    AMBER_DARK,
                    true,
                    false,
                    chosen,
                    chinese,
                    pool,
                ));
            }
        }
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
        match session.update(ctx) {
            SpellOutcome::Stay => Nav::Stay,
            SpellOutcome::Pop => Nav::Pop,
            SpellOutcome::Restart => {
                self.build_session(ctx);
                Nav::Stay
            }
            SpellOutcome::SwitchScope(delta) => {
                if let ReviewKind::Global { scopes, scope_idx } = &mut self.kind {
                    if scopes.len() > 1 {
                        let len = scopes.len() as i32;
                        *scope_idx = (*scope_idx as i32 + delta).rem_euclid(len) as usize;
                        self.build_session(ctx);
                    }
                }
                Nav::Stay
            }
        }
    }

    fn draw(&mut self, ctx: &mut Ctx, c: &Canvas) {
        let Some(session) = self.session.as_mut() else {
            c.text_mid(&ctx.text, Face::Title, t("review_title"), 24.0, 31.0, 22.0, cv::INK);
            c.circle(cv::W / 2.0, 196.0, 48.0, cv::GREEN_DARK);
            c.circle(cv::W / 2.0, 190.0, 48.0, cv::GREEN);
            widgets::check(c, cv::W / 2.0, 190.0, 52.0, cv::WHITE);
            c.text_center(&ctx.text, Face::Title, t("no_due"), cv::W / 2.0, 282.0, 24.0, cv::INK);
            widgets::hints(ctx, c, &[("B", t("back"))], false);
            return;
        };
        session.draw(ctx, c, t("review_again"), t("back"));
    }
}
