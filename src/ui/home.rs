//! Home: three panels side by side, one shown at a time and slid with left
//! and right. Achievements shows the streak as a badge to show off; Learn
//! holds today's review and the next lesson; Studying sets the unit, what
//! to practise, the memory curve and new words a day, each in a sheet.

use super::app::{Ctx, Nav, Screen};
use super::badges::BadgeWall;
use super::canvas::{self as cv, alpha, Canvas};
use super::input::Button;
use super::level::Level;
use super::sheet::{Item, Outcome, Sheet};
use super::text::Face;
use super::widgets;
use wordbook::badges;
use wordbook::curve::Curve;
use wordbook::game::{self, Scope};
use wordbook::i18n::{fill, t, unit_label};
use wordbook::progress::Stage;
use wordbook::settings::NEW_CHOICES;

const TOP: f32 = 58.0;
const SCOPES: [Scope; 3] = [Scope::Unit, Scope::Mistakes, Scope::All];

#[derive(Clone, Copy, PartialEq)]
enum Choice {
    Unit,
    Content,
    Curve,
    New,
}

pub struct Home {
    panel: usize,
    /// Where the panels are drawn, following `panel`.
    slide: f32,
    focus: [usize; 3],
    sheet: Option<(Choice, Sheet)>,
}

pub fn curve_label(c: Curve) -> &'static str {
    match c {
        Curve::Ebbinghaus => t("curve_ebbinghaus"),
        Curve::Leitner => t("curve_leitner"),
        Curve::Sm2 => t("curve_sm2"),
        Curve::Cram => t("curve_cram"),
    }
}

fn curve_about(c: Curve) -> &'static str {
    match c {
        Curve::Ebbinghaus => t("about_ebbinghaus"),
        Curve::Leitner => t("about_leitner"),
        Curve::Sm2 => t("about_sm2"),
        Curve::Cram => t("about_cram"),
    }
}

pub fn scope_label(s: Scope) -> &'static str {
    match s {
        Scope::Mistakes => t("scope_mistakes"),
        Scope::All => t("scope_all"),
        _ => t("scope_unit"),
    }
}

/// A unit's name for lists: `Unit 4 · We love animals`.
pub fn unit_name(ctx: &Ctx, l: usize) -> String {
    let lesson = &ctx.lessons[l];
    match unit_label(&lesson.id) {
        Some(u) if !lesson.title.is_empty() => format!("{u} · {}", lesson.title),
        Some(u) => u,
        None => lesson.title.clone(),
    }
}

fn minutes(words: usize, per_word: f32) -> usize {
    ((words as f32 * per_word).ceil() as usize).max(1)
}

impl Home {
    pub fn new(ctx: &Ctx) -> Home {
        let due = game::scope_words(&ctx.lessons, Scope::Review, ctx.lesson(), &ctx.progress, ctx.today).len();
        Home { panel: 1, slide: 1.0, focus: [0, if due > 0 { 0 } else { 1 }, 0], sheet: None }
    }

    fn start(&mut self, ctx: &mut Ctx, scope: Scope) -> Nav {
        if ctx.lessons.is_empty() {
            ctx.toast(t("no_unit_sub"));
            return Nav::Stay;
        }
        match Level::start(ctx, scope) {
            Some(level) => Nav::Push(Box::new(level)),
            None => {
                ctx.toast(match scope {
                    Scope::Review => t("nothing_review"),
                    Scope::Mistakes => t("nothing_mistakes"),
                    _ => t("nothing_here"),
                });
                Nav::Stay
            }
        }
    }

