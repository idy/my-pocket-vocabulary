//! 5-box Leitner spaced-repetition engine, the four word levels and the
//! Mistakes Book rules derived from it, and a cached sense-ID index over
//! downloaded lessons.
//!
//! All memory state is replayed deterministically from `history.jsonl` (`s == "spell"`),
//! so earlier saves work seamlessly without migrations.

use crate::i18n::{lang, Lang};
use crate::lesson::{self, Word};
use crate::practice::is_han;
use crate::progress::{Progress, Record, SPELL};
use crate::tree::{self, unit_name, Node};
use std::collections::HashMap;
use std::path::PathBuf;

/// Review intervals in local calendar days for boxes 0..=5.
pub const INTERVALS: [i64; 6] = [0, 1, 2, 4, 7, 15];

/// The one level a word is at; every progress number in the app counts these.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Level {
    /// Never spelled right: not practised, or only missed on the day it was first spelled.
    New,
    /// Spelled right and coming back at growing intervals (box 1–3, not a mistake).
    Learning,
    /// Missed on a later day and not yet spelled right on two days (`lapses > 0 && box < 2`).
    Mistake,
    /// Right after 1, 2 and 4 days: box 4 or 5.
    Mastered,
}

impl Level {
    /// All levels in the order the app shows them: mastered, learning, mistakes, new.
    pub const SHOWN: [Level; 4] = [Level::Mastered, Level::Learning, Level::Mistake, Level::New];
}

/// How many words are at each level.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LevelCounts {
    pub new: usize,
    pub learning: usize,
    pub mistake: usize,
    pub mastered: usize,
}

impl LevelCounts {
    /// The levels of `ids` in `progress`.
    pub fn of<'a>(progress: &Progress, ids: impl IntoIterator<Item = &'a str>) -> LevelCounts {
        let mut counts = LevelCounts::default();
        for id in ids {
            counts.add(progress.level(id));
        }
        counts
    }

    pub fn add(&mut self, level: Level) {
        *self.get_mut(level) += 1;
    }

    pub fn get(&self, level: Level) -> usize {
        match level {
            Level::New => self.new,
            Level::Learning => self.learning,
            Level::Mistake => self.mistake,
            Level::Mastered => self.mastered,
        }
    }

    fn get_mut(&mut self, level: Level) -> &mut usize {
        match level {
            Level::New => &mut self.new,
            Level::Learning => &mut self.learning,
            Level::Mistake => &mut self.mistake,
            Level::Mastered => &mut self.mastered,
        }
    }

    pub fn total(&self) -> usize {
        self.new + self.learning + self.mistake + self.mastered
    }
}

/// Spaced-repetition state of one sense ID, replayed from spelling history.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemoryState {
    /// Leitner box `0..=5`. Box 0 means lapsed and needs same-day recovery.
    pub box_idx: u8,
    /// Local calendar day when the word last gained a box.
    pub last_gain_day: Option<i64>,
    /// Local calendar day when this word is next due for review.
    pub due_day: i64,
    /// Total number of lapses (`again` / wrong / hinted) after the word's first day.
    pub lapses: u32,
    /// Most recent local calendar day of a lapse.
    pub last_lapse_day: Option<i64>,
    /// Most recent local calendar day of any spelling record.
    pub last_seen_day: i64,
    /// Total number of spelling records replayed.
    pub attempts: u32,
    /// Local calendar day of the word's first spelling record. A miss on this
    /// day sends the word back to box 0 without counting as a lapse.
    pub first_day: Option<i64>,
}

