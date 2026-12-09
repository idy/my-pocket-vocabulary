//! Pure-Rust Portrait A4 (`595.28 × 841.89 pt`, `210 × 297 mm`) printable
//! worksheet PDF generator.
//!
//! Layout invariants:
//! - Always Portrait A4, `14 mm` margins, 2 columns × 5 rows (`10` words/page,
//!   automatically paginated when there are more than 10 words).
//! - English worksheets (unit dictation, mistakes dictation, phonics tracing)
//!   are strictly picture-only with standard 4-line English staves and NEVER
//!   print Chinese meanings on the prompts.
//! - Chinese worksheets print pinyin above teal tianzige (`田字格`) squares,
//!   automatically falling back to a headword-blanked meaning hint when
//!   `word.pinyin` is absent in `lesson.json`.
//! - Word `.jpg` artwork is embedded directly via `/DCTDecode` without
//!   recompression (PNG / progressive / non-RGB images decode cleanly via
//!   `image` + `/FlateDecode`).
//! - Text uses `ab_glyph` with multi-tier font fallback (`$GIZLET_FONT_DIR` →
//!   macOS / Linux system fonts → built-in PDF Helvetica) and never bundles
//!   font files.

use crate::lesson::Word;
use crate::phonics;
use crate::practice::is_han;
use crate::settings::PrintTemplate;
use ab_glyph::{point, Font, FontVec, PxScale, ScaleFont};
use flate2::write::ZlibEncoder;
use flate2::Compression;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};

pub const MM: f32 = 72.0 / 25.4;
/// Portrait A4 width in PDF points (`210 mm`).
pub const PAGE_W: f32 = 210.0 * MM;
/// Portrait A4 height in PDF points (`297 mm`).
pub const PAGE_H: f32 = 297.0 * MM;
/// Words laid out per Portrait A4 page (2 columns × 5 rows).
pub const ITEMS_PER_PAGE: usize = 10;

const MARGIN_MM: f32 = 14.0;
const INK: (u8, u8, u8) = (26, 32, 44);
const MUTED: (u8, u8, u8) = (86, 99, 120);
const RULE: (u8, u8, u8) = (203, 213, 225);
const MID_LINE: (u8, u8, u8) = (148, 163, 184);
const RED_BASE: (u8, u8, u8) = (225, 29, 72);
const TEAL_FRAME: (u8, u8, u8) = (13, 148, 136);
const TEAL_CROSS: (u8, u8, u8) = (94, 210, 198);
const TEAL_TEXT: (u8, u8, u8) = (15, 118, 110);
const CREAM_BG: (u8, u8, u8) = (255, 250, 240);
const BADGE_BG: (u8, u8, u8) = (255, 228, 230);
const BADGE_BORDER: (u8, u8, u8) = (253, 164, 175);
const BADGE_FG: (u8, u8, u8) = (190, 18, 60);
const GHOST_INK: (u8, u8, u8) = (198, 206, 218);
const WHITE: (u8, u8, u8) = (255, 255, 255);

/// One question row on a printable worksheet.
#[derive(Clone, Debug)]
pub struct WorksheetItem {
    pub word: Word,
    /// Number of past lapses (shown as `×N` badge on mistakes sheets when enabled).
    pub lapses: u32,
}

/// Complete specification for rendering a Portrait A4 worksheet PDF.
#[derive(Clone, Debug)]
pub struct WorksheetSpec {
    pub title: String,
    pub chinese: bool,
    pub template: PrintTemplate,
    pub is_mistakes: bool,
    pub answer_key: bool,
    pub show_mistake_badge: bool,
    pub items: Vec<WorksheetItem>,
}

impl WorksheetSpec {
    pub fn page_count(&self) -> usize {
        self.items.len().max(1).div_ceil(ITEMS_PER_PAGE)
    }
}

/// Filters a Chinese unit's words to `dictation == true`; if none are marked
/// for dictation (pure literacy/pinyin lesson), falls back to all words.
pub fn chinese_dictation_words(words: &[Word]) -> (Vec<Word>, bool) {
    let dict: Vec<Word> = words.iter().filter(|w| w.dictation).cloned().collect();
    if dict.is_empty() {
        (words.to_vec(), false)
    } else {
        (dict, true)
    }
}

/// Replaces any Han characters belonging to `headword` with `＿` so a Chinese
/// meaning fallback never leaks the target character.
pub fn blank_han(text: &str, headword: &str) -> String {
    let masked: String = text.chars().map(|c| if is_han(c) && headword.contains(c) { '＿' } else { c }).collect();
    let trimmed = masked.trim();
    if trimmed.chars().count() > 14 {
        let mut s: String = trimmed.chars().take(13).collect();
        s.push('…');
        s
    } else {
        trimmed.to_string()
    }
}

/// Fallback hint for a rare English word missing an illustration file (no Chinese!).
fn english_missing_image_hint(word: &str) -> String {
    let mut out = String::new();
    let mut first = true;
    for ch in word.chars() {
        if ch.is_ascii_alphabetic() {
            if first {
                out.push(ch);
                first = false;
            } else {
                out.push('_');
            }
        } else {
            out.push(ch);
        }
    }
    if out.chars().count() > 12 {
        let mut s: String = out.chars().take(11).collect();
        s.push('…');
        s
    } else {
        out
    }
}

/// Font bank resolved with multi-tier fallback (no fonts bundled in binary).
#[derive(Default)]
pub struct FontBank {
    regular: Option<FontVec>,
    bold: Option<FontVec>,
    cjk: Option<FontVec>,
}

impl FontBank {
    /// Empty bank forcing native PDF Helvetica fallback (useful for headless tests).
    pub fn none() -> FontBank {
        FontBank::default()
    }

