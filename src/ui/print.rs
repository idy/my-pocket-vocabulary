//! Print Worksheet dialog: unified entry point for Normal Unit printing
//! (`Y` on UnitPage) and Mistakes Book printing (`Y` on Mistakes).
//!
//! All `gizlet print` subprocess calls (`printers`, `submit`, `status`,
//! `cancel`) execute asynchronously on background threads via `PrintWorker`,
//! keeping the handheld UI at 60 FPS at all times.

use super::app::{Ctx, Nav, Screen};
use super::canvas::{self as cv, alpha, Canvas};
use super::input::Button;
use super::text::Face;
use super::widgets;
use raylib_sys::Color;
use wordbook::i18n::{fill, t};
use wordbook::lesson::{Lesson, Word};
use wordbook::print::{
    self, default_printer, direct_out_path, JobReport, JobState, PrintError, PrintEvent, PrintWorker, PrinterInfo,
    PrinterStatus,
};
use wordbook::settings::PrintTemplate;
use wordbook::worksheet::{self, chinese_dictation_words, WorksheetItem, WorksheetSpec, ITEMS_PER_PAGE};

#[derive(Clone, Copy, PartialEq, Eq)]
enum SourceChoice {
    UnitAll,
    UnitMistakes,
    ZhDictation,
    ZhAll,
    MistakesAll,
    Mistakes2Plus,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OrderChoice {
    Shuffled,
    UnitOrder,
    ByLapses,
}

enum PrinterState {
    Checking,
    Ready(PrinterInfo),
    /// `gizlet print` exists (Gizlet OS) but no printer is configured yet.
    None,
    /// `gizlet` CLI is not installed (desktop macOS / Windows); save PDF directly.
    DesktopOnly,
}

enum JobPhase {
    Idle,
    Submitting,
    Active(JobReport),
    Canceling,
    Completed(String),
    Canceled,
    Failed(String),
}

pub struct PrintDialog {
    is_mistakes: bool,
    chinese: bool,
    sheet_title: String,
    slug: String,
    /// Full candidate list with lapses attached.
    all_items: Vec<WorksheetItem>,
    /// Cached selection for the active `source_idx`.
    selected_cache: Vec<WorksheetItem>,
    sources: Vec<SourceChoice>,
    source_idx: usize,
    template: PrintTemplate,
    order: OrderChoice,
    answer_key: bool,
    show_badge: bool,
    focus_row: usize,
    worker: PrintWorker,
    printer_state: PrinterState,
    phase: JobPhase,
}

impl PrintDialog {
    /// Normal unit print modal opened via `Y` on `UnitPage`.
    pub fn for_unit(ctx: &mut Ctx, sheet_title: String, slug: String, lesson: Lesson) -> PrintDialog {
        let chinese = lesson.chinese();
        let all_items: Vec<WorksheetItem> = lesson
            .words
            .iter()
            .map(|w| WorksheetItem {
                word: w.clone(),
                lapses: ctx.progress.memory_state(&w.id).map_or(0, |st| st.lapses),
            })
            .collect();

        let mut sources = Vec::new();
        if chinese {
            let (_, has_dict) = chinese_dictation_words(&lesson.words);
            if has_dict {
                sources.push(SourceChoice::ZhDictation);
            }
            sources.push(SourceChoice::ZhAll);
        } else {
            sources.push(SourceChoice::UnitAll);
            let unit_mistakes = all_items.iter().any(|it| ctx.progress.is_mistake(&it.word.id));
            if unit_mistakes {
                sources.push(SourceChoice::UnitMistakes);
            }
        }

        let template = ctx.settings.print_template;
        let order = if ctx.settings.print_shuffle { OrderChoice::Shuffled } else { OrderChoice::UnitOrder };
        let answer_key = ctx.settings.print_answer_key;
        Self::init(ctx, false, chinese, sheet_title, slug, all_items, sources, template, order, answer_key, false)
    }