impl MemoryState {
    /// Applies one history record (ignoring non-`spell` or ungraded records).
    pub fn apply(&mut self, r: &Record) {
        if r.s != SPELL {
            return;
        }
        let Some(right) = r.right() else { return };
        let first_day = *self.first_day.get_or_insert(r.d);
        if right {
            if self.attempts == 0 || self.box_idx == 0 {
                // First record or recovery from box 0 moves into observation box 1 on the same day.
                self.box_idx = 1;
                self.last_gain_day = Some(r.d);
                self.due_day = r.d + INTERVALS[1];
            } else if self.last_gain_day.is_none_or(|d| r.d > d) {
                // Box >= 1 promotes only on a strictly newer local calendar day.
                self.box_idx = (self.box_idx + 1).min(5);
                self.last_gain_day = Some(r.d);
                self.due_day = r.d + INTERVALS[self.box_idx as usize];
            }
        } else {
            self.box_idx = 0;
            self.due_day = r.d;
            // A miss on the day a word is first spelled is part of learning it, not a mistake.
            if r.d != first_day {
                self.lapses = self.lapses.saturating_add(1);
                self.last_lapse_day = Some(r.d);
            }
        }
        self.attempts = self.attempts.saturating_add(1);
        self.last_seen_day = r.d;
    }

    /// The word's level: mastered from box 4, else a mistake, else new in box 0, else learning.
    pub fn level(&self) -> Level {
        if self.is_mastered() {
            Level::Mastered
        } else if self.is_mistake() {
            Level::Mistake
        } else if self.box_idx == 0 {
            Level::New
        } else {
            Level::Learning
        }
    }

    /// Active in the Mistakes Book: has lapsed before and not yet cleared across 2 days (`box < 2`).
    pub fn is_mistake(&self) -> bool {
        self.lapses > 0 && self.box_idx < 2
    }

    /// Due for review on `today`.
    pub fn is_due(&self, today: i64) -> bool {
        self.attempts > 0 && today >= self.due_day
    }

    /// Solidly memorized: in box 4 or 5.
    pub fn is_mastered(&self) -> bool {
        self.attempts > 0 && self.box_idx >= 4
    }

    /// How many more days of clean spelling are needed to clear the Mistakes Book (0..=2).
    pub fn days_to_clear_mistake(&self) -> u8 {
        if !self.is_mistake() {
            0
        } else {
            2u8.saturating_sub(self.box_idx)
        }
    }
}

/// Priority sort key for the Mistakes Book: higher lapses first, then more recent lapse,
/// then box 0 before box 1, then sense ID.
pub fn mistake_sort_key<'a>(
    id: &'a str,
    st: &MemoryState,
) -> (std::cmp::Reverse<u32>, std::cmp::Reverse<i64>, u8, &'a str) {
    (std::cmp::Reverse(st.lapses), std::cmp::Reverse(st.last_lapse_day.unwrap_or(i64::MIN)), st.box_idx, id)
}

/// Priority sort key for due reviews: lowest box first (urgent lapses first),
/// then most overdue, then higher lapses, then sense ID.
pub fn due_sort_key<'a>(id: &'a str, st: &MemoryState) -> (u8, i64, std::cmp::Reverse<u32>, &'a str) {
    (st.box_idx, st.due_day, std::cmp::Reverse(st.lapses), id)
}

/// One downloaded word in the local library, indexed by its sense ID.
#[derive(Clone, Debug)]
pub struct IndexedWord {
    pub word: Word,
    pub lesson_id: String,
    /// Top-level language folder path in the tree (e.g. `"en"`, `"zh"`).
    pub lang_path: String,
    pub lang_title: String,
    pub chinese: bool,
    pub book_path: String,
    pub book_title: String,
    pub unit_path: String,
    pub unit_label: String,
    pub unit_dir: PathBuf,
}

impl IndexedWord {
    /// Short human label combining book and unit, e.g. `"Super Minds Level 1 · Unit 1"`.
    pub fn unit_caption(&self) -> String {
        if self.unit_label.is_empty() {
            self.book_title.clone()
        } else {
            format!("{} · {}", self.book_title, self.unit_label)
        }
    }
}

/// A strictly single-language scope for Review and Mistakes filtering via `L/R`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterScope {
    pub lang_path: String,
    pub lang_title: String,
    pub chinese: bool,
    /// `None` means all downloaded textbooks of this language; `Some(book_path)` filters to one book.
    pub book_path: Option<String>,
    pub book_title: Option<String>,
}

impl FilterScope {
    pub fn matches(&self, item: &IndexedWord) -> bool {
        if item.lang_path != self.lang_path || item.chinese != self.chinese {
            return false;
        }
        match &self.book_path {
            Some(bp) => item.book_path == *bp,
            None => true,
        }
    }