    /// Resolves fonts in priority order:
    /// 1. `$GIZLET_FONT_DIR/GizletSans-{Regular,Bold}.{ttf,otf}`
    /// 2. macOS, Windows, and Linux system CJK & Latin fonts
    /// 3. None (PDF built-in Helvetica fallback)
    pub fn load() -> FontBank {
        let mut bank = FontBank::default();

        // 1. Gizlet Runtime font directory.
        if let Ok(dir) = std::env::var("GIZLET_FONT_DIR") {
            let dir = Path::new(&dir);
            if !dir.as_os_str().is_empty() {
                bank.regular =
                    load_first_font(&[dir.join("GizletSans-Regular.ttf"), dir.join("GizletSans-Regular.otf")]);
                bank.bold = load_first_font(&[dir.join("GizletSans-Bold.ttf"), dir.join("GizletSans-Bold.otf")]);
            }
        }

        // 2. System CJK & Latin fonts on macOS, Windows, and Linux.
        let win_fonts = std::env::var_os("WINDIR")
            .map(|w| PathBuf::from(w).join("Fonts"))
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows\Fonts"));
        let regular_has_cjk = bank.regular.as_ref().is_some_and(has_cjk);
        if !regular_has_cjk {
            let mut cjk_candidates: Vec<PathBuf> = vec![
                "/System/Library/Fonts/PingFang.ttc".into(),
                "/System/Library/Fonts/Hiragino Sans GB.ttc".into(),
                "/System/Library/Fonts/STHeiti Medium.ttc".into(),
                "/System/Library/Fonts/STHeiti Light.ttc".into(),
                "/System/Library/Fonts/Supplemental/Arial Unicode.ttf".into(),
                "/Library/Fonts/Arial Unicode.ttf".into(),
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc".into(),
                "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc".into(),
                "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc".into(),
                "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc".into(),
                "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf".into(),
            ];
            if cfg!(windows) {
                for name in ["msyh.ttc", "simhei.ttf", "simsun.ttc", "Deng.ttf"] {
                    cjk_candidates.push(win_fonts.join(name));
                }
            }
            bank.cjk = load_first_cjk_font_paths(&cjk_candidates);
        }

        if bank.regular.is_none() && bank.cjk.is_none() {
            let mut regular_candidates: Vec<PathBuf> = vec![
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into(),
                "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf".into(),
                "/System/Library/Fonts/Geneva.ttf".into(),
            ];
            if cfg!(windows) {
                regular_candidates.push(win_fonts.join("segoeui.ttf"));
                regular_candidates.push(win_fonts.join("arial.ttf"));
            }
            bank.regular = load_first_font(&regular_candidates);
        }
        if bank.bold.is_none() {
            let mut bold_candidates: Vec<PathBuf> = vec![
                "/System/Library/Fonts/STHeiti Medium.ttc".into(),
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc".into(),
                "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf".into(),
                "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf".into(),
            ];
            if cfg!(windows) {
                bold_candidates.push(win_fonts.join("msyhbd.ttc"));
                bold_candidates.push(win_fonts.join("segoeuib.ttf"));
                bold_candidates.push(win_fonts.join("arialbd.ttf"));
            }
            bank.bold = load_first_font(&bold_candidates);
        }

        bank
    }

    pub fn has_outline_font(&self) -> bool {
        self.regular.is_some() || self.bold.is_some() || self.cjk.is_some()
    }

    fn font_for(&self, ch: char, bold: bool) -> Option<&FontVec> {
        let primary = if bold {
            self.bold.as_ref().or(self.regular.as_ref()).or(self.cjk.as_ref())
        } else {
            self.regular.as_ref().or(self.cjk.as_ref()).or(self.bold.as_ref())
        };
        if let Some(f) = primary {
            if f.glyph_id(ch).0 != 0 {
                return Some(f);
            }
        }
        if let Some(f) = self.cjk.as_ref() {
            if f.glyph_id(ch).0 != 0 {
                return Some(f);
            }
        }
        if let Some(f) = self.regular.as_ref() {
            if f.glyph_id(ch).0 != 0 {
                return Some(f);
            }
        }
        primary
    }
}

fn has_cjk(font: &FontVec) -> bool {
    font.glyph_id('中').0 != 0 && font.glyph_id('日').0 != 0
}

fn load_font_file(path: &Path, require_cjk: bool) -> Option<FontVec> {
    let bytes = std::fs::read(path).ok()?;
    if let Ok(f) = FontVec::try_from_vec(bytes.clone()) {
        if !require_cjk || has_cjk(&f) {
            return Some(f);
        }
    }
    for idx in 0..8 {
        if let Ok(f) = FontVec::try_from_vec_and_index(bytes.clone(), idx) {
            if f.glyph_id('A').0 != 0 && (!require_cjk || has_cjk(&f)) {
                return Some(f);
            }
        }
    }
    None
}

fn load_first_font(paths: &[std::path::PathBuf]) -> Option<FontVec> {
    paths.iter().find_map(|p| load_font_file(p, false))
}

fn load_first_cjk_font_paths(paths: &[PathBuf]) -> Option<FontVec> {
    paths.iter().find_map(|p| load_font_file(p, true))
}

/// Builds a Portrait A4 PDF from `spec` using system / runtime fonts.
pub fn build_pdf(spec: &WorksheetSpec) -> Vec<u8> {
    let fonts = FontBank::load();
    build_pdf_with_fonts(spec, &fonts)
}

/// Builds a Portrait A4 PDF using an explicit `FontBank` (enables testing the
/// zero-font Helvetica fallback deterministically).
pub fn build_pdf_with_fonts(spec: &WorksheetSpec, fonts: &FontBank) -> Vec<u8> {
    let mut pdf = Pdf::new();
    let total_items = spec.items.len();
    let total_pages = spec.page_count();

    for page_idx in 0..total_pages {
        let start = page_idx * ITEMS_PER_PAGE;
        let end = (start + ITEMS_PER_PAGE).min(total_items);
        let slice = if start < end { &spec.items[start..end] } else { &[] };
        let mut canvas = PageCanvas::new(PAGE_W, PAGE_H);
        draw_page(&mut pdf, &mut canvas, fonts, spec, slice, start, page_idx, total_pages);
        pdf.add_page(canvas);
    }

    pdf.finish(&spec.title)
}

#[allow(clippy::too_many_arguments)]
fn draw_page(
    pdf: &mut Pdf,
    c: &mut PageCanvas,
    fonts: &FontBank,
    spec: &WorksheetSpec,
    slice: &[WorksheetItem],
    start_idx: usize,
    page_idx: usize,
    total_pages: usize,
) {
    let left = MARGIN_MM * MM;
    let right = PAGE_W - MARGIN_MM * MM;
    let usable_w = right - left;

    // 1. Header (`y = 266..283 mm`).
    let rule_y = 266.0 * MM;
    let title_y = 271.5 * MM;
    draw_text_fit(pdf, c, fonts, &spec.title, left, title_y, 15.0, true, INK, WHITE, usable_w * 0.56, Align::Left);

    let meta = header_meta(spec, page_idx, total_pages);
    draw_text_fit(pdf, c, fonts, &meta, right, title_y + 1.0, 9.5, false, MUTED, WHITE, usable_w * 0.43, Align::Right);

    c.stroke_color(INK);
    c.line_width(1.4);
    c.line(left, rule_y, right, rule_y);

    // 2. Body: 2 columns × 5 rows (`y = 34..260 mm`).
    let col_gap = 6.0 * MM;
    let col_w = (usable_w - col_gap) / 2.0; // 88 mm
    let row_h = 42.0 * MM;
    let row_step = 45.8 * MM;
    let grid_top = 260.0 * MM;

    for (local_i, item) in slice.iter().enumerate() {
        let num = start_idx + local_i + 1;
        let col = local_i % 2;
        let row = local_i / 2;
        let col_x = left + col as f32 * (col_w + col_gap);
        let row_top = grid_top - row as f32 * row_step;
        let row_mid = row_top - row_h / 2.0;

        draw_item_cell(pdf, c, fonts, spec, item, num, col_x, col_w, row_mid);
    }

    // 3. Footer / Tear-off answer key (`y = 14..31 mm`).
    draw_footer(pdf, c, fonts, spec, slice, start_idx, page_idx, total_pages, left, right);
}

