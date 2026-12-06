//! 5-box Leitner spaced-repetition engine, derived Mistakes Book rules, and
//! a cached sense-ID index over downloaded lessons.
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

/// Spaced-repetition state of one sense ID, replayed from spelling history.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemoryState {
    /// Leitner box `0..=5`. Box 0 means lapsed and needs same-day recovery.
    pub box_idx: u8,
    /// Local calendar day when the word last gained a box.
    pub last_gain_day: Option<i64>,
    /// Local calendar day when this word is next due for review.
    pub due_day: i64,
    /// Total number of lapses (`again` / wrong / hinted).
    pub lapses: u32,
    /// Most recent local calendar day of a lapse.
    pub last_lapse_day: Option<i64>,
    /// Most recent local calendar day of any spelling record.
    pub last_seen_day: i64,
    /// Total number of spelling records replayed.
    pub attempts: u32,
}

impl MemoryState {
    /// Applies one history record (ignoring non-`spell` or ungraded records).
    pub fn apply(&mut self, r: &Record) {
        if r.s != SPELL {
            return;
        }
        let Some(right) = r.right() else { return };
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
            self.lapses = self.lapses.saturating_add(1);
            self.last_lapse_day = Some(r.d);
        }
        self.attempts = self.attempts.saturating_add(1);
        self.last_seen_day = r.d;
    }

    /// Active in the Mistakes Book: has lapsed before and not yet cleared across 2 days (`box < 2`).
    pub fn is_mistake(&self) -> bool {
        self.lapses > 0 && self.box_idx < 2
    }

    /// Due for review on `today`.
    pub fn is_due(&self, today: i64) -> bool {
        self.attempts > 0 && today >= self.due_day
    }

    /// Solidly memorized (`box >= 4` and not yet due).
    pub fn is_mastered(&self, today: i64) -> bool {
        self.attempts > 0 && self.box_idx >= 4 && today < self.due_day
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
                    for word in lesson.words {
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
                }
            }
        }
        idx
    }

    pub fn get(&self, id: &str) -> Option<&IndexedWord> {
        self.by_id.get(id)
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

    #[test]
    fn replays_leitner_boxes_with_same_day_guard_and_box0_recovery() {
        // Case A: First time right -> box 1 (+1d); same-day repeat does not jump box.
        let mut st = MemoryState::default();
        st.apply(&rec(10, "en.ruler", true));
        assert_eq!((st.box_idx, st.due_day, st.lapses), (1, 11, 0));
        assert!(!st.is_due(10));
        assert!(st.is_due(11));
        assert!(!st.is_mistake());

        // Same-day repeat must NOT advance box 1 -> box 2.
        st.apply(&rec(10, "en.ruler", true));
        assert_eq!((st.box_idx, st.due_day), (1, 11));

        // Next day promotes box 1 -> box 2 (+2d), then box 3 (+4d), box 4 (+7d, mastered), box 5 (+15d).
        st.apply(&rec(11, "en.ruler", true));
        assert_eq!((st.box_idx, st.due_day), (2, 13));
        st.apply(&rec(13, "en.ruler", true));
        assert_eq!((st.box_idx, st.due_day), (3, 17));
        st.apply(&rec(17, "en.ruler", true));
        assert_eq!((st.box_idx, st.due_day), (4, 24));
        assert!(st.is_mastered(20));
        assert!(!st.is_mastered(24));
        st.apply(&rec(24, "en.ruler", true));
        assert_eq!((st.box_idx, st.due_day), (5, 39));
        // Capped at box 5.
        st.apply(&rec(40, "en.ruler", true));
        assert_eq!((st.box_idx, st.due_day), (5, 55));
    }

    #[test]
    fn handles_mistakes_entry_same_day_recovery_and_two_day_clearance() {
        // Scenario 1: Right then wrong then right on the SAME day -> recovers to box 1 symmetrically!
        let mut s1 = MemoryState::default();
        s1.apply(&rec(10, "en.notebook", true));
        s1.apply(&rec(10, "en.notebook", false));
        assert_eq!((s1.box_idx, s1.due_day, s1.lapses), (0, 10, 1));
        assert!(s1.is_mistake());
        assert!(s1.is_due(10));
        assert_eq!(s1.days_to_clear_mistake(), 2);

        // Same-day recovery from box 0 returns to observation box 1 (still in Mistakes!).
        s1.apply(&rec(10, "en.notebook", true));
        assert_eq!((s1.box_idx, s1.due_day, s1.lapses), (1, 11, 1));
        assert!(s1.is_mistake(), "must stay in mistakes after same-day recovery");
        assert_eq!(s1.days_to_clear_mistake(), 1);

        // Another same-day correct does NOT clear mistakes.
        s1.apply(&rec(10, "en.notebook", true));
        assert_eq!(s1.box_idx, 1);
        assert!(s1.is_mistake());

        // Next day clean spell promotes box 1 -> box 2 and clears Mistakes Book!
        s1.apply(&rec(11, "en.notebook", true));
        assert_eq!((s1.box_idx, s1.due_day), (2, 13));
        assert!(!s1.is_mistake(), "two-day streak clears mistake");
        assert_eq!(s1.days_to_clear_mistake(), 0);

        // Scenario 2: First-ever attempt is wrong, then recovered same day -> identical box 1 state.
        let mut s2 = MemoryState::default();
        s2.apply(&rec(10, "en.volcano", false));
        assert_eq!((s2.box_idx, s2.lapses), (0, 1));
        assert!(s2.is_mistake());
        s2.apply(&rec(10, "en.volcano", true));
        assert_eq!((s2.box_idx, s2.due_day, s2.lapses), (1, 11, 1));
        assert!(s2.is_mistake());
        s2.apply(&rec(11, "en.volcano", true));
        assert!(!s2.is_mistake());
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
        assert!(!st.is_due(1));
        assert!(!st.is_mistake());

        let mut a = MemoryState::default();
        a.apply(&rec(10, "a", false));
        a.apply(&rec(11, "a", false));
        let mut b = MemoryState::default();
        b.apply(&rec(12, "b", false));
        assert!(mistake_sort_key("a", &a) < mistake_sort_key("b", &b), "more lapses come first");

        let mut c = MemoryState::default();
        c.apply(&rec(9, "c", false));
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
        prog.record_practice("en.ruler.x", "sm1/u01", false, 100, 10).unwrap();
        prog.record_practice("zh.日.sun", "yw1a/u01", false, 101, 10).unwrap();
        // Record for a word from an un-downloaded / deleted unit: must be skipped silently.
        prog.record_practice("en.ghost.missing", "sm9/u99", false, 102, 10).unwrap();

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