    /// Mistakes print modal opened via `Y` on `Mistakes`.
    pub fn for_mistakes(
        ctx: &mut Ctx,
        sheet_title: String,
        slug: String,
        chinese: bool,
        items: Vec<WorksheetItem>,
    ) -> PrintDialog {
        let mut sources = vec![SourceChoice::MistakesAll];
        let count_2plus = items.iter().filter(|it| it.lapses >= 2).count();
        if count_2plus > 0 && count_2plus < items.len() {
            sources.push(SourceChoice::Mistakes2Plus);
        }
        let template = ctx.settings.print_template;
        let answer_key = ctx.settings.print_answer_key;
        Self::init(
            ctx,
            true,
            chinese,
            sheet_title,
            slug,
            items,
            sources,
            template,
            OrderChoice::ByLapses,
            answer_key,
            true,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn init(
        ctx: &Ctx,
        is_mistakes: bool,
        chinese: bool,
        sheet_title: String,
        slug: String,
        all_items: Vec<WorksheetItem>,
        sources: Vec<SourceChoice>,
        template: PrintTemplate,
        order: OrderChoice,
        answer_key: bool,
        show_badge: bool,
    ) -> PrintDialog {
        let mut chars = sheet_title.clone();
        for it in &all_items {
            chars.push_str(&it.word.word);
        }
        ctx.text.need(&chars);

        let worker = PrintWorker::new();
        worker.start_query_printers();

        let mut dialog = PrintDialog {
            is_mistakes,
            chinese,
            sheet_title,
            slug,
            all_items,
            selected_cache: Vec::new(),
            sources,
            source_idx: 0,
            template,
            order,
            answer_key,
            show_badge,
            focus_row: 0,
            worker,
            printer_state: PrinterState::Checking,
            phase: JobPhase::Idle,
        };
        dialog.refresh_selected(ctx);
        dialog
    }

    fn refresh_selected(&mut self, ctx: &Ctx) {
        self.selected_cache = self.compute_selected(ctx);
    }

    fn compute_selected(&self, ctx: &Ctx) -> Vec<WorksheetItem> {
        let src = self.sources.get(self.source_idx).copied().unwrap_or(SourceChoice::UnitAll);
        match src {
            SourceChoice::UnitAll | SourceChoice::ZhAll | SourceChoice::MistakesAll => self.all_items.clone(),
            SourceChoice::UnitMistakes => {
                self.all_items.iter().filter(|it| ctx.progress.is_mistake(&it.word.id)).cloned().collect()
            }
            SourceChoice::ZhDictation => {
                let words: Vec<Word> = self.all_items.iter().map(|it| it.word.clone()).collect();
                let (chosen, _) = chinese_dictation_words(&words);
                chosen
                    .into_iter()
                    .map(|w| {
                        let lapses = self.all_items.iter().find(|it| it.word.id == w.id).map_or(0, |it| it.lapses);
                        WorksheetItem { word: w, lapses }
                    })
                    .collect()
            }
            SourceChoice::Mistakes2Plus => self.all_items.iter().filter(|it| it.lapses >= 2).cloned().collect(),
        }
    }

    fn source_label(&self) -> String {
        let count = self.selected_cache.len();
        match self.sources.get(self.source_idx).copied().unwrap_or(SourceChoice::UnitAll) {
            SourceChoice::UnitAll => fill("src_unit_all", &[&count]),
            SourceChoice::UnitMistakes => fill("src_unit_mistakes", &[&count]),
            SourceChoice::ZhDictation => fill("src_zh_dictation", &[&count]),
            SourceChoice::ZhAll => fill("src_zh_all", &[&count]),
            SourceChoice::MistakesAll => fill("src_mistakes_all", &[&count]),
            SourceChoice::Mistakes2Plus => fill("src_mistakes_2plus", &[&count]),
        }
    }

    fn template_label(&self) -> &'static str {
        match (self.chinese, self.template) {
            (false, PrintTemplate::Dictation) => t("tpl_en_dictation"),
            (false, PrintTemplate::Trace) => t("tpl_en_trace"),
            (true, PrintTemplate::Dictation) => t("tpl_zh_dictation"),
            (true, PrintTemplate::Trace) => t("tpl_zh_trace"),
        }
    }

    fn order_label(&self) -> &'static str {
        match self.order {
            OrderChoice::Shuffled => t("order_shuffle"),
            OrderChoice::UnitOrder => t("order_unit"),
            OrderChoice::ByLapses => t("order_lapses"),
        }
    }

    fn is_busy(&self) -> bool {
        matches!(self.phase, JobPhase::Submitting | JobPhase::Active(_) | JobPhase::Canceling)
    }

    fn can_submit_to_printer(&self) -> bool {
        direct_out_path().is_some() || matches!(self.printer_state, PrinterState::Ready(_))
    }