fn header_meta(spec: &WorksheetSpec, page_idx: usize, total_pages: usize) -> String {
    let total = spec.items.len();
    let page_suffix = if total_pages > 1 { format!("  p.{}/{}", page_idx + 1, total_pages) } else { String::new() };
    if spec.chinese {
        format!("姓名：______  日期：___/___  ___/{total}{page_suffix}")
    } else if spec.template == PrintTemplate::Trace {
        format!("Read · Trace · Copy  Date: ___/___{page_suffix}")
    } else if spec.is_mistakes {
        format!("By lapses  Date: ___/___  ___/{total}{page_suffix}")
    } else {
        format!("Name: ______  Date: ___/___  ___/{total}{page_suffix}")
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_item_cell(
    pdf: &mut Pdf,
    c: &mut PageCanvas,
    fonts: &FontBank,
    spec: &WorksheetSpec,
    item: &WorksheetItem,
    num: usize,
    col_x: f32,
    col_w: f32,
    row_mid: f32,
) {
    // Left 24 × 24 mm picture box.
    let pic_size = 24.0 * MM;
    let pic_x = col_x;
    let pic_y = row_mid - pic_size / 2.0;

    c.fill_color(CREAM_BG);
    c.fill_rect(pic_x, pic_y, pic_size, pic_size);
    c.stroke_color(RULE);
    c.line_width(0.75);
    c.stroke_rect(pic_x, pic_y, pic_size, pic_size);

    let mut drew_image = false;
    if let Some(path) = item.word.image.as_deref() {
        if let Some((img, iw, ih)) = embed_picture(pdf, path) {
            let pad = 1.0 * MM;
            let box_w = pic_size - 2.0 * pad;
            let box_h = pic_size - 2.0 * pad;
            let scale = (box_w / iw.max(1) as f32).min(box_h / ih.max(1) as f32);
            let dw = iw as f32 * scale;
            let dh = ih as f32 * scale;
            let dx = pic_x + pad + (box_w - dw) / 2.0;
            let dy = pic_y + pad + (box_h - dh) / 2.0;
            c.image(img, dx, dy, dw, dh);
            drew_image = true;
        }
    }
    if !drew_image {
        // Rare abstract word without a picture: draw a subtle fallback prompt inside the box.
        let inner = 2.2 * MM;
        c.stroke_color(MID_LINE);
        c.line_width(0.45);
        c.dashed_rect(pic_x + inner, pic_y + inner, pic_size - 2.0 * inner, pic_size - 2.0 * inner, 2.0, 2.0);
        let fallback = if spec.chinese {
            blank_han(&item.word.meaning, &item.word.word)
        } else {
            english_missing_image_hint(&item.word.word)
        };
        draw_text_fit(
            pdf,
            c,
            fonts,
            &fallback,
            pic_x + pic_size / 2.0,
            row_mid - 3.5,
            9.0,
            true,
            MUTED,
            CREAM_BG,
            pic_size - 4.0 * MM,
            Align::Center,
        );
    }

    // Top-left dark number badge (`5.6 × 5.2 mm`).
    let nb_w = if num >= 10 { 6.6 * MM } else { 5.4 * MM };
    let nb_h = 5.0 * MM;
    let nb_x = pic_x + 0.6 * MM;
    let nb_y = pic_y + pic_size - nb_h - 0.6 * MM;
    c.fill_color(INK);
    c.fill_rect(nb_x, nb_y, nb_w, nb_h);
    let num_s = num.to_string();
    c.fill_color(WHITE);
    c.text_center_ascii(nb_x + nb_w / 2.0, nb_y + 3.8, 8.5, true, &num_s);

    // Optional bottom-right mistake count badge (`×N`) on Mistakes worksheets.
    if spec.is_mistakes && spec.show_mistake_badge && item.lapses > 0 {
        let label = format!("×{}", item.lapses);
        let bw = 8.4 * MM;
        let bh = 4.8 * MM;
        let bx = pic_x + pic_size - bw - 0.6 * MM;
        let by = pic_y + 0.6 * MM;
        c.fill_color(BADGE_BG);
        c.fill_rect(bx, by, bw, bh);
        draw_text_fit(
            pdf,
            c,
            fonts,
            &label,
            bx + bw / 2.0,
            by + 3.8,
            7.5,
            true,
            BADGE_FG,
            BADGE_BG,
            bw - 2.4,
            Align::Center,
        );
        c.stroke_color(BADGE_BORDER);
        c.line_width(0.5);
        c.stroke_rect(bx, by, bw, bh);
    }

    // Right 60 mm writing area.
    let wx = col_x + pic_size + 4.0 * MM;
    let ww = (col_x + col_w - wx).max(50.0 * MM);

    if spec.chinese {
        draw_chinese_writing(pdf, c, fonts, spec.template, &item.word, wx, ww, row_mid);
    } else if spec.template == PrintTemplate::Trace {
        draw_english_trace(pdf, c, fonts, &item.word, wx, ww, row_mid);
    } else {
        // Pure picture English dictation: 60 mm × 18 mm four-line stave, ZERO Chinese!
        draw_four_line_stave(c, wx, row_mid - 9.0 * MM, ww, 18.0 * MM);
    }
}

/// Draws a standard 4-line English handwriting stave with red baseline and dashed x-height line.
fn draw_four_line_stave(c: &mut PageCanvas, x: f32, y_bot: f32, w: f32, h: f32) {
    let band = h / 3.0;
    let y0 = y_bot;
    let y1 = y_bot + band; // red baseline
    let y2 = y_bot + 2.0 * band; // dashed mid-line
    let y3 = y_bot + h; // top ascender line

    c.stroke_color(RULE);
    c.line_width(0.55);
    c.line(x, y3, x + w, y3);
    c.line(x, y0, x + w, y0);

    c.stroke_color(MID_LINE);
    c.line_width(0.5);
    c.dashed_line(x, y2, x + w, y2, 2.5, 2.0);

    c.stroke_color(RED_BASE);
    c.line_width(0.8);
    c.line(x, y1, x + w, y1);
}

/// English phonics tracing row (NO Chinese!): phonics dotted syllable hint + ghost stave + copy stave.
fn draw_english_trace(
    pdf: &mut Pdf,
    c: &mut PageCanvas,
    fonts: &FontBank,
    word: &Word,
    wx: f32,
    ww: f32,
    row_mid: f32,
) {
    let ph = phonics::analyze(&word.word, word.phonics.as_ref());
    let syl_hint = ph.dotted().replace('·', " · ");
    draw_text_fit(pdf, c, fonts, &syl_hint, wx, row_mid + 12.2 * MM, 9.0, true, TEAL_TEXT, WHITE, ww, Align::Left);

    // Upper tracing stave (`10.2 mm` tall) with light gray ghost word sitting on the red baseline.
    let stave_h = 10.2 * MM;
    let top_bot = row_mid - 0.5 * MM;
    draw_four_line_stave(c, wx, top_bot, ww, stave_h);
    let ghost_y = top_bot + stave_h / 3.0 + 0.3;
    let ghost_size = fit_ascii_pt(&word.word, 13.5, 9.0, ww - 4.0);
    c.fill_color(GHOST_INK);
    c.text_ascii(wx + 2.0, ghost_y, ghost_size, false, &word.word);

    // Lower blank copying stave (`10.2 mm` tall).
    let low_bot = row_mid - 13.5 * MM;
    draw_four_line_stave(c, wx, low_bot, ww, stave_h);
}

/// Chinese tianzige (`田字格`) row: pinyin (or headword-blanked meaning fallback) + teal grids.
#[allow(clippy::too_many_arguments)]
fn draw_chinese_writing(
    pdf: &mut Pdf,
    c: &mut PageCanvas,
    fonts: &FontBank,
    template: PrintTemplate,
    word: &Word,
    wx: f32,
    ww: f32,
    row_mid: f32,
) {
    let (prompt, prompt_color, prompt_pt) = match word.pinyin.as_deref() {
        Some(py) if !py.is_empty() => (py.to_string(), TEAL_TEXT, 11.0),
        _ => (blank_han(&word.meaning, &word.word), MUTED, 9.2),
    };
    if !prompt.is_empty() {
        draw_text_fit(
            pdf,
            c,
            fonts,
            &prompt,
            wx,
            row_mid + 10.2 * MM,
            prompt_pt,
            true,
            prompt_color,
            WHITE,
            ww,
            Align::Left,
        );
    }

    let chars: Vec<char> = word.word.chars().filter(|ch| is_han(*ch)).collect();
    let count = chars.len().max(1);
    let (cells, cell_mm, gap_mm) = match (template, count) {
        (PrintTemplate::Trace, 1) => (2, 16.5f32, 3.0f32),
        (PrintTemplate::Trace, 2) => (4, 13.2, 2.0),
        (PrintTemplate::Trace, n) => (n.min(4), 13.2, 2.0),
        (PrintTemplate::Dictation, 1) => (2, 16.5, 3.0),
        (PrintTemplate::Dictation, 2) => (2, 16.5, 3.0),
        (PrintTemplate::Dictation, 3) => (3, 15.5, 2.5),
        (PrintTemplate::Dictation, n) => (n.min(4), 13.2, 2.0),
    };
    let cell_pt = cell_mm * MM;
    let gap_pt = gap_mm * MM;
    let gy = row_mid - 11.0 * MM;

    for idx in 0..cells {
        let gx = wx + idx as f32 * (cell_pt + gap_pt);
        draw_tianzige(c, gx, gy, cell_pt);
        if template == PrintTemplate::Trace {
            if let Some(&ch) = chars.get(idx) {
                let s = ch.to_string();
                draw_text_fit(
                    pdf,
                    c,
                    fonts,
                    &s,
                    gx + cell_pt / 2.0,
                    gy + cell_pt * 0.22,
                    cell_pt * 0.72,
                    false,
                    GHOST_INK,
                    WHITE,
                    cell_pt * 0.85,
                    Align::Center,
                );
            }
        }
    }
}

fn draw_tianzige(c: &mut PageCanvas, x: f32, y: f32, size: f32) {
    c.stroke_color(TEAL_CROSS);
    c.line_width(0.45);
    c.dashed_line(x, y + size / 2.0, x + size, y + size / 2.0, 2.0, 2.0);
    c.dashed_line(x + size / 2.0, y, x + size / 2.0, y + size, 2.0, 2.0);

    c.stroke_color(TEAL_FRAME);
    c.line_width(0.85);
    c.stroke_rect(x, y, size, size);
}

#[allow(clippy::too_many_arguments)]
fn draw_footer(
    pdf: &mut Pdf,
    c: &mut PageCanvas,
    fonts: &FontBank,
    spec: &WorksheetSpec,
    slice: &[WorksheetItem],
    start_idx: usize,
    page_idx: usize,
    total_pages: usize,
    left: f32,
    right: f32,
) {
    let usable_w = right - left;
    let brand =
        if total_pages > 1 { format!("gizlet.io  {}/{}", page_idx + 1, total_pages) } else { "gizlet.io".to_string() };

    if spec.answer_key {
        let tear_y = 29.5 * MM;
        c.stroke_color(MID_LINE);
        c.line_width(0.6);
        c.dashed_line(left + 14.0, tear_y, right, tear_y, 3.5, 2.5);
        // Tiny vector scissors icon at the left of the tear line (no missing glyph risk).
        draw_scissors(c, left + 5.5, tear_y);

        let prefix = if spec.chinese { "核对：" } else { "Key: " };
        let entries: Vec<String> =
            slice.iter().enumerate().map(|(k, it)| format!("{}.{}", start_idx + k + 1, it.word.word)).collect();
        let line1_cap = 5;
        let max_key_w = usable_w - 64.0;
        if entries.len() > line1_cap {
            let line1 = format!("{prefix}{}", entries[..line1_cap].join("  "));
            let line2 = entries[line1_cap..].join("  ");
            draw_text_fit(pdf, c, fonts, &line1, left, 22.0 * MM, 8.2, false, MUTED, WHITE, max_key_w, Align::Left);
            draw_text_fit(
                pdf,
                c,
                fonts,
                &line2,
                left + 18.0,
                17.0 * MM,
                8.2,
                false,
                MUTED,
                WHITE,
                max_key_w,
                Align::Left,
            );
        } else {
            let line1 = format!("{prefix}{}", entries.join("  "));
            draw_text_fit(pdf, c, fonts, &line1, left, 21.0 * MM, 8.5, false, MUTED, WHITE, max_key_w, Align::Left);
        }
        c.fill_color(MID_LINE);
        c.text_right_ascii(right, 19.5 * MM, 8.0, true, &brand);
    } else {
        let line_y = 24.0 * MM;
        c.stroke_color(RULE);
        c.line_width(0.5);
        c.line(left, line_y, right, line_y);
        c.fill_color(MID_LINE);
        c.text_ascii(left, 18.5 * MM, 8.0, false, "Portrait A4  210 x 297 mm");
        c.text_right_ascii(right, 18.5 * MM, 8.0, true, &brand);
    }
}

fn draw_scissors(c: &mut PageCanvas, cx: f32, cy: f32) {
    c.stroke_color(MUTED);
    c.line_width(0.65);
    c.stroke_circle(cx - 3.2, cy + 2.0, 1.5);
    c.stroke_circle(cx - 3.2, cy - 2.0, 1.5);
    c.line(cx - 1.8, cy + 1.4, cx + 4.5, cy - 2.0);
    c.line(cx - 1.8, cy - 1.4, cx + 4.5, cy + 2.0);
}

#[derive(Clone, Copy)]
enum Align {
    Left,
    Center,
    Right,
}

/// Draws text using native PDF Helvetica when pure ASCII, or 300 DPI `ab_glyph`
/// rasterized strip when non-ASCII (CJK, pinyin tone marks, `·`, `×`).
/// Falls back safely to ASCII Helvetica when `fonts` has no outline font.
#[allow(clippy::too_many_arguments)]
fn draw_text_fit(
    pdf: &mut Pdf,
    c: &mut PageCanvas,
    fonts: &FontBank,
    text: &str,
    anchor_x: f32,
    baseline_y: f32,
    pt_size: f32,
    bold: bool,
    fg: (u8, u8, u8),
    bg: (u8, u8, u8),
    max_width: f32,
    align: Align,
) {
    if text.is_empty() {
        return;
    }

    // Pure ASCII uses crisp native PDF Helvetica (infinite sharpness, tiny PDF size).
    if text.is_ascii() {
        let size = fit_ascii_pt(text, pt_size, 6.5, max_width);
        c.fill_color(fg);
        match align {
            Align::Left => c.text_ascii(anchor_x, baseline_y, size, bold, text),
            Align::Center => c.text_center_ascii(anchor_x, baseline_y, size, bold, text),
            Align::Right => c.text_right_ascii(anchor_x, baseline_y, size, bold, text),
        }
        return;
    }

    // Non-ASCII text: rasterize at 300 DPI with `ab_glyph` when a font is available.
    if fonts.has_outline_font() {
        if let Some(strip) = rasterize_text(fonts, text, pt_size, bold, fg, bg) {
            let scale_fit = if strip.w_pt > max_width && strip.w_pt > 0.0 { max_width / strip.w_pt } else { 1.0 };
            let draw_w = strip.w_pt * scale_fit;
            let draw_h = strip.h_pt * scale_fit;
            let x = match align {
                Align::Left => anchor_x,
                Align::Center => anchor_x - draw_w / 2.0,
                Align::Right => anchor_x - draw_w,
            };
            let y = baseline_y - strip.below_baseline_pt * scale_fit;
            let img = match strip.pixels {
                StripPixels::Gray(g) => pdf.add_gray_image(strip.w_px, strip.h_px, &g),
                StripPixels::Rgb(rgb) => pdf.add_rgb_image(strip.w_px, strip.h_px, &rgb),
            };
            c.image(img, x, y, draw_w, draw_h);
            return;
        }
    }

    // Last-resort fallback when no system/runtime font exists: ASCII-safe Helvetica.
    let ascii = ascii_fallback(text);
    let size = fit_ascii_pt(&ascii, pt_size, 6.5, max_width);
    c.fill_color(fg);
    match align {
        Align::Left => c.text_ascii(anchor_x, baseline_y, size, bold, &ascii),
        Align::Center => c.text_center_ascii(anchor_x, baseline_y, size, bold, &ascii),
        Align::Right => c.text_right_ascii(anchor_x, baseline_y, size, bold, &ascii),
    }
}

fn ascii_fallback(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        match ch {
            ' '..='~' => out.push(ch),
            '·' => out.push('.'),
            '×' => out.push('x'),
            '：' => out.push(':'),
            '（' => out.push('('),
            '）' => out.push(')'),
            '…' => out.push_str("..."),
            '＿' => out.push('_'),
            '—' | '–' => out.push('-'),
            'ā' | 'á' | 'ǎ' | 'à' => out.push('a'),
            'ē' | 'é' | 'ě' | 'è' => out.push('e'),
            'ī' | 'í' | 'ǐ' | 'ì' => out.push('i'),
            'ō' | 'ó' | 'ǒ' | 'ò' => out.push('o'),
            'ū' | 'ú' | 'ǔ' | 'ù' => out.push('u'),
            'ǖ' | 'ǘ' | 'ǚ' | 'ǜ' | 'ü' => out.push('v'),
            _ => out.push('?'),
        }
    }
    out
}

enum StripPixels {
    Gray(Vec<u8>),
    Rgb(Vec<u8>),
}

struct RasterStrip {
    w_px: u32,
    h_px: u32,
    w_pt: f32,
    h_pt: f32,
    below_baseline_pt: f32,
    pixels: StripPixels,
}

fn rasterize_text(
    fonts: &FontBank,
    text: &str,
    pt_size: f32,
    bold: bool,
    fg: (u8, u8, u8),
    bg: (u8, u8, u8),
) -> Option<RasterStrip> {
    const DPI: f32 = 300.0;
    let px_per_pt = DPI / 72.0;
    let scale = PxScale::from(pt_size * px_per_pt);
    let pad = 2.0f32;

    // First pass: measure horizontal advance and vertical ascent/descent.
    let mut pen_x = pad;
    let mut max_ascent = pt_size * px_per_pt * 0.82;
    let mut min_descent = -pt_size * px_per_pt * 0.24;
    let mut glyphs = Vec::new();

    for ch in text.chars() {
        let Some(font) = fonts.font_for(ch, bold) else { continue };
        let scaled = font.as_scaled(scale);
        max_ascent = max_ascent.max(scaled.ascent());
        min_descent = min_descent.min(scaled.descent());
        let gid = font.glyph_id(ch);
        let adv = scaled.h_advance(gid);
        glyphs.push((font, gid, pen_x));
        pen_x += adv;
    }

    let w_px = (pen_x + pad).ceil().max(1.0) as u32;
    let baseline_y = pad + max_ascent;
    let h_px = (baseline_y - min_descent + pad).ceil().max(1.0) as u32;
    if w_px > 4096 || h_px > 1024 {
        return None;
    }

    let mut cov = vec![0.0f32; (w_px * h_px) as usize];
    for (font, gid, gx) in glyphs {
        let glyph = gid.with_scale_and_position(scale, point(gx, baseline_y));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            let ox = bounds.min.x.floor() as i32;
            let oy = bounds.min.y.floor() as i32;
            outlined.draw(|dx, dy, c| {
                let px = ox + dx as i32;
                let py = oy + dy as i32;
                if px >= 0 && py >= 0 && (px as u32) < w_px && (py as u32) < h_px {
                    let slot = &mut cov[(py as u32 * w_px + px as u32) as usize];
                    *slot = (*slot + c).min(1.0);
                }
            });
        }
    }

    let is_gray = fg.0 == fg.1 && fg.1 == fg.2 && bg.0 == bg.1 && bg.1 == bg.2;
    let pixels = if is_gray {
        let mut buf = Vec::with_capacity(cov.len());
        let (f, b) = (fg.0 as f32, bg.0 as f32);
        for a in cov {
            buf.push((b + (f - b) * a).round().clamp(0.0, 255.0) as u8);
        }
        StripPixels::Gray(buf)
    } else {
        let mut buf = Vec::with_capacity(cov.len() * 3);
        let mix = |f: u8, b: u8, a: f32| (b as f32 + (f as f32 - b as f32) * a).round().clamp(0.0, 255.0) as u8;
        for a in cov {
            buf.push(mix(fg.0, bg.0, a));
            buf.push(mix(fg.1, bg.1, a));
            buf.push(mix(fg.2, bg.2, a));
        }
        StripPixels::Rgb(buf)
    };

    Some(RasterStrip {
        w_px,
        h_px,
        w_pt: w_px as f32 / px_per_pt,
        h_pt: h_px as f32 / px_per_pt,
        below_baseline_pt: (h_px as f32 - baseline_y) / px_per_pt,
        pixels,
    })
}

