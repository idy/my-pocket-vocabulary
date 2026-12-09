//! What the learner has done, in the save folder, both files appended and
//! never rewritten:
//!
//! - `history.jsonl`: one JSON line per spelling answer, the same records
//!   earlier versions wrote. A Practice or Review today round records each
//!   word once: right when it was spelled without a slip or a hint the first
//!   time it came. `src/memory.rs` replays the records into each word's
//!   Leitner box and level; records of earlier versions (`m: "mistakes"`,
//!   `m: "review"`, ungraded `ok`) replay the same way.
//! - `seen.jsonl`: a line the first time a word's card is shown in Learn.
//!
//! Progress is kept by sense ID, so it survives a new edition of a unit.

use crate::memory::{due_sort_key, mistake_sort_key, Level, MemoryState};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

pub const HISTORY: &str = "history.jsonl";
pub const SEEN: &str = "seen.jsonl";
pub const SPELL: &str = "spell";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// Unix time.
    pub t: i64,
    /// Local day.
    pub d: i64,
    /// The sense ID.
    pub id: String,
    /// The lesson it was asked from.
    #[serde(default)]
    pub l: String,
    /// The skill: `spell` for practice; earlier versions also wrote others.
    pub s: String,
    /// The grade: `again`, `hard`, `good` or `easy`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub g: Option<String>,
    /// Right or not, in records written before grades.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ok: Option<bool>,
    /// The mode it was asked in.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub m: String,
}