    fn toggle_row(&mut self, ctx: &mut Ctx, dir: i32) {
        match self.focus_row {
            0 => {
                if self.sources.len() > 1 {
                    let len = self.sources.len() as i32;
                    self.source_idx = (self.source_idx as i32 + dir).rem_euclid(len) as usize;
                    self.refresh_selected(ctx);
                }
            }
            1 => {
                self.template = match self.template {
                    PrintTemplate::Dictation => PrintTemplate::Trace,
                    PrintTemplate::Trace => PrintTemplate::Dictation,
                };
                ctx.settings.print_template = self.template;
                ctx.save_settings();
            }
            2 => {
                self.order = if self.is_mistakes {
                    match self.order {
                        OrderChoice::ByLapses => OrderChoice::Shuffled,
                        _ => OrderChoice::ByLapses,
                    }
                } else {
                    let next = match self.order {
                        OrderChoice::Shuffled => OrderChoice::UnitOrder,
                        _ => OrderChoice::Shuffled,
                    };
                    ctx.settings.print_shuffle = next == OrderChoice::Shuffled;
                    ctx.save_settings();
                    next
                };
            }
            3 => {
                self.answer_key = !self.answer_key;
                ctx.settings.print_answer_key = self.answer_key;
                ctx.save_settings();
            }
            4 if self.is_mistakes => {
                self.show_badge = !self.show_badge;
            }
            _ => {}
        }
    }

    fn start_print(&mut self, ctx: &mut Ctx) {
        let mut items = self.selected_cache.clone();
        if items.is_empty() {
            ctx.toast(t("nothing_to_print"));
            return;
        }
        if self.order == OrderChoice::Shuffled {
            ctx.rng.shuffle(&mut items);
        }
        let spec = WorksheetSpec {
            title: self.sheet_title.clone(),
            chinese: self.chinese,
            template: self.template,
            is_mistakes: self.is_mistakes,
            answer_key: self.answer_key,
            show_mistake_badge: self.show_badge,
            items,
        };
        let pdf = worksheet::build_pdf(&spec);
        let saved = match print::save_worksheet(&ctx.save, &self.slug, &pdf) {
            Ok(path) => path,
            Err(e) => {
                self.phase = JobPhase::Failed(e.to_string());
                return;
            }
        };

        if self.can_submit_to_printer() {
            let printer_name = match &self.printer_state {
                PrinterState::Ready(p) => Some(p.name.clone()),
                _ => None,
            };
            self.phase = JobPhase::Submitting;
            self.worker.start_submit(saved, self.sheet_title.clone(), printer_name);
        } else {
            let name =
                saved.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "worksheet.pdf".into());
            self.phase = JobPhase::Completed(fill("print_saved", &[&format!("worksheets/{name}")]));
        }
    }

    fn drain_events(&mut self, ctx: &Ctx) {
        for ev in self.worker.poll() {
            match ev {
                PrintEvent::Printers(Ok(list)) => {
                    if let Some(p) = default_printer(&list).cloned() {
                        ctx.text.need(&p.name);
                        self.printer_state = PrinterState::Ready(p);
                    } else {
                        self.printer_state = PrinterState::None;
                    }
                }
                PrintEvent::Printers(Err(PrintError::Unavailable)) => {
                    self.printer_state = PrinterState::DesktopOnly;
                }
                PrintEvent::Printers(Err(_)) => {
                    self.printer_state = PrinterState::None;
                }
                PrintEvent::DirectSaved(Ok(path)) => {
                    let s = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    self.phase = JobPhase::Completed(fill("print_saved", &[&s]));
                }
                PrintEvent::DirectSaved(Err(e)) => {
                    self.phase = JobPhase::Failed(e);
                }
                PrintEvent::Submitted(Ok(job)) => {
                    self.apply_job(job);
                }
                PrintEvent::Submitted(Err(e)) => {
                    self.phase = JobPhase::Failed(e.to_string());
                }
                PrintEvent::Status(job) => {
                    if matches!(self.phase, JobPhase::Active(_) | JobPhase::Submitting)
                        || (matches!(self.phase, JobPhase::Canceling) && job.state.finished())
                    {
                        self.apply_job(job);
                    }
                }
                PrintEvent::Canceled(Ok(())) => {
                    self.phase = JobPhase::Canceled;
                }
                PrintEvent::Canceled(Err(e)) => {
                    self.phase = JobPhase::Failed(e.to_string());
                }
            }
        }
    }