    pub fn label(&self) -> String {
        match &self.book_title {
            Some(book) => format!("{} · {}", self.lang_title, book),
            None => {
                let all = match lang() {
                    Lang::Zh => "全部教材",
                    Lang::En => "All books",
                };
                format!("{} · {all}", self.lang_title)
            }
        }
    }
}

/// Cached index of all currently downloaded units on disk, rebuilt only on
/// startup, download completion, or library-folder change.
#[derive(Clone, Debug, Default)]
pub struct SenseIndex {
    by_id: HashMap<String, IndexedWord>,
    /// Sense IDs belonging to each downloaded unit (`"<book_path>/<unit_dir>"`).
    by_unit: HashMap<String, Vec<String>>,
    /// Order of languages as they appear in the tree.
    lang_order: Vec<String>,
    /// Order of books as they appear in the tree.
    book_order: Vec<String>,
    /// Han character pools per book path, for Chinese spelling decoys.
    han_by_book: HashMap<String, Vec<char>>,
    /// Combined Han character pool across all downloaded Chinese lessons.
    all_han: Vec<char>,
}

impl SenseIndex {
    pub fn build(tree: &[Node]) -> SenseIndex {
        let mut idx = SenseIndex::default();
        for lang_node in tree {
            let lang_path = lang_node.path.clone();
            let lang_title = lang_node.title();
            idx.lang_order.push(lang_path.clone());
            for book in lang_node.books() {
                let parent = book.path.rsplit_once('/').and_then(|(p, _)| tree::find(tree, p)).map(Node::title);
                let book_title = parent.map(|p| format!("{p} {}", book.title())).unwrap_or_else(|| book.title());
                idx.book_order.push(book.path.clone());
                for (episode, unit_dir) in book.units() {
                    if !unit_dir.join(lesson::FILE).is_file() {
                        continue;
                    }
                    let Ok(lesson) = lesson::load(&unit_dir) else { continue };
                    let chinese = lesson.chinese();
                    let unit_path = format!("{}/{}", book.path, episode.dir);
                    let unit_label = unit_name(episode).to_string();
                    if chinese {
                        let pool = idx.han_by_book.entry(book.path.clone()).or_default();
                        for w in &lesson.words {
                            for ch in w.word.chars().filter(|c| is_han(*c)) {
                                if !pool.contains(&ch) {
                                    pool.push(ch);
                                }
                                if !idx.all_han.contains(&ch) {
                                    idx.all_han.push(ch);
                                }
                            }
                        }
                    }
                    let mut unit_ids = Vec::with_capacity(lesson.words.len());
                    for word in lesson.words {
                        unit_ids.push(word.id.clone());
                        idx.by_id.entry(word.id.clone()).or_insert_with(|| IndexedWord {
                            word,
                            lesson_id: lesson.id.clone(),
                            lang_path: lang_path.clone(),
                            lang_title: lang_title.clone(),
                            chinese,
                            book_path: book.path.clone(),
                            book_title: book_title.clone(),
                            unit_path: unit_path.clone(),
                            unit_label: unit_label.clone(),
                            unit_dir: unit_dir.clone(),
                        });
                    }
                    idx.by_unit.insert(unit_path, unit_ids);
                }
            }
        }
        idx
    }

    pub fn get(&self, id: &str) -> Option<&IndexedWord> {
        self.by_id.get(id)
    }