    fn open(&mut self, ctx: &Ctx, choice: Choice) {
        let sheet = match choice {
            Choice::Unit => {
                let items = (0..ctx.lessons.len())
                    .map(|l| {
                        let lesson = &ctx.lessons[l];
                        Item::new(unit_name(ctx, l), format!("{} · {}", lesson.book, fill("n_words", &[&lesson.words.len()])))
                    })
                    .collect();
                Sheet::new(ctx, t("choose_unit"), items, ctx.lesson())
            }
            Choice::Content => {
                let items = SCOPES
                    .iter()
                    .map(|&s| {
                        let n = game::scope_words(&ctx.lessons, s, ctx.lesson(), &ctx.progress, ctx.today).len();
                        let sub = match s {
                            Scope::Mistakes => fill("scope_mistakes_sub", &[&n]),
                            Scope::All => fill("scope_all_sub", &[&n]),
                            _ => {
                                let unit = ctx.lesson().map(|l| unit_name(ctx, l)).unwrap_or_default();
                                fill("scope_unit_sub", &[&n, &unit])
                            }
                        };
                        Item::new(scope_label(s), sub)
                    })
                    .collect();
                Sheet::new(ctx, t("choose_content"), items, SCOPES.iter().position(|&s| s == ctx.settings.scope))
            }
            Choice::Curve => {
                let items = Curve::ALL
                    .iter()
                    .map(|&c| {
                        let gaps: Vec<String> = c.preview(5).iter().map(|d| d.to_string()).collect();
                        let sub = format!("{} · {}", fill("days_gaps", &[&gaps.join("→")]), curve_about(c));
                        Item::new(curve_label(c), sub)
                    })
                    .collect();
                Sheet::new(ctx, t("memory_curve"), items, Curve::ALL.iter().position(|&c| c == ctx.settings.curve))
            }
            Choice::New => {
                let items = NEW_CHOICES
                    .iter()
                    .map(|&n| {
                        let m = minutes(n as usize, 0.7);
                        let sub = if n == 6 { fill("recommended", &[&m]) } else { fill("minutes", &[&m]) };
                        Item::new(fill("n_words", &[&n]), sub)
                    })
                    .collect();
                Sheet::new(ctx, t("choose_new"), items, NEW_CHOICES.iter().position(|&n| n == ctx.settings.new_per_day))
            }
        };
        self.sheet = Some((choice, sheet));
    }

    fn choose(&mut self, ctx: &mut Ctx, choice: Choice, k: usize) {
        match choice {
            Choice::Unit => ctx.settings.lesson = Some(ctx.lessons[k].id.clone()),
            Choice::Content => ctx.settings.scope = SCOPES[k],
            Choice::Curve => {
                ctx.settings.curve = Curve::ALL[k];
                ctx.progress.set_curve(Curve::ALL[k]);
            }
            Choice::New => ctx.settings.new_per_day = NEW_CHOICES[k],
        }
        ctx.save_settings();
    }
}

impl Screen for Home {
    fn update(&mut self, ctx: &mut Ctx) -> Nav {
        self.slide += (self.panel as f32 - self.slide) * (ctx.dt * 12.0).min(1.0);
        if let Some((choice, sheet)) = &mut self.sheet {
            match sheet.update(ctx) {
                Outcome::Stay => {}
                Outcome::Close => self.sheet = None,
                Outcome::Pick(k) => {
                    let choice = *choice;
                    self.sheet = None;
                    self.choose(ctx, choice, k);
                }
            }
            return Nav::Stay;
        }
        let i = &ctx.input;
        if i.pressed(Button::B) {
            return Nav::Quit;
        }
        if (i.pressed(Button::Left) || i.pressed(Button::L)) && self.panel > 0 {
            self.panel -= 1;
        }
        if (i.pressed(Button::Right) || i.pressed(Button::R)) && self.panel < 2 {
            self.panel += 1;
        }
        let rows = [1, 2, 4][self.panel];
        let f = &mut self.focus[self.panel];
        if i.pressed(Button::Up) && *f > 0 {
            *f -= 1;
        }
        if i.pressed(Button::Down) && *f + 1 < rows {
            *f += 1;
        }
        if !i.pressed(Button::A) {
            return Nav::Stay;
        }
        match (self.panel, self.focus[self.panel]) {
            (0, _) => Nav::Push(Box::new(BadgeWall::new())),
            (1, 0) => self.start(ctx, Scope::Review),
            (1, _) => {
                let scope = ctx.settings.scope;
                self.start(ctx, scope)
            }
            (_, row) => {
                if !ctx.lessons.is_empty() {
                    self.open(ctx, [Choice::Unit, Choice::Content, Choice::Curve, Choice::New][row]);
                }
                Nav::Stay
            }
        }
    }