    fn apply_job(&mut self, job: JobReport) {
        match job.state {
            JobState::Completed => self.phase = JobPhase::Completed(t("print_done").to_string()),
            JobState::Canceled => self.phase = JobPhase::Canceled,
            JobState::Aborted => {
                let msg = if job.message.is_empty() { "aborted".to_string() } else { job.message };
                self.phase = JobPhase::Failed(msg);
            }
            JobState::Pending | JobState::Processing => self.phase = JobPhase::Active(job),
        }
    }
}

fn printer_status_text(p: &PrinterInfo) -> (String, Color) {
    match &p.status {
        PrinterStatus::Ready => (fill("printer_ready", &[&p.name]), cv::GREEN_DARK),
        PrinterStatus::Printing => (fill("printer_busy", &[&p.name]), cv::BLUE_DARK),
        PrinterStatus::Offline => (fill("printer_offline", &[&p.name]), cv::MUTED),
        PrinterStatus::OutOfPaper => (fill("printer_out_of_paper", &[&p.name]), cv::CORAL_DARK),
        PrinterStatus::Jam => (fill("printer_jam", &[&p.name]), cv::CORAL_DARK),
        PrinterStatus::DoorOpen => (fill("printer_door_open", &[&p.name]), cv::CORAL_DARK),
        PrinterStatus::OutOfInk => (fill("printer_out_of_ink", &[&p.name]), cv::CORAL_DARK),
        PrinterStatus::Stopped(reason) => {
            let r = if reason.is_empty() { "stopped" } else { reason.as_str() };
            (fill("printer_stopped", &[&p.name, &r]), cv::CORAL_DARK)
        }
        PrinterStatus::Unknown(s) => (format!("{} {s}", p.name), cv::MUTED),
    }
}

impl Screen for PrintDialog {
    fn update(&mut self, ctx: &mut Ctx) -> Nav {
        self.drain_events(ctx);
        let i = &ctx.input;
        if i.pressed(Button::B) {
            return Nav::Pop;
        }
        if let JobPhase::Active(job) = &self.phase {
            if i.pressed(Button::X) {
                let id = job.id;
                self.phase = JobPhase::Canceling;
                self.worker.start_cancel(id);
            }
            return Nav::Stay;
        }
        if self.is_busy() {
            return Nav::Stay;
        }
        let max_row = if self.is_mistakes { 4 } else { 3 };
        if i.pressed(Button::Up) && self.focus_row > 0 {
            self.focus_row -= 1;
        } else if i.pressed(Button::Down) && self.focus_row < max_row {
            self.focus_row += 1;
        } else if i.pressed(Button::Left) {
            self.toggle_row(ctx, -1);
        } else if i.pressed(Button::Right) {
            self.toggle_row(ctx, 1);
        } else if i.pressed(Button::A) {
            if matches!(self.printer_state, PrinterState::Checking) && direct_out_path().is_none() {
                return Nav::Stay;
            }
            self.start_print(ctx);
        }
        Nav::Stay
    }