/// Embeds a word illustration into `pdf`: uses zero-recompression `/DCTDecode`
/// for baseline RGB/Gray JPEG files, and decodes other formats (PNG, progressive
/// JPEG, etc.) via `image` into `/FlateDecode`.
fn embed_picture(pdf: &mut Pdf, path: &Path) -> Option<(PdfImage, u32, u32)> {
    let bytes = std::fs::read(path).ok()?;
    if let Some((w, h, components)) = parse_baseline_jpeg(&bytes) {
        if components == 3 || components == 1 {
            let img = pdf.add_jpeg_image(w, h, components == 1, &bytes);
            return Some((img, w, h));
        }
    }
    let dyn_img = image::load_from_memory(&bytes).ok()?;
    let resized = if dyn_img.width() > 360 || dyn_img.height() > 360 { dyn_img.thumbnail(360, 360) } else { dyn_img };
    let rgba = resized.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for px in rgba.pixels() {
        let a = px[3] as f32 / 255.0;
        let blend = |fg: u8, bg: u8| (bg as f32 * (1.0 - a) + fg as f32 * a).round().clamp(0.0, 255.0) as u8;
        rgb.push(blend(px[0], CREAM_BG.0));
        rgb.push(blend(px[1], CREAM_BG.1));
        rgb.push(blend(px[2], CREAM_BG.2));
    }
    let img = pdf.add_rgb_image(w, h, &rgb);
    Some((img, w, h))
}