impl Record {
    /// Right or wrong, when the record says.
    pub fn right(&self) -> Option<bool> {
        match (self.g.as_deref(), self.ok) {
            (Some("again"), _) => Some(false),
            (Some("hard" | "good" | "easy"), _) => Some(true),
            (None, ok) => ok,
            _ => None,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Seen {
    t: i64,
    id: String,
}

#[derive(Default)]
pub struct Progress {
    history: Option<File>,
    seen_file: Option<File>,
    /// Each sense's replayed 5-box spaced-repetition state.
    memory: HashMap<String, MemoryState>,
    seen: HashSet<String>,
    /// Monotonic revision bumped whenever spelling history or seen records change.
    rev: u64,
}

fn open_append(path: &Path) -> io::Result<(File, String)> {
    let text = std::fs::read(path).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    if !text.is_empty() && !text.ends_with('\n') {
        file.write_all(b"\n")?;
    }
    Ok((file, text))
}

impl Progress {
    /// Reads the files in `save` and opens them for appending.
    pub fn open(save: &Path) -> io::Result<Progress> {
        std::fs::create_dir_all(save)?;
        let mut p = Progress::default();
        let (file, text) = open_append(&save.join(HISTORY))?;
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            match serde_json::from_str::<Record>(line) {
                Ok(r) => p.apply(&r),
                Err(e) => eprintln!("wordbook: skipping a history line: {e}"),
            }
        }
        p.history = Some(file);
        let (file, text) = open_append(&save.join(SEEN))?;
        p.seen.extend(text.lines().filter_map(|l| serde_json::from_str::<Seen>(l).ok()).map(|s| s.id));
        p.seen_file = Some(file);
        Ok(p)
    }

    fn apply(&mut self, r: &Record) {
        if r.s == SPELL && r.right().is_some() {
            self.memory.entry(r.id.clone()).or_default().apply(r);
            self.rev = self.rev.wrapping_add(1);
        }
    }

    /// Monotonic revision that increments whenever history or seen state changes.
    pub fn rev(&self) -> u64 {
        self.rev
    }

    pub fn seen(&self, id: &str) -> bool {
        self.seen.contains(id)
    }

    pub fn memory_state(&self, id: &str) -> Option<MemoryState> {
        self.memory.get(id).copied()
    }

    /// Every spelled sense and its state, in no particular order.
    pub fn memory(&self) -> impl Iterator<Item = (&String, &MemoryState)> {
        self.memory.iter()
    }

    /// The word's level; new when it has never been spelled.
    pub fn level(&self, id: &str) -> Level {
        self.memory.get(id).map_or(Level::New, MemoryState::level)
    }

    /// How many spelled words are mastered (box 4 or 5), downloaded or not.
    pub fn mastered_count(&self) -> usize {
        self.memory.values().filter(|st| st.is_mastered()).count()
    }

    /// Whether any word has a spelling record.
    pub fn has_history(&self) -> bool {
        self.memory.values().any(|st| st.attempts > 0)
    }

    /// Whether any word has ever been a mistake (`lapses > 0`).
    pub fn ever_mistaken(&self) -> bool {
        self.memory.values().any(|st| st.lapses > 0)
    }

    pub fn is_due(&self, id: &str, today: i64) -> bool {
        self.memory.get(id).is_some_and(|st| st.is_due(today))
    }

    pub fn is_mistake(&self, id: &str) -> bool {
        self.memory.get(id).is_some_and(MemoryState::is_mistake)
    }

    pub fn is_mastered(&self, id: &str) -> bool {
        self.memory.get(id).is_some_and(MemoryState::is_mastered)
    }

    /// Sense IDs due for spaced review on `today`, sorted by priority.
    pub fn due_ids(&self, today: i64) -> Vec<String> {
        let mut items: Vec<(&String, &MemoryState)> = self.memory.iter().filter(|(_, st)| st.is_due(today)).collect();
        items.sort_by_key(|(id, st)| due_sort_key(id.as_str(), st));
        items.into_iter().map(|(id, _)| id.clone()).collect()
    }

    /// Sense IDs active in the Mistakes Book, sorted by lapses descending + recent lapse.
    pub fn mistake_ids(&self) -> Vec<String> {
        let mut items: Vec<(&String, &MemoryState)> = self.memory.iter().filter(|(_, st)| st.is_mistake()).collect();
        items.sort_by_key(|(id, st)| mistake_sort_key(id.as_str(), st));
        items.into_iter().map(|(id, _)| id.clone()).collect()
    }

    /// Appends one spelling record with the given mode (`practice` or `review`).
    pub fn record_mode(
        &mut self,
        id: &str,
        lesson: &str,
        mode: &str,
        right: bool,
        now: i64,
        day: i64,
    ) -> io::Result<()> {
        let r = Record {
            t: now,
            d: day,
            id: id.to_string(),
            l: lesson.to_string(),
            s: SPELL.into(),
            g: Some(if right { "good" } else { "again" }.into()),
            ok: None,
            m: mode.into(),
        };
        if let Some(f) = self.history.as_mut() {
            writeln!(f, "{}", serde_json::to_string(&r).map_err(io::Error::other)?)?;
            f.flush()?;
        }
        self.apply(&r);
        Ok(())
    }

    /// Records a word of a practice round.
    pub fn record_practice(&mut self, id: &str, lesson: &str, right: bool, now: i64, day: i64) -> io::Result<()> {
        self.record_mode(id, lesson, "practice", right, now, day)
    }

    /// Records a word of a Review today round.
    pub fn record_review(&mut self, id: &str, lesson: &str, right: bool, now: i64, day: i64) -> io::Result<()> {
        self.record_mode(id, lesson, "review", right, now, day)
    }

    /// Notes that a word's card was shown.
    pub fn mark_seen(&mut self, id: &str, now: i64) -> io::Result<()> {
        if !self.seen.insert(id.to_string()) {
            return Ok(());
        }
        self.rev = self.rev.wrapping_add(1);
        if let Some(f) = self.seen_file.as_mut() {
            writeln!(f, "{}", serde_json::to_string(&Seen { t: now, id: id.to_string() }).map_err(io::Error::other)?)?;
            f.flush()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_and_reads_back_progress_with_old_records() {
        let save = std::env::temp_dir().join(format!("wordbook-progress-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&save);
        std::fs::create_dir_all(&save).unwrap();
        // Lines earlier versions wrote, the last without its newline.
        std::fs::write(
            save.join(HISTORY),
            "{\"t\":1,\"d\":1,\"id\":\"en.duck\",\"l\":\"pep/u04\",\"s\":\"spell\",\"g\":\"good\",\"m\":\"mixed\"}\n\
             {\"t\":2,\"d\":1,\"id\":\"en.pig\",\"s\":\"meaning\",\"ok\":true}\n\
             not json\n\
             {\"t\":3,\"d\":1,\"id\":\"en.cat\",\"s\":\"spell\",\"ok\":false}",
        )
        .unwrap();
        let mut p = Progress::open(&save).unwrap();
        assert_eq!(p.level("en.duck"), Level::Learning);
        assert_eq!(p.level("en.pig"), Level::New, "only spelling counts");
        assert_eq!(p.level("en.cat"), Level::New, "missed only on its first day");
        assert!(p.has_history());
        assert!(!p.ever_mistaken());
        p.record_practice("en.cat", "pep/u04", true, 10, 2).unwrap();
        p.record_practice("en.duck", "pep/u04", false, 11, 2).unwrap();
        p.mark_seen("en.cat", 12).unwrap();
        p.mark_seen("en.cat", 13).unwrap();
        drop(p);
        let p = Progress::open(&save).unwrap();
        assert_eq!(p.level("en.cat"), Level::Learning);
        assert_eq!(p.level("en.duck"), Level::Mistake, "missed on a later day");
        assert!(p.ever_mistaken());
        assert!(p.seen("en.cat") && !p.seen("en.duck"));
        let history = std::fs::read_to_string(save.join(HISTORY)).unwrap();
        assert_eq!(history.lines().count(), 6, "nothing is dropped");
        assert_eq!(std::fs::read_to_string(save.join(SEEN)).unwrap().lines().count(), 1);
        assert_eq!(p.mistake_ids(), vec!["en.duck".to_string()]);
        drop(p);

        // 0.3.x Mistakes Book drills and reviews replay the same way as practice.
        let mut f = OpenOptions::new().append(true).open(save.join(HISTORY)).unwrap();
        writeln!(f, "{{\"t\":20,\"d\":3,\"id\":\"en.duck\",\"l\":\"pep/u04\",\"s\":\"spell\",\"g\":\"good\",\"m\":\"mistakes\"}}").unwrap();
        writeln!(
            f,
            "{{\"t\":21,\"d\":3,\"id\":\"en.cat\",\"l\":\"pep/u04\",\"s\":\"spell\",\"g\":\"good\",\"m\":\"review\"}}"
        )
        .unwrap();
        drop(f);
        let mut p = Progress::open(&save).unwrap();
        assert_eq!(p.memory_state("en.duck").unwrap().box_idx, 1);
        assert!(p.is_mistake("en.duck"), "recovered on day 3 to box 1, still a mistake");
        assert_eq!(p.memory_state("en.cat").unwrap().box_idx, 2);
        p.record_review("en.duck", "pep/u04", true, 30, 4).unwrap();
        assert!(!p.is_mistake("en.duck"), "right on two days clears it");
        assert_eq!(p.due_ids(5), vec!["en.cat".to_string()]);
        assert_eq!(p.due_ids(6), vec!["en.cat".to_string(), "en.duck".to_string()], "most overdue first");
        assert_eq!(p.mastered_count(), 0);
        for d in [5, 9] {
            p.record_review("en.cat", "pep/u04", true, d * 100, d).unwrap();
        }
        assert!(p.is_mastered("en.cat"));
        assert_eq!(p.mastered_count(), 1);
        let history = std::fs::read_to_string(save.join(HISTORY)).unwrap();
        assert_eq!(history.lines().count(), 11);
        assert!(history.contains("\"m\":\"review\""));

        std::fs::remove_dir_all(save).unwrap();
    }
}