    fn draw(&mut self, ctx: &mut Ctx, c: &Canvas) {
        let (cl, cr) = c.content_x(920.0);
        let lx = cl + 24.0;
        let rx = cr - 24.0;
        let total_w = (rx - lx).max(592.0);
        let preview_w = 214.0;
        let gap = 22.0;
        let ox = lx;
        let ow = (total_w - preview_w - gap).max(348.0);
        let preview_x = ox + ow + gap;

        let heading = if self.is_mistakes { t("print_mistakes_title") } else { t("print_unit_title") };
        let heading = ctx.text.fit(Face::Title, heading, 20.0, (total_w - 220.0).max(300.0));
        let pages = self.selected_cache.len().max(1).div_ceil(ITEMS_PER_PAGE);
        let row5_label = if self.is_mistakes { t("print_badge") } else { t("print_paper") };
        let row5_val = if self.is_mistakes {
            if self.show_badge { t("badge_on") } else { t("badge_off") }.to_string()
        } else {
            t("paper_a4").to_string()
        };
        let rows: [(&str, String, bool); 5] = [
            (t("print_source"), self.source_label(), self.sources.len() > 1),
            (t("print_template"), self.template_label().to_string(), true),
            (t("print_order"), self.order_label().to_string(), true),
            (t("print_key"), if self.answer_key { t("key_on") } else { t("key_off") }.to_string(), true),
            (row5_label, row5_val, self.is_mistakes),
        ];

        let oy = 62.0;
        let row_h = 44.0;
        let row_gap = 8.0;
        let cta_y = 332.0;

        // ---- Pass 1: ALL shapes (header badge, 5 option rows, CTA, A4 paper & staves) in ShapeAtlas ----
        match &self.printer_state {
            PrinterState::Checking => {
                let lbl = t("printer_checking");
                let tw = ctx.text.measure(Face::Bold, lbl, 13.0);
                widgets::spinner(c, rx - tw - 12.0, 30.0, 7.0, cv::PURPLE, ctx.time);
            }
            PrinterState::Ready(_) => {}
            PrinterState::None => {
                let lbl = t("printer_none");
                let pw = ctx.text.measure(Face::Bold, lbl, 12.5) + 20.0;
                c.fill(rx - pw, 17.0, pw, 26.0, 13.0, cv::SURFACE);
            }
            PrinterState::DesktopOnly => {
                let lbl = t("printer_desktop");
                let pw = ctx.text.measure(Face::Bold, lbl, 12.5) + 20.0;
                c.fill(rx - pw, 17.0, pw, 26.0, 13.0, cv::PURPLE_SOFT);
            }
        }

        for (idx, _) in rows.iter().enumerate() {
            let y = oy + idx as f32 * (row_h + row_gap);
            let focused = idx == self.focus_row && !self.is_busy();
            if focused {
                widgets::outlined(c, ox, y, ow, row_h, 12.0, cv::rgb(0xefeaff), cv::PURPLE, cv::PURPLE_DARK, 3.0);
            } else {
                widgets::outlined(c, ox, y, ow, row_h, 12.0, cv::SURFACE, cv::LINE, cv::LINE, 2.0);
            }
        }

        match &self.phase {
            JobPhase::Idle => {
                if matches!(self.printer_state, PrinterState::Checking) && direct_out_path().is_none() {
                    widgets::outlined(c, ox, cta_y + 24.0, ow, 52.0, 16.0, cv::SURFACE, cv::LINE, cv::LINE, 4.0);
                    widgets::spinner(c, ox + 28.0, cta_y + 50.0, 10.0, cv::PURPLE, ctx.time);
                } else if matches!(self.printer_state, PrinterState::None | PrinterState::DesktopOnly)
                    && direct_out_path().is_none()
                {
                    widgets::block(c, ox, cta_y + 42.0, ow, 44.0, 14.0, cv::BLUE, cv::BLUE_DARK, 4.0);
                } else {
                    widgets::block(c, ox, cta_y + 24.0, ow, 52.0, 16.0, cv::GREEN, cv::GREEN_DARK, 5.0);
                }
            }
            JobPhase::Submitting => {
                widgets::outlined(c, ox, cta_y + 18.0, ow, 58.0, 14.0, cv::SURFACE, cv::PURPLE, cv::PURPLE_DARK, 3.0);
                widgets::spinner(c, ox + 28.0, cta_y + 47.0, 11.0, cv::PURPLE, ctx.time);
            }
            JobPhase::Active(_) => {
                widgets::outlined(
                    c,
                    ox,
                    cta_y + 14.0,
                    ow,
                    66.0,
                    14.0,
                    cv::rgb(0xfffbeb),
                    cv::YELLOW_DARK,
                    cv::YELLOW_DARK,
                    3.0,
                );
                widgets::spinner(c, ox + 26.0, cta_y + 38.0, 10.0, cv::rgb(0xd97706), ctx.time);
            }
            JobPhase::Canceling => {
                widgets::outlined(c, ox, cta_y + 18.0, ow, 58.0, 14.0, cv::CORAL_SOFT, cv::CORAL, cv::CORAL_DARK, 3.0);
                widgets::spinner(c, ox + 28.0, cta_y + 47.0, 10.0, cv::CORAL_DARK, ctx.time);
            }
            JobPhase::Completed(_) => {
                widgets::outlined(c, ox, cta_y + 18.0, ow, 58.0, 14.0, cv::GREEN_SOFT, cv::GREEN, cv::GREEN_DARK, 3.0);
            }
            JobPhase::Canceled => {
                widgets::outlined(c, ox, cta_y + 18.0, ow, 58.0, 14.0, cv::SURFACE, cv::LINE, cv::LINE, 3.0);
            }
            JobPhase::Failed(_) => {
                widgets::outlined(c, ox, cta_y + 18.0, ow, 58.0, 14.0, cv::CORAL_SOFT, cv::CORAL, cv::CORAL_DARK, 3.0);
            }
        }

        // A4 preview shapes (still inside Pass 1 ShapeAtlas batch!).
        let preview_rect = (preview_x, 68.0, preview_w, 302.0);
        self.draw_a4_preview_shapes(c, preview_rect);

        // ---- Pass 2: A4 mini photos ----
        self.draw_a4_preview_photos(ctx, c, preview_rect);

        // ---- Pass 3: ALL text in FontAtlas ----
        c.text_mid(&ctx.text, Face::Title, &heading, lx, 30.0, 20.0, cv::INK);
        match &self.printer_state {
            PrinterState::Checking => {
                let lbl = t("printer_checking");
                let tw = ctx.text.measure(Face::Bold, lbl, 13.0);
                c.text_mid(&ctx.text, Face::Bold, lbl, rx - tw, 30.0, 13.0, cv::MUTED);
            }
            PrinterState::Ready(p) => {
                let (txt, color) = printer_status_text(p);
                let txt = format!("● {}", ctx.text.fit(Face::Bold, &txt, 13.0, 210.0));
                c.text_right(&ctx.text, Face::Bold, &txt, rx, 30.0, 13.0, color);
            }
            PrinterState::None => {
                let lbl = t("printer_none");
                let pw = ctx.text.measure(Face::Bold, lbl, 12.5) + 20.0;
                c.text_center(&ctx.text, Face::Bold, lbl, rx - pw / 2.0, 30.0, 12.5, cv::MUTED);
            }
            PrinterState::DesktopOnly => {
                let lbl = t("printer_desktop");
                let pw = ctx.text.measure(Face::Bold, lbl, 12.5) + 20.0;
                c.text_center(&ctx.text, Face::Bold, lbl, rx - pw / 2.0, 30.0, 12.5, cv::PURPLE_DARK);
            }
        }
        for (idx, (k, v, editable)) in rows.iter().enumerate() {
            let y = oy + idx as f32 * (row_h + row_gap);
            let focused = idx == self.focus_row && !self.is_busy();
            c.text_mid(&ctx.text, Face::Bold, k, ox + 14.0, y + row_h / 2.0, 14.5, cv::SOFT);
            let val = if *editable && focused { format!("◀ {v} ▶") } else { v.clone() };
            let val = ctx.text.fit(Face::Bold, &val, 14.0, ow - 108.0);
            let vc = if focused { cv::PURPLE_DARK } else { cv::INK };
            c.text_right(&ctx.text, Face::Bold, &val, ox + ow - 14.0, y + row_h / 2.0, 14.0, vc);
        }
        match &self.phase {
            JobPhase::Idle => {
                if matches!(self.printer_state, PrinterState::Checking) && direct_out_path().is_none() {
                    c.text_mid(&ctx.text, Face::Bold, t("printer_checking"), ox + 52.0, cta_y + 50.0, 15.5, cv::MUTED);
                } else if matches!(self.printer_state, PrinterState::None | PrinterState::DesktopOnly)
                    && direct_out_path().is_none()
                {
                    let hint_key = if matches!(self.printer_state, PrinterState::DesktopOnly) {
                        "printer_desktop_hint"
                    } else {
                        "printer_none_hint"
                    };
                    let note = widgets::lines(&ctx.text, Face::Bold, t(hint_key), 12.5, ow - 12.0, 2);
                    for (k, line) in note.iter().enumerate() {
                        c.text_mid(
                            &ctx.text,
                            Face::Bold,
                            line,
                            ox + 4.0,
                            cta_y + 8.0 + k as f32 * 16.0,
                            12.5,
                            cv::MUTED,
                        );
                    }
                    let btn = fill("print_save_cta", &[&pages]);
                    let btn = ctx.text.fit(Face::Title, &btn, 15.5, ow - 20.0);
                    c.text_center(&ctx.text, Face::Title, &btn, ox + ow / 2.0, cta_y + 64.0, 15.5, cv::WHITE);
                } else {
                    let btn = fill("print_cta", &[&pages]);
                    let btn = ctx.text.fit(Face::Title, &btn, 17.0, ow - 20.0);
                    c.text_center(&ctx.text, Face::Title, &btn, ox + ow / 2.0, cta_y + 50.0, 17.0, cv::WHITE);
                }
            }
            JobPhase::Submitting => {
                c.text_mid(&ctx.text, Face::Bold, t("print_submitting"), ox + 52.0, cta_y + 47.0, 15.5, cv::INK);
            }
            JobPhase::Active(job) => {
                let msg = if job.pages.1 > 0 && job.state == JobState::Processing {
                    fill("print_printing_pages", &[&job.pages.0.max(1), &job.pages.1])
                } else if job.state == JobState::Processing {
                    t("print_printing").to_string()
                } else {
                    t("print_pending").to_string()
                };
                let msg = ctx.text.fit(Face::Bold, &msg, 15.0, ow - 64.0);
                c.text_mid(&ctx.text, Face::Bold, &msg, ox + 48.0, cta_y + 38.0, 15.0, cv::INK);
                if let Some(PrinterStatus::Stopped(reason)) = &job.status {
                    let warn = ctx.text.fit(Face::Bold, reason, 12.5, ow - 60.0);
                    c.text_mid(&ctx.text, Face::Bold, &warn, ox + 48.0, cta_y + 60.0, 12.5, cv::CORAL_DARK);
                }
            }
            JobPhase::Canceling => {
                c.text_mid(&ctx.text, Face::Bold, t("print_canceling"), ox + 52.0, cta_y + 47.0, 15.0, cv::CORAL_DARK);
            }
            JobPhase::Completed(msg) => {
                let txt = ctx.text.fit(Face::Bold, msg, 14.0, ow - 28.0);
                c.text_center(&ctx.text, Face::Bold, &txt, ox + ow / 2.0, cta_y + 47.0, 14.0, cv::GREEN_DARK);
            }
            JobPhase::Canceled => {
                c.text_center(&ctx.text, Face::Bold, t("print_canceled"), ox + ow / 2.0, cta_y + 47.0, 15.0, cv::SOFT);
            }
            JobPhase::Failed(err) => {
                let txt = ctx.text.fit(Face::Bold, &fill("print_failed", &[err]), 13.5, ow - 24.0);
                c.text_center(&ctx.text, Face::Bold, &txt, ox + ow / 2.0, cta_y + 47.0, 13.5, cv::CORAL_DARK);
            }
        }
        self.draw_a4_preview_text(ctx, c, preview_rect);

        // Footer hints.
        if matches!(self.phase, JobPhase::Active(_)) {
            widgets::hints(ctx, c, &[("X", t("cancel_print")), ("B", t("back"))], false);
        } else {
            let a_lbl = if self.can_submit_to_printer() { t("print_action") } else { t("save_pdf") };
            widgets::hints(ctx, c, &[("A", a_lbl), ("↑↓", t("options")), ("←→", t("switch")), ("B", t("back"))], false);
        }
    }
}