    /// Sense IDs in a downloaded unit (`"<book_path>/<unit_dir>"`), avoiding
    /// re-reading `lesson.json` from disk on the UI thread.
    pub fn unit_senses(&self, unit_path: &str) -> &[String] {
        self.by_unit.get(unit_path).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    /// Han decoy pool for a given book (falling back to all downloaded Han characters).
    pub fn han_pool(&self, book_path: Option<&str>) -> &[char] {
        if let Some(bp) = book_path {
            if let Some(pool) = self.han_by_book.get(bp) {
                if pool.len() >= 12 {
                    return pool;
                }
            }
        }
        &self.all_han
    }

    /// Due words currently downloaded on disk, sorted by due priority.
    /// Records pointing to missing / not-downloaded units are silently skipped.
    pub fn due_entries(&self, progress: &Progress, today: i64) -> Vec<(&IndexedWord, MemoryState)> {
        progress
            .due_ids(today)
            .into_iter()
            .filter_map(|id| {
                let item = self.by_id.get(&id)?;
                let st = progress.memory_state(&id)?;
                Some((item, st))
            })
            .collect()
    }

    /// Mistake words currently downloaded on disk, sorted by lapses descending + most recent lapse.
    /// Records pointing to missing / not-downloaded units are silently skipped.
    pub fn mistake_entries(&self, progress: &Progress) -> Vec<(&IndexedWord, MemoryState)> {
        progress
            .mistake_ids()
            .into_iter()
            .filter_map(|id| {
                let item = self.by_id.get(&id)?;
                let st = progress.memory_state(&id)?;
                Some((item, st))
            })
            .collect()
    }

    pub fn due_count(&self, progress: &Progress, today: i64) -> usize {
        progress.due_ids(today).iter().filter(|id| self.by_id.contains_key(id.as_str())).count()
    }

    pub fn mistake_count(&self, progress: &Progress) -> usize {
        progress.mistake_ids().iter().filter(|id| self.by_id.contains_key(id.as_str())).count()
    }

    /// How many downloaded words fall due exactly on `day` (`due_day == day`).
    pub fn due_on(&self, progress: &Progress, day: i64) -> usize {
        progress
            .memory()
            .filter(|(id, st)| st.attempts > 0 && st.due_day == day && self.by_id.contains_key(id.as_str()))
            .count()
    }

    /// Builds language-grouped `L/R` filter scopes for a list of entries.
    /// Each scope is strictly single-language so English and Chinese keyboards never mix.
    pub fn scopes_for(&self, entries: &[(&IndexedWord, MemoryState)]) -> Vec<FilterScope> {
        let mut scopes = Vec::new();
        // Order languages by tree order, then any remaining in deterministic order.
        let mut langs: Vec<(String, String, bool)> = Vec::new();
        for lp in &self.lang_order {
            if let Some((item, _)) = entries.iter().find(|(it, _)| it.lang_path == *lp) {
                langs.push((item.lang_path.clone(), item.lang_title.clone(), item.chinese));
            }
        }
        for (item, _) in entries {
            if !langs.iter().any(|(lp, _, _)| lp == &item.lang_path) {
                langs.push((item.lang_path.clone(), item.lang_title.clone(), item.chinese));
            }
        }

        for (lang_path, lang_title, chinese) in langs {
            let mut books: Vec<(String, String)> = Vec::new();
            for bp in &self.book_order {
                if let Some((item, _)) = entries.iter().find(|(it, _)| it.lang_path == lang_path && it.book_path == *bp)
                {
                    books.push((item.book_path.clone(), item.book_title.clone()));
                }
            }
            for (item, _) in entries {
                if item.lang_path == lang_path && !books.iter().any(|(bp, _)| bp == &item.book_path) {
                    books.push((item.book_path.clone(), item.book_title.clone()));
                }
            }
            // Always offer the language-wide "All books" scope first.
            scopes.push(FilterScope {
                lang_path: lang_path.clone(),
                lang_title: lang_title.clone(),
                chinese,
                book_path: None,
                book_title: None,
            });
            // When a language has multiple books with entries, also offer per-book scopes.
            if books.len() > 1 {
                for (bp, bt) in books {
                    scopes.push(FilterScope {
                        lang_path: lang_path.clone(),
                        lang_title: lang_title.clone(),
                        chinese,
                        book_path: Some(bp),
                        book_title: Some(bt),
                    });
                }
            }
        }
        scopes
    }

    /// Picks the initial scope matching `current_unit`'s language (if present), else index 0.
    pub fn initial_scope(scopes: &[FilterScope], current_unit: Option<&str>) -> usize {
        if let Some(unit) = current_unit {
            if let Some(lang_path) = unit.split('/').next() {
                if let Some(pos) = scopes.iter().position(|s| s.lang_path == lang_path && s.book_path.is_none()) {
                    return pos;
                }
            }
        }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(d: i64, id: &str, right: bool) -> Record {
        Record {
            t: d * 86_400,
            d,
            id: id.into(),
            l: "sm1/u01".into(),
            s: SPELL.into(),
            g: Some(if right { "good" } else { "again" }.into()),
            ok: None,
            m: "practice".into(),
        }
    }

    fn replay(steps: &[(i64, bool)]) -> MemoryState {
        let mut st = MemoryState::default();
        for &(d, right) in steps {
            st.apply(&rec(d, "en.word", right));
        }
        st
    }

    #[test]
    fn replays_leitner_boxes_with_same_day_guard_and_box0_recovery() {
        // Case A: First time right -> box 1 (+1d); same-day repeat does not jump box.
        let mut st = MemoryState::default();
        assert_eq!(st.level(), Level::New);
        st.apply(&rec(10, "en.ruler", true));
        assert_eq!((st.box_idx, st.due_day, st.lapses, st.first_day), (1, 11, 0, Some(10)));
        assert!(!st.is_due(10));
        assert!(st.is_due(11));
        assert!(!st.is_mistake());
        assert_eq!(st.level(), Level::Learning);

        // Same-day repeat must NOT advance box 1 -> box 2.
        st.apply(&rec(10, "en.ruler", true));
        assert_eq!((st.box_idx, st.due_day), (1, 11));

        // Next day promotes box 1 -> box 2 (+2d), then box 3 (+4d), box 4 (+7d, mastered), box 5 (+15d).
        st.apply(&rec(11, "en.ruler", true));
        assert_eq!((st.box_idx, st.due_day), (2, 13));
        st.apply(&rec(13, "en.ruler", true));
        assert_eq!((st.box_idx, st.due_day), (3, 17));
        assert!(!st.is_mastered());
        st.apply(&rec(17, "en.ruler", true));
        assert_eq!((st.box_idx, st.due_day), (4, 24));
        assert!(st.is_mastered());
        assert_eq!(st.level(), Level::Mastered);
        assert!(st.is_due(24), "a mastered word still falls due");
        assert_eq!(st.level(), Level::Mastered, "and stays mastered while due");
        st.apply(&rec(24, "en.ruler", true));
        assert_eq!((st.box_idx, st.due_day), (5, 39));
        // Capped at box 5.
        st.apply(&rec(40, "en.ruler", true));
        assert_eq!((st.box_idx, st.due_day), (5, 55));
        assert_eq!(st.first_day, Some(10), "the first day never moves");
    }

    #[test]
    fn a_miss_on_the_first_day_is_not_a_mistake() {
        // First-ever attempt is wrong: back to box 0, due today, still new, not in the Mistakes Book.
        let st = replay(&[(10, false)]);
        assert_eq!((st.box_idx, st.due_day, st.lapses, st.last_lapse_day), (0, 10, 0, None));
        assert!(st.is_due(10));
        assert!(!st.is_mistake());
        assert_eq!(st.level(), Level::New);

        // Recovered the same day: box 1, due tomorrow, learning.
        let st = replay(&[(10, false), (10, true)]);
        assert_eq!((st.box_idx, st.due_day, st.lapses), (1, 11, 0));
        assert_eq!(st.level(), Level::Learning);

        // Right then wrong on the first day is still no lapse.
        let st = replay(&[(10, true), (10, false)]);
        assert_eq!((st.box_idx, st.due_day, st.lapses), (0, 10, 0));
        assert_eq!(st.level(), Level::New);

        // Missed again on a later day: now a mistake with one lapse.
        let st = replay(&[(10, false), (11, false)]);
        assert_eq!((st.box_idx, st.lapses, st.last_lapse_day), (0, 1, Some(11)));
        assert!(st.is_mistake());
        assert_eq!(st.level(), Level::Mistake);
        assert_eq!(st.days_to_clear_mistake(), 2);

        // Spelled right first, forgotten the next day: a mistake.
        let st = replay(&[(10, true), (11, false)]);
        assert_eq!((st.box_idx, st.due_day, st.lapses), (0, 11, 1));
        assert_eq!(st.level(), Level::Mistake);
    }

    #[test]
    fn a_mistake_clears_after_right_on_two_days() {
        let mut s1 = replay(&[(9, true), (10, false)]);
        assert_eq!((s1.box_idx, s1.due_day, s1.lapses), (0, 10, 1));
        assert!(s1.is_mistake());
        assert!(s1.is_due(10));
        assert_eq!(s1.days_to_clear_mistake(), 2);

        // Same-day recovery from box 0 returns to observation box 1 (still in Mistakes!).
        s1.apply(&rec(10, "en.notebook", true));
        assert_eq!((s1.box_idx, s1.due_day, s1.lapses), (1, 11, 1));
        assert!(s1.is_mistake(), "must stay in mistakes after same-day recovery");
        assert_eq!(s1.days_to_clear_mistake(), 1);
        assert_eq!(s1.level(), Level::Mistake);

        // Another same-day correct does NOT clear mistakes.
        s1.apply(&rec(10, "en.notebook", true));
        assert_eq!(s1.box_idx, 1);
        assert!(s1.is_mistake());

        // Next day clean spell promotes box 1 -> box 2 and clears Mistakes Book!
        s1.apply(&rec(11, "en.notebook", true));
        assert_eq!((s1.box_idx, s1.due_day), (2, 13));
        assert!(!s1.is_mistake(), "two-day streak clears mistake");
        assert_eq!(s1.days_to_clear_mistake(), 0);
        assert_eq!(s1.level(), Level::Learning);
        assert_eq!(s1.lapses, 1, "lapses are kept for the record");
    }

    #[test]
    fn levels_count_words() {
        let save = std::env::temp_dir().join(format!("wordbook-levels-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&save);
        let mut prog = Progress::open(&save).unwrap();
        for (d, id, right) in [
            (1, "a", true),
            (2, "a", true),
            (4, "a", true),
            (8, "a", true), // mastered
            (8, "b", true), // learning
            (7, "c", true),
            (8, "c", false), // mistake
            (8, "d", false), // new: only missed on its first day
        ] {
            prog.record_practice(id, "u", right, d * 86_400, d).unwrap();
        }
        let counts = LevelCounts::of(&prog, ["a", "b", "c", "d", "e"]);
        assert_eq!(counts, LevelCounts { new: 2, learning: 1, mistake: 1, mastered: 1 });
        assert_eq!(counts.total(), 5);
        assert_eq!(Level::SHOWN.iter().map(|l| counts.get(*l)).sum::<usize>(), 5);
        let _ = std::fs::remove_dir_all(save);
    }

    #[test]
    fn skips_non_spell_records_and_sorts_mistakes_and_due_deterministically() {
        let mut st = MemoryState::default();
        st.apply(&Record {
            t: 1,
            d: 1,
            id: "en.pig".into(),
            l: "u01".into(),
            s: "meaning".into(),
            g: Some("again".into()),
            ok: None,
            m: "".into(),
        });
        assert_eq!(st.attempts, 0);
        assert_eq!(st.first_day, None);
        assert!(!st.is_due(1));
        assert!(!st.is_mistake());

        let a = replay(&[(9, true), (10, false), (11, false)]);
        let b = replay(&[(11, true), (12, false)]);
        assert!(mistake_sort_key("a", &a) < mistake_sort_key("b", &b), "more lapses come first");

        let c = replay(&[(8, true), (9, false)]);
        assert!(mistake_sort_key("b", &b) < mistake_sort_key("c", &c), "more recent lapse comes first on tie");
    }

    #[test]
    fn builds_sense_index_skips_missing_units_and_isolates_languages() {
        let base = std::env::temp_dir().join(format!("wordbook-index-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("lingo");
        // Write an English book + unit and a Chinese book + unit.
        std::fs::create_dir_all(root.join("en/cambridge/sm/1/u01")).unwrap();
        std::fs::write(
            root.join("en/.pocket-dir.json"),
            r#"{"title":{"en":"English","zh-Hans":"英语"},"language":"en","order":1}"#,
        )
        .unwrap();
        std::fs::write(root.join("en/cambridge/.pocket-dir.json"), r#"{"title":{"en":"Cambridge"},"order":1}"#)
            .unwrap();
        std::fs::write(root.join("en/cambridge/sm/.pocket-dir.json"), r#"{"title":{"en":"Super Minds"},"order":1}"#)
            .unwrap();
        std::fs::write(
            root.join("en/cambridge/sm/1/.pocket-dir.json"),
            r#"{"title":{"en":"Level 1"},"id":"sm1","episodes":[{"dir":"u01","label":"Unit 1","title":"At school","words":2,"files":[]}]}"#,
        ).unwrap();
        crate::lesson::tests::write(
            &root.join("en/cambridge/sm/1/u01"),
            "sm1/u01",
            &[("ruler", "尺子"), ("bag", "书包")],
        );

        std::fs::create_dir_all(root.join("zh/pep/yuwen/1a/u01")).unwrap();
        std::fs::write(
            root.join("zh/.pocket-dir.json"),
            r#"{"title":{"en":"Chinese","zh-Hans":"语文"},"language":"zh-Hans","order":2}"#,
        )
        .unwrap();
        std::fs::write(root.join("zh/pep/.pocket-dir.json"), r#"{"title":{"zh-Hans":"统编"},"order":1}"#).unwrap();
        std::fs::write(root.join("zh/pep/yuwen/.pocket-dir.json"), r#"{"title":{"zh-Hans":"统编语文"},"order":1}"#)
            .unwrap();
        std::fs::write(
            root.join("zh/pep/yuwen/1a/.pocket-dir.json"),
            r#"{"title":{"zh-Hans":"一年级上"},"id":"yw1a","episodes":[{"dir":"u01","label":"识字 1","title":"天地人","words":1,"files":[]}]}"#,
        ).unwrap();
        std::fs::write(
            root.join("zh/pep/yuwen/1a/u01/lesson.json"),
            r#"{"schema_version":1,"id":"yw1a/u01","title":"天地人","target_language":"zh-Hans","prompt_language":"zh-Hans","entries":[{"id":"zh.日.sun","headword":"日","meaning":"太阳"}]}"#,
        ).unwrap();

        let tree = tree::load(&root);
        let idx = SenseIndex::build(&tree);
        assert_eq!(idx.len(), 3);

        let save = base.join("save");
        let mut prog = Progress::open(&save).unwrap();
        for id in ["en.ruler.x", "zh.日.sun", "en.ghost.missing"] {
            prog.record_practice(id, "sm1/u01", true, 90, 9).unwrap();
        }
        prog.record_practice("en.ruler.x", "sm1/u01", false, 100, 10).unwrap();
        prog.record_practice("zh.日.sun", "yw1a/u01", false, 101, 10).unwrap();
        // Record for a word from an un-downloaded / deleted unit: must be skipped silently.
        prog.record_practice("en.ghost.missing", "sm9/u99", false, 102, 10).unwrap();
        prog.record_practice("en.bag.x", "sm1/u01", true, 103, 10).unwrap();
        assert_eq!(idx.due_count(&prog, 10), 2, "the missing unit's word is not counted");
        assert_eq!(idx.due_on(&prog, 10), 2, "missed words are due again the same day");
        assert_eq!(idx.due_on(&prog, 11), 1, "the bag spelled right on its first day comes back tomorrow");
        assert_eq!(idx.due_on(&prog, 12), 0);

        let mistakes = idx.mistake_entries(&prog);
        assert_eq!(mistakes.len(), 2, "missing unit record is skipped");
        let scopes = idx.scopes_for(&mistakes);
        assert_eq!(scopes.len(), 2, "two separate language scopes");
        assert!(!scopes[0].chinese && scopes[1].chinese);
        assert_eq!(SenseIndex::initial_scope(&scopes, Some("zh/pep/yuwen/1a/u01")), 1);
        assert_eq!(SenseIndex::initial_scope(&scopes, Some("en/cambridge/sm/1/u01")), 0);
        // Filtering each scope isolates languages strictly.
        let en_only: Vec<_> = mistakes.iter().filter(|(it, _)| scopes[0].matches(it)).collect();
        let zh_only: Vec<_> = mistakes.iter().filter(|(it, _)| scopes[1].matches(it)).collect();
        assert_eq!(en_only.len(), 1);
        assert_eq!(zh_only.len(), 1);

        let _ = std::fs::remove_dir_all(base);
    }
}