    fn resume(&mut self, ctx: &mut Ctx) {
        ctx.today = wordbook::today();
    }

    fn draw(&mut self, ctx: &mut Ctx, c: &Canvas) {
        let title = [t("tab_badges"), t("tab_learn"), t("tab_now")][self.panel];
        widgets::title(ctx, c, title);
        self.draw_pills(ctx, c);
        c.clip(0.0, TOP, cv::W, 360.0);
        for p in 0..3 {
            let x = (p as f32 - self.slide) * cv::W;
            if x.abs() >= cv::W {
                continue;
            }
            match p {
                0 => self.draw_badge(ctx, c, x),
                1 => self.draw_learn(ctx, c, x),
                _ => self.draw_now(ctx, c, x),
            }
        }
        c.unclip();
        widgets::dots(c, 3, self.slide, 425.0);
        let a = [t("all_badges"), t("start"), t("change")][self.panel];
        if self.panel == 0 {
            widgets::hints(ctx, c, &[("A", a), ("←→", t("swipe"))], false);
        } else {
            widgets::hints(ctx, c, &[("A", a), ("↑↓", t("choose")), ("←→", t("swipe"))], false);
        }
        if let Some((_, sheet)) = &self.sheet {
            sheet.draw(ctx, c);
        }
    }
}

impl Home {
    fn draw_pills(&self, ctx: &mut Ctx, c: &Canvas) {
        let xp = ctx.stats.xp.to_string();
        let w = ctx.text.measure(Face::Title, &xp, 16.0) + 46.0;
        let mut x = 612.0 - w;
        c.fill(x, 15.0, w, 32.0, 16.0, cv::SURFACE);
        widgets::star(c, x + 20.0, 31.0, 9.0, cv::YELLOW_DARK);
        c.text_mid(&ctx.text, Face::Title, &xp, x + 34.0, 31.0, 16.0, cv::YELLOW_DARK);
        let streak = ctx.progress.streak(ctx.today).to_string();
        let w = ctx.text.measure(Face::Title, &streak, 16.0) + 46.0;
        x -= w + 10.0;
        c.fill(x, 15.0, w, 32.0, 16.0, cv::SURFACE);
        widgets::flame(ctx, c, x + 20.0, 30.0, 18.0);
        c.text_mid(&ctx.text, Face::Title, &streak, x + 34.0, 31.0, 16.0, cv::INK);
    }

    fn draw_badge(&self, ctx: &mut Ctx, c: &Canvas, ox: f32) {
        let (cx, cy) = (ox + 320.0, TOP + 83.0);
        widgets::rays(c, cx, cy, 70.0, 112.0, 18, ctx.time as f32 * 20.0, alpha(cv::YELLOW, 0.28));
        c.circle(cx, cy + 6.0, 75.0, cv::PURPLE_DARK);
        c.circle(cx, cy, 75.0, cv::YELLOW);
        c.circle(cx, cy, 67.0, cv::PURPLE);
        let streak = ctx.progress.streak(ctx.today);
        c.text_center(&ctx.text, Face::Title, &streak.to_string(), cx, cy - 8.0, 62.0, cv::WHITE);
        c.text_center(&ctx.text, Face::Bold, t("days"), cx, cy + 34.0, 16.0, cv::WHITE);
        let badge = badges::streak_badge(&ctx.stats);
        let name = t(badge_key("badge_", badge.id));
        c.text_center(&ctx.text, Face::Title, name, cx, TOP + 192.0, 28.0, cv::INK);
        let sub = if streak > 0 { fill("streak_sub", &[&streak]) } else { t("streak_none").to_string() };
        c.text_center(&ctx.text, Face::Body, &sub, cx, TOP + 226.0, 15.0, cv::MUTED);
        let facts = ctx.facts();
        let stats = [
            (facts.mastered.to_string(), t("stat_mastered")),
            (ctx.stats.badges.len().to_string(), t("stat_badges")),
            (ctx.stats.best_combo.to_string(), t("stat_combo")),
        ];
        let w = (440.0 - 24.0) / 3.0;
        for (k, (n, label)) in stats.iter().enumerate() {
            let x = ox + 100.0 + k as f32 * (w + 12.0);
            let y = TOP + 252.0;
            widgets::card(c, x, y, w, 70.0, 18.0, false);
            c.text_center(&ctx.text, Face::Title, n, x + w / 2.0, y + 27.0, 25.0, cv::INK);
            c.text_center(&ctx.text, Face::Body, label, x + w / 2.0, y + 52.0, 12.0, cv::MUTED);
        }
    }