impl PrintDialog {
    fn draw_a4_preview_shapes(&self, c: &Canvas, (x, y, w, h): (f32, f32, f32, f32)) {
        c.shadow(x, y, w, h, 6.0, 6.0, 16.0, alpha(cv::INK, 0.14), true);
        c.fill(x, y, w, h, 6.0, cv::WHITE);
        c.outline(x, y, w, h, 6.0, 1.5, cv::rgb(0xcbd5e1));

        let pad = 11.0;
        let ix = x + pad;
        let iw = w - 2.0 * pad;
        c.fill(ix, y + 26.0, iw, 1.5, 0.0, cv::INK);

        let col_gap = 7.0;
        let col_w = (iw - col_gap) / 2.0;
        let grid_y = y + 34.0;
        let row_step = 44.0;

        for (k, _) in self.selected_cache.iter().take(ITEMS_PER_PAGE).enumerate() {
            let col = k % 2;
            let row = k / 2;
            let cx = ix + col as f32 * (col_w + col_gap);
            let cy = grid_y + row as f32 * row_step;

            // Mini picture frame (solid outline via 2 rects: 8v instead of rounded outline).
            c.fill(cx, cy + 6.0, 24.0, 24.0, 3.0, cv::rgb(0xcbd5e1));
            c.fill(cx + 0.8, cy + 6.8, 22.4, 22.4, 2.5, cv::rgb(0xfffaf0));

            let lx = cx + 28.0;
            let lw = (col_w - 28.0).max(20.0);
            if self.chinese {
                c.fill(lx, cy + 7.0, lw * 0.48, 2.5, 0.0, cv::TEAL);
                for g in 0..2 {
                    let gx = lx + g as f32 * 18.0;
                    let gy = cy + 13.0;
                    c.outline(gx, gy, 15.0, 15.0, 0.0, 0.9, cv::TEAL);
                    c.fill(gx + 2.0, gy + 7.2, 11.0, 0.6, 0.0, alpha(cv::TEAL, 0.45));
                    c.fill(gx + 7.2, gy + 2.0, 0.6, 11.0, 0.0, alpha(cv::TEAL, 0.45));
                }
            } else if self.template == PrintTemplate::Trace {
                c.fill(lx, cy + 6.0, lw * 0.55, 2.5, 0.0, cv::rgb(0x94a3b8));
                for s in 0..2 {
                    let sy = cy + 12.0 + s as f32 * 11.0;
                    c.fill(lx, sy, lw, 0.7, 0.0, cv::rgb(0xcbd5e1));
                    c.fill(lx, sy + 5.5, lw, 1.0, 0.0, cv::rgb(0xe11d48));
                    c.fill(lx, sy + 8.0, lw, 0.7, 0.0, cv::rgb(0xcbd5e1));
                }
            } else {
                c.fill(lx, cy + 10.0, lw, 0.8, 0.0, cv::rgb(0xcbd5e1));
                for d in 0..7 {
                    let dx = lx + d as f32 * (lw / 7.0);
                    c.fill(dx, cy + 15.5, lw / 11.0, 0.7, 0.0, cv::rgb(0x94a3b8));
                }
                c.fill(lx, cy + 21.0, lw, 1.1, 0.0, cv::rgb(0xe11d48));
                c.fill(lx, cy + 26.5, lw, 0.8, 0.0, cv::rgb(0xcbd5e1));
            }
        }

        let fy = y + h - 22.0;
        if self.answer_key {
            for d in 0..16 {
                let dx = ix + d as f32 * (iw / 16.0);
                c.fill(dx, fy, iw / 24.0, 0.8, 0.0, cv::rgb(0x94a3b8));
            }
        } else {
            c.fill(ix, fy + 2.0, iw, 0.7, 0.0, cv::rgb(0xe2e8f0));
        }
    }