/// Parses a JPEG stream to verify it is standard 8-bit baseline DCT (`SOF0`, `0xFFC0`)
/// and returns `(width, height, num_components)`. Rejects progressive (`0xFFC2`) and CMYK.
fn parse_baseline_jpeg(data: &[u8]) -> Option<(u32, u32, u8)> {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return None;
    }
    let mut i = 2;
    while i + 4 <= data.len() {
        while i < data.len() && data[i] != 0xFF {
            i += 1;
        }
        while i < data.len() && data[i] == 0xFF {
            i += 1;
        }
        if i >= data.len() {
            break;
        }
        let marker = data[i];
        i += 1;
        if marker == 0xD9 || marker == 0xDA {
            break;
        }
        if (0xD0..=0xD8).contains(&marker) || marker == 0x01 {
            continue;
        }
        if i + 2 > data.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([data[i], data[i + 1]]) as usize;
        if seg_len < 2 || i + seg_len > data.len() {
            break;
        }
        if marker == 0xC0 {
            if seg_len >= 8 {
                let precision = data[i + 2];
                let h = u16::from_be_bytes([data[i + 3], data[i + 4]]) as u32;
                let w = u16::from_be_bytes([data[i + 5], data[i + 6]]) as u32;
                let comps = data[i + 7];
                if precision == 8 && w > 0 && h > 0 {
                    return Some((w, h, comps));
                }
            }
            return None;
        }
        if marker == 0xC2 {
            // Progressive JPEG: fall back to decoded Flate RGB for maximum IPP printer compatibility.
            return None;
        }
        i += seg_len;
    }
    None
}