    fn draw_learn(&self, ctx: &mut Ctx, c: &Canvas, ox: f32) {
        let due = game::scope_words(&ctx.lessons, Scope::Review, ctx.lesson(), &ctx.progress, ctx.today).len();
        let (title, sub) = if due > 0 {
            (fill("review_title", &[&due]), fill("review_sub", &[&minutes(due, 0.25)]))
        } else {
            (t("review_none").to_string(), t("review_none_sub").to_string())
        };
        let focus = self.focus[1];
        let icon = if due > 0 { cv::PURPLE } else { cv::GREEN };
        draw_big_card(ctx, c, ox, TOP + 20.0, focus == 0, icon, &title, &sub, |c, cx, cy, color| {
            if due > 0 {
                widgets::again(c, cx, cy, 44.0, color)
            } else {
                widgets::check(c, cx, cy, 40.0, color)
            }
        });
        let (title, sub) = lesson_card(ctx);
        draw_big_card(ctx, c, ox, TOP + 172.0, focus == 1, cv::BLUE, &title, &sub, |c, cx, cy, color| {
            widgets::play(c, cx + 3.0, cy, 40.0, color)
        });
    }

    fn draw_now(&self, ctx: &mut Ctx, c: &Canvas, ox: f32) {
        let focus = self.focus[2];
        let (x, y, w) = (ox + 40.0, TOP + 6.0, 560.0);
        widgets::card(c, x, y, w, 128.0, 26.0, focus == 0);
        let Some(l) = ctx.lesson() else {
            c.text_mid(&ctx.text, Face::Title, t("no_unit"), x + 26.0, y + 50.0, 24.0, cv::INK);
            let sub = ctx.text.fit(Face::Body, t("no_unit_sub"), 14.0, w - 52.0);
            c.text_mid(&ctx.text, Face::Body, &sub, x + 26.0, y + 84.0, 14.0, cv::MUTED);
            return;
        };
        let lesson = ctx.lessons[l].clone();
        c.fill(x + 20.0, y + 18.0, 92.0, 92.0, 20.0, cv::SURFACE);
        if let Some(tex) = lesson.words.iter().find_map(|w| w.image.clone()).and_then(|p| ctx.image(&p)) {
            c.texture_fit(&tex, x + 24.0, y + 22.0, 84.0, 84.0, cv::WHITE);
        }
        let tx = x + 130.0;
        let book = ctx.text.fit(Face::Body, &lesson.book, 13.0, w - 150.0);
        c.text_mid(&ctx.text, Face::Body, &book, tx, y + 36.0, 13.0, cv::MUTED);
        let name = unit_name(ctx, l);
        let size = widgets::fit_size(&ctx.text, Face::Title, &name, 26.0, 18.0, w - 150.0);
        let name = ctx.text.fit(Face::Title, &name, size, w - 150.0);
        c.text_mid(&ctx.text, Face::Title, &name, tx, y + 66.0, size, cv::INK);
        let total = lesson.words.len().max(1);
        let learned = lesson.words.iter().filter(|w| ctx.progress.word(&w.id).stage() != Stage::New).count();
        widgets::bar(c, tx, y + 90.0, 240.0, 10.0, learned as f32 / total as f32, cv::YELLOW);
        let rows = [
            (t("content"), scope_label(ctx.settings.scope).to_string()),
            (t("memory_curve"), curve_label(ctx.settings.curve).to_string()),
            (t("new_per_day"), fill("n_words", &[&ctx.settings.new_per_day])),
        ];
        for (k, (label, value)) in rows.iter().enumerate() {
            let ry = TOP + 152.0 + k as f32 * 62.0;
            let focused = focus == k + 1;
            if focused {
                widgets::outlined(c, x, ry, w, 54.0, 18.0, cv::SURFACE, cv::PURPLE, cv::PURPLE_DARK, 5.0);
            }
            let cy = ry + 27.0;
            c.text_mid(&ctx.text, Face::Body, label, x + 24.0, cy, 18.0, cv::MUTED);
            widgets::chevron(c, x + w - 26.0, cy, 14.0, 2.5, cv::MUTED);
            c.text_right(&ctx.text, Face::Bold, value, x + w - 40.0, cy, 18.0, cv::INK);
        }
    }
}