    fn draw_a4_preview_photos(&self, ctx: &mut Ctx, c: &Canvas, (x, y, w, _h): (f32, f32, f32, f32)) {
        let pad = 11.0;
        let ix = x + pad;
        let iw = w - 2.0 * pad;
        let col_gap = 7.0;
        let col_w = (iw - col_gap) / 2.0;
        let grid_y = y + 34.0;
        let row_step = 44.0;
        for (k, it) in self.selected_cache.iter().take(ITEMS_PER_PAGE).enumerate() {
            let col = k % 2;
            let row = k / 2;
            let cx = ix + col as f32 * (col_w + col_gap);
            let cy = grid_y + row as f32 * row_step;
            widgets::photo(ctx, c, it.word.image.as_deref(), (cx + 1.0, cy + 7.0, 22.0, 22.0), 2.5);
        }
        if self.is_mistakes && self.show_badge {
            for (k, it) in self.selected_cache.iter().take(ITEMS_PER_PAGE).enumerate() {
                if it.lapses > 0 {
                    let col = k % 2;
                    let row = k / 2;
                    let cx = ix + col as f32 * (col_w + col_gap);
                    let cy = grid_y + row as f32 * row_step;
                    c.fill(cx + 15.0, cy + 22.0, 9.0, 7.0, 2.0, cv::CORAL);
                }
            }
        }
    }