// ---------------------------------------------------------------------------
// Minimal pure-Rust PDF 1.4 writer (vector paths, Helvetica, Gray/RGB/JPEG XObjects)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct PdfImage(usize);

struct Pdf {
    objects: Vec<Vec<u8>>,
    pages: Vec<usize>,
    images: Vec<usize>,
}

struct PageCanvas {
    width: f32,
    height: f32,
    ops: String,
}

impl PageCanvas {
    fn new(width: f32, height: f32) -> PageCanvas {
        PageCanvas { width, height, ops: String::new() }
    }

    fn fill_color(&mut self, rgb: (u8, u8, u8)) {
        let _ = writeln!(self.ops, "{} {} {} rg", c(rgb.0), c(rgb.1), c(rgb.2));
    }

    fn stroke_color(&mut self, rgb: (u8, u8, u8)) {
        let _ = writeln!(self.ops, "{} {} {} RG", c(rgb.0), c(rgb.1), c(rgb.2));
    }

    fn line_width(&mut self, width: f32) {
        let _ = writeln!(self.ops, "{} w", n(width));
    }

    fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let _ = writeln!(self.ops, "{} {} {} {} re f", n(x), n(y), n(w), n(h));
    }

    fn stroke_rect(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let _ = writeln!(self.ops, "{} {} {} {} re S", n(x), n(y), n(w), n(h));
    }

    fn dashed_rect(&mut self, x: f32, y: f32, w: f32, h: f32, on: f32, off: f32) {
        let _ = writeln!(self.ops, "q [{} {}] 0 d {} {} {} {} re S Q", n(on), n(off), n(x), n(y), n(w), n(h));
    }

    fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32) {
        let _ = writeln!(self.ops, "{} {} m {} {} l S", n(x1), n(y1), n(x2), n(y2));
    }

    fn dashed_line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, on: f32, off: f32) {
        let _ = writeln!(self.ops, "q [{} {}] 0 d {} {} m {} {} l S Q", n(on), n(off), n(x1), n(y1), n(x2), n(y2));
    }

    fn stroke_circle(&mut self, cx: f32, cy: f32, r: f32) {
        let k = r * 0.552_284_8;
        let _ = writeln!(self.ops, "{} {} m", n(cx + r), n(cy));
        for (x1, y1, x2, y2, x3, y3) in [
            (cx + r, cy + k, cx + k, cy + r, cx, cy + r),
            (cx - k, cy + r, cx - r, cy + k, cx - r, cy),
            (cx - r, cy - k, cx - k, cy - r, cx, cy - r),
            (cx + k, cy - r, cx + r, cy - k, cx + r, cy),
        ] {
            let _ = writeln!(self.ops, "{} {} {} {} {} {} c", n(x1), n(y1), n(x2), n(y2), n(x3), n(y3));
        }
        self.ops.push_str("S\n");
    }

    fn text_ascii(&mut self, x: f32, y: f32, size: f32, bold: bool, text: &str) {
        let font = if bold { "F2" } else { "F1" };
        let _ = writeln!(self.ops, "BT /{font} {} Tf {} {} Td ({}) Tj ET", n(size), n(x), n(y), escape_pdf(text));
    }

    fn text_center_ascii(&mut self, cx: f32, y: f32, size: f32, bold: bool, text: &str) {
        self.text_ascii(cx - ascii_width(text, size, bold) / 2.0, y, size, bold, text);
    }

    fn text_right_ascii(&mut self, right: f32, y: f32, size: f32, bold: bool, text: &str) {
        self.text_ascii(right - ascii_width(text, size, bold), y, size, bold, text);
    }

    fn image(&mut self, image: PdfImage, x: f32, y: f32, w: f32, h: f32) {
        let _ = writeln!(self.ops, "q {} 0 0 {} {} {} cm /Im{} Do Q", n(w), n(h), n(x), n(y), image.0);
    }
}