/// The text key for a badge: `badge_streak3`, `about_streak3`.
pub fn badge_key(prefix: &str, id: &str) -> &'static str {
    let key = format!("{prefix}{id}");
    wordbook::i18n::TEXTS.iter().find(|(k, ..)| *k == key).map_or("", |(k, ..)| k)
}

/// The lesson card's title and line: new words of the unit, or practice.
fn lesson_card(ctx: &Ctx) -> (String, String) {
    let Some(l) = ctx.lesson() else { return (t("no_unit").into(), t("no_unit_sub").into()) };
    let size = ctx.settings.level_size as usize;
    let scope = ctx.settings.scope;
    let words = game::scope_words(&ctx.lessons, scope, Some(l), &ctx.progress, ctx.today);
    let n = words.len().min(size);
    let lesson = &ctx.lessons[l];
    match scope {
        Scope::Mistakes => (fill("mistakes_title", &[&words.len()]), fill("minutes", &[&minutes(n, 0.6)])),
        Scope::All => (fill("all_title", &[&words.len()]), fill("minutes", &[&minutes(n, 0.6)])),
        _ => {
            let unit = unit_label(&lesson.id).unwrap_or_else(|| lesson.title.clone());
            let unseen = words.iter().filter(|r| !ctx.progress.word(&game::word(&ctx.lessons, **r).id).seen()).count();
            let new = unseen.min(ctx.new_left()).min(size);
            let title = if new > 0 { format!("{unit} · {}", fill("new_n", &[&new])) } else { format!("{unit} · {}", t("practice")) };
            (title, fill("lesson_sub", &[&lesson.title, &minutes(n, 0.7)]))
        }
    }
}

/// A large card with an icon square, a title and a line under it.
#[allow(clippy::too_many_arguments)]
fn draw_big_card(
    ctx: &Ctx,
    c: &Canvas,
    ox: f32,
    y: f32,
    focused: bool,
    icon: raylib_sys::Color,
    title: &str,
    sub: &str,
    glyph: impl Fn(&Canvas, f32, f32, raylib_sys::Color),
) {
    let (x, w, h) = (ox + 40.0, 560.0, 124.0);
    let y = if focused { y - 2.0 } else { y };
    if focused {
        widgets::block(c, x, y, w, h, 26.0, cv::PURPLE, cv::PURPLE_DARK, 5.0);
    } else {
        widgets::card(c, x, y, w, h, 26.0, false);
    }
    let (ix, iy) = (x + 28.0, y + (h - 70.0) / 2.0);
    c.fill(ix, iy, 70.0, 70.0, 22.0, if focused { alpha(cv::WHITE, 0.22) } else { icon });
    glyph(c, ix + 35.0, iy + 35.0, cv::WHITE);
    let (ink, muted) = if focused { (cv::WHITE, alpha(cv::WHITE, 0.82)) } else { (cv::INK, cv::MUTED) };
    let tw = w - 190.0;
    let size = widgets::fit_size(&ctx.text, Face::Title, title, 25.0, 18.0, tw);
    c.text_mid(&ctx.text, Face::Title, title, x + 118.0, y + 50.0, size, ink);
    let sub = ctx.text.fit(Face::Body, sub, 14.0, tw);
    c.text_mid(&ctx.text, Face::Body, &sub, x + 118.0, y + 82.0, 14.0, muted);
    widgets::chevron(c, x + w - 34.0, y + h / 2.0, 20.0, 3.5, if focused { cv::WHITE } else { cv::LINE });
}