    fn draw_a4_preview_text(&self, ctx: &Ctx, c: &Canvas, (x, y, w, h): (f32, f32, f32, f32)) {
        let pad = 11.0;
        let ix = x + pad;
        let iw = w - 2.0 * pad;
        let hdr = ctx.text.fit(Face::Bold, &self.sheet_title, 9.5, iw - 38.0);
        c.text_mid(&ctx.text, Face::Bold, &hdr, ix, y + 18.0, 9.5, cv::INK);
        let cnt = format!("__/{}", self.selected_cache.len());
        c.text_right(&ctx.text, Face::Bold, &cnt, ix + iw, y + 18.0, 8.5, cv::MUTED);
        let fy = y + h - 22.0;
        if self.answer_key {
            let preview_key: String = self
                .selected_cache
                .iter()
                .take(4)
                .enumerate()
                .map(|(k, it)| format!("{}.{}", k + 1, it.word.word))
                .collect::<Vec<_>>()
                .join(" ");
            let line = format!("Key: {preview_key}…");
            let line = ctx.text.fit(Face::Bold, &line, 7.5, iw);
            c.text_mid(&ctx.text, Face::Bold, &line, ix, fy + 10.0, 7.5, cv::MUTED);
        } else {
            c.text_mid(&ctx.text, Face::Bold, "A4 · 210×297 mm", ix, fy + 11.0, 7.5, cv::MUTED);
        }
    }
}