impl Pdf {
    fn new() -> Pdf {
        let mut pdf = Pdf { objects: vec![Vec::new(); 4], pages: Vec::new(), images: Vec::new() };
        pdf.objects[2] = b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec();
        pdf.objects[3] =
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".to_vec();
        pdf
    }

    fn add_object(&mut self, body: Vec<u8>) -> usize {
        self.objects.push(body);
        self.objects.len()
    }

    fn stream(dictionary: &str, data: &[u8]) -> Vec<u8> {
        let mut body = format!("<< {dictionary} /Length {} >>\nstream\n", data.len()).into_bytes();
        body.extend_from_slice(data);
        body.extend_from_slice(b"\nendstream");
        body
    }

    fn add_rgb_image(&mut self, width: u32, height: u32, rgb: &[u8]) -> PdfImage {
        let dict = format!(
            "/Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode"
        );
        let object = self.add_object(Pdf::stream(&dict, &deflate(rgb)));
        self.images.push(object);
        PdfImage(self.images.len() - 1)
    }

    fn add_gray_image(&mut self, width: u32, height: u32, gray: &[u8]) -> PdfImage {
        let dict = format!(
            "/Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /FlateDecode"
        );
        let object = self.add_object(Pdf::stream(&dict, &deflate(gray)));
        self.images.push(object);
        PdfImage(self.images.len() - 1)
    }

    fn add_jpeg_image(&mut self, width: u32, height: u32, grayscale: bool, jpeg: &[u8]) -> PdfImage {
        let cs = if grayscale { "/DeviceGray" } else { "/DeviceRGB" };
        let dict = format!(
            "/Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace {cs} /BitsPerComponent 8 /Filter /DCTDecode"
        );
        let object = self.add_object(Pdf::stream(&dict, jpeg));
        self.images.push(object);
        PdfImage(self.images.len() - 1)
    }

    fn add_page(&mut self, canvas: PageCanvas) {
        let content = self.add_object(Pdf::stream("/Filter /FlateDecode", &deflate(canvas.ops.as_bytes())));
        let images: String = self.images.iter().enumerate().map(|(i, obj)| format!("/Im{i} {obj} 0 R ")).collect();
        let page = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Contents {content} 0 R /Resources << /Font << /F1 3 0 R /F2 4 0 R >> /XObject << {images}>> >> >>",
            n(canvas.width),
            n(canvas.height)
        );
        let page = self.add_object(page.into_bytes());
        self.pages.push(page);
    }

    fn finish(mut self, title: &str) -> Vec<u8> {
        self.objects[0] = b"<< /Type /Catalog /Pages 2 0 R >>".to_vec();
        let kids: String = self.pages.iter().map(|p| format!("{p} 0 R ")).collect();
        self.objects[1] = format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", self.pages.len()).into_bytes();
        let info = self.add_object(
            format!("<< /Title ({}) /Producer (My Pocket Vocabulary) >>", escape_pdf(&ascii_fallback(title)))
                .into_bytes(),
        );
        let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
        let mut offsets = Vec::with_capacity(self.objects.len());
        for (index, body) in self.objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
            out.extend_from_slice(body);
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", self.objects.len() + 1).as_bytes());
        for offset in offsets {
            out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R /Info {info} 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                self.objects.len() + 1
            )
            .as_bytes(),
        );
        out
    }
}

fn deflate(data: &[u8]) -> Vec<u8> {
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    let _ = enc.write_all(data);
    enc.finish().unwrap_or_default()
}

fn c(v: u8) -> String {
    n(v as f32 / 255.0)
}

fn n(v: f32) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}

fn escape_pdf(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        match ch {
            '(' | ')' | '\\' => {
                out.push('\\');
                out.push(ch);
            }
            ' '..='~' => out.push(ch),
            _ => out.push('?'),
        }
    }
    out
}

const HELVETICA: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556,
    556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833,
    722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556,
    556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334,
    260, 334, 584,
];

fn ascii_width(text: &str, size: f32, bold: bool) -> f32 {
    let sum: f32 = text
        .chars()
        .map(|ch| {
            let i = (ch as u32).saturating_sub(32) as usize;
            HELVETICA.get(i).copied().unwrap_or(556) as f32
        })
        .sum();
    sum * size / 1000.0 * if bold { 1.04 } else { 1.0 }
}

fn fit_ascii_pt(text: &str, base: f32, min: f32, max_w: f32) -> f32 {
    let w = ascii_width(text, base, true);
    if w <= max_w || w <= 0.0 {
        base
    } else {
        (base * max_w / w).max(min)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_jpeg(path: &Path, rgb: [u8; 3]) {
        let mut img = image::RgbImage::new(64, 64);
        for (x, y, px) in img.enumerate_pixels_mut() {
            let border = x < 4 || y < 4 || x >= 60 || y >= 60;
            *px = if border { image::Rgb([220, 210, 195]) } else { image::Rgb(rgb) };
        }
        img.save_with_format(path, image::ImageFormat::Jpeg).unwrap();
    }

    fn verify_pdf_structure(data: &[u8], expected_pages: usize) {
        assert!(data.starts_with(b"%PDF-1.4"));
        assert!(data.ends_with(b"%%EOF\n"));
        let text = String::from_utf8_lossy(data);
        assert!(
            text.contains(&format!("/MediaBox [0 0 {} {}]", n(PAGE_W), n(PAGE_H))),
            "must be Portrait A4 (595.28 x 841.89)"
        );
        assert!(text.contains(&format!("/Count {expected_pages}")));
        // Validate xref offsets point to each object.
        let needle = b"startxref\n";
        let pos = data.windows(needle.len()).rposition(|w| w == needle).unwrap();
        let tail = String::from_utf8(data[pos..].to_vec()).unwrap();
        let startxref: usize = tail.lines().nth(1).unwrap().parse().unwrap();
        let table = String::from_utf8(data[startxref..].to_vec()).unwrap();
        for (idx, line) in table.lines().skip(3).take_while(|l| l.len() >= 18 && l.ends_with("n ")).enumerate() {
            let offset: usize = line[..10].parse().unwrap();
            assert!(data[offset..].starts_with(format!("{} 0 obj", idx + 1).as_bytes()));
        }
    }

    #[test]
    fn builds_portrait_a4_unit_and_mistakes_worksheets_with_direct_jpeg_and_pagination() {
        let dir = std::env::temp_dir().join(format!("wordbook-ws-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let jpg = dir.join("ruler.jpg");
        make_jpeg(&jpg, [80, 140, 230]);

        // 12 English words -> 2 Portrait A4 pages (10 + 2), direct JPEG embedding.
        let words = [
            "ruler", "bag", "pencil", "notebook", "chair", "volcano", "bike", "books", "scissors", "crayon", "rubber",
            "desk",
        ];
        let items: Vec<WorksheetItem> = words
            .iter()
            .enumerate()
            .map(|(i, w)| WorksheetItem {
                word: Word {
                    id: format!("en.{w}"),
                    word: (*w).into(),
                    meaning: "不应该印在英文默写单上的中文".into(),
                    image: if i < 11 { Some(jpg.clone()) } else { None },
                    ..Word::default()
                },
                lapses: if i < 3 { (3 - i) as u32 } else { 0 },
            })
            .collect();

        let unit_spec = WorksheetSpec {
            title: "Super Minds 1 · Unit 1".into(),
            chinese: false,
            template: PrintTemplate::Dictation,
            is_mistakes: false,
            answer_key: true,
            show_mistake_badge: false,
            items: items.clone(),
        };
        let unit_pdf = build_pdf(&unit_spec);
        verify_pdf_structure(&unit_pdf, 2);
        let raw = String::from_utf8_lossy(&unit_pdf);
        assert!(raw.contains("/Filter /DCTDecode"), "JPEG should be embedded directly without recompression");

        // Mistakes worksheet with miss badges.
        let mistakes_spec = WorksheetSpec {
            title: "Mistakes · English".into(),
            chinese: false,
            template: PrintTemplate::Dictation,
            is_mistakes: true,
            answer_key: true,
            show_mistake_badge: true,
            items: items[..6].to_vec(),
        };
        let mistakes_pdf = build_pdf(&mistakes_spec);
        verify_pdf_structure(&mistakes_pdf, 1);

        // Tracing worksheet.
        let trace_spec = WorksheetSpec {
            title: "Super Minds 1 · Tracing".into(),
            chinese: false,
            template: PrintTemplate::Trace,
            is_mistakes: false,
            answer_key: false,
            show_mistake_badge: false,
            items: items[..8].to_vec(),
        };
        let trace_pdf = build_pdf(&trace_spec);
        verify_pdf_structure(&trace_pdf, 1);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn handles_chinese_pinyin_meaning_fallback_dictation_filter_and_zero_font_mode() {
        let zh_words = vec![
            Word {
                id: "zh.日".into(),
                word: "日".into(),
                meaning: "太阳、日光".into(),
                pinyin: Some("rì".into()),
                dictation: true,
                ..Word::default()
            },
            Word {
                id: "zh.山".into(),
                word: "山".into(),
                meaning: "高山、山峰".into(),
                pinyin: None,
                dictation: false,
                ..Word::default()
            },
        ];
        // Blanked meaning never leaks the target character.
        assert_eq!(blank_han("高山、山峰", "山"), "高＿、＿峰");

        // Dictation filter returns only dictation=true words when present.
        let (filtered, has_dict) = chinese_dictation_words(&zh_words);
        assert!(has_dict && filtered.len() == 1 && filtered[0].word == "日");

        // When no entry has dictation=true (pure literacy lesson), falls back to all words.
        let literacy: Vec<Word> = zh_words.iter().map(|w| Word { dictation: false, ..w.clone() }).collect();
        let (fallback, has_dict) = chinese_dictation_words(&literacy);
        assert!(!has_dict && fallback.len() == 2);

        let zh_spec = WorksheetSpec {
            title: "统编语文 一年级上册 · 识字 1".into(),
            chinese: true,
            template: PrintTemplate::Dictation,
            is_mistakes: false,
            answer_key: true,
            show_mistake_badge: false,
            items: zh_words.into_iter().map(|word| WorksheetItem { word, lapses: 0 }).collect(),
        };
        // Works both with default font discovery and with ZERO fonts installed (Helvetica fallback).
        verify_pdf_structure(&build_pdf(&zh_spec), 1);
        verify_pdf_structure(&build_pdf_with_fonts(&zh_spec, &FontBank::none()), 1);
    }
}
