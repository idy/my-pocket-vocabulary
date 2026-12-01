//! The study history: one JSON line per answer in `history.jsonl` in the
//! save folder, appended and never rewritten. Each word's state is folded
//! from it with the chosen memory curve, so changing the curve loses
//! nothing. Four skills are counted apart: hearing a word, knowing its
//! meaning, spelling it and using it in a sentence. A miss at a skill marks
//! the word weak at it until it is answered right there again.
//!
//! An answer moves the word on its curve when the word is new or due;
//! answering it again before then is practice, except that a miss always
//! brings it back.

use crate::curve::{Card, Curve, Grade};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

pub const FILE: &str = "history.jsonl";
/// Reviews remembered in a row from which a word counts as mastered.
pub const MASTERED_REPS: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Skill {
    Hear,
    Meaning,
    Spell,
    Use,
}

impl Skill {
    pub const ALL: [Skill; 4] = [Skill::Hear, Skill::Meaning, Skill::Spell, Skill::Use];

    pub fn name(self) -> &'static str {
        match self {
            Skill::Hear => "hear",
            Skill::Meaning => "meaning",
            Skill::Spell => "spell",
            Skill::Use => "use",
        }
    }

    pub fn parse(s: &str) -> Option<Skill> {
        Skill::ALL.into_iter().find(|k| k.name() == s)
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    New,
    Learning,
    Mastered,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WordState {
    pub card: Card,
    pub tries: [u32; 4],
    pub right: [u32; 4],
    pub weak: [bool; 4],
    pub misses: u32,
    pub first_day: Option<i64>,
    pub last_day: i64,
}

impl WordState {
    pub fn seen(&self) -> bool {
        self.first_day.is_some()
    }

    pub fn due_on(&self, day: i64) -> bool {
        self.seen() && self.card.due <= day
    }

    pub fn weak_any(&self) -> bool {
        self.weak.iter().any(|&w| w)
    }

    pub fn stage(&self) -> Stage {
        match (self.seen(), self.card.reps >= MASTERED_REPS) {
            (false, _) => Stage::New,
            (true, true) => Stage::Mastered,
            (true, false) => Stage::Learning,
        }
    }

    /// How well a skill is known, from 0 to 1; a half when never tried.
    pub fn skill_score(&self, skill: Skill) -> f32 {
        let i = skill.index();
        (self.right[i] as f32 + 1.0) / (self.tries[i] as f32 + 2.0)
    }

    pub fn answer(&mut self, curve: Curve, skill: Skill, grade: Grade, day: i64) {
        let counts = !self.seen() || self.card.due <= day || grade == Grade::Again;
        self.first_day.get_or_insert(day);
        self.last_day = day;
        let i = skill.index();
        self.tries[i] += 1;
        if grade == Grade::Again {
            self.weak[i] = true;
            self.misses += 1;
        } else {
            self.right[i] += 1;
            self.weak[i] = false;
        }
        if counts {
            self.card.review(curve, grade, day);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// Unix time.
    pub t: i64,
    /// Local day.
    pub d: i64,
    /// The word's ID.
    pub id: String,
    /// The lesson it was asked from.
    #[serde(default)]
    pub l: String,
    /// The skill.
    pub s: String,
    /// The grade.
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
    pub fn grade(&self) -> Option<Grade> {
        match (&self.g, self.ok) {
            (Some(g), _) => Grade::parse(g),
            (None, Some(true)) => Some(Grade::Good),
            (None, Some(false)) => Some(Grade::Again),
            _ => None,
        }
    }
}

/// What was done on one day.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Day {
    pub answers: u32,
    pub right: u32,
    /// Words met for the first time.
    pub new: u32,
}

#[derive(Default)]
pub struct Progress {
    file: Option<File>,
    curve: Curve,
    records: Vec<Record>,
    pub words: HashMap<String, WordState>,
    pub days: BTreeMap<i64, Day>,
}

impl Progress {
    /// Reads the history in `save` and opens it for appending.
    pub fn open(save: &Path, curve: Curve) -> io::Result<Progress> {
        std::fs::create_dir_all(save)?;
        let path = save.join(FILE);
        let text = std::fs::read(&path).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        let mut p = Progress { curve, ..Progress::default() };
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            match serde_json::from_str::<Record>(line) {
                Ok(r) => p.records.push(r),
                Err(e) => eprintln!("wordbook: skipping a history line: {e}"),
            }
        }
        p.fold();
        let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
        if !text.is_empty() && !text.ends_with('\n') {
            file.write_all(b"\n")?;
        }
        p.file = Some(file);
        Ok(p)
    }

    fn fold(&mut self) {
        self.words.clear();
        self.days.clear();
        let records = std::mem::take(&mut self.records);
        for r in &records {
            self.apply(r);
        }
        self.records = records;
    }

    fn apply(&mut self, r: &Record) {
        let (Some(skill), Some(grade)) = (Skill::parse(&r.s), r.grade()) else { return };
        let word = self.words.entry(r.id.clone()).or_default();
        let day = self.days.entry(r.d).or_default();
        if !word.seen() {
            day.new += 1;
        }
        word.answer(self.curve, skill, grade, r.d);
        day.answers += 1;
        day.right += (grade != Grade::Again) as u32;
    }

    pub fn curve(&self) -> Curve {
        self.curve
    }

    /// Schedules every word again with another curve.
    pub fn set_curve(&mut self, curve: Curve) {
        if curve != self.curve {
            self.curve = curve;
            self.fold();
        }
    }

    /// Records an answer and writes it to the history.
    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &mut self,
        id: &str,
        lesson: &str,
        skill: Skill,
        grade: Grade,
        mode: &str,
        t: i64,
        day: i64,
    ) -> io::Result<()> {
        let r = Record {
            t,
            d: day,
            id: id.into(),
            l: lesson.into(),
            s: skill.name().into(),
            g: Some(grade.name().into()),
            ok: None,
            m: mode.into(),
        };
        self.apply(&r);
        if let Some(f) = &mut self.file {
            let mut line = serde_json::to_string(&r).map_err(io::Error::other)?;
            line.push('\n');
            f.write_all(line.as_bytes())?;
            f.flush()?;
        }
        self.records.push(r);
        Ok(())
    }

    pub fn word(&self, id: &str) -> WordState {
        self.words.get(id).cloned().unwrap_or_default()
    }

    pub fn day(&self, day: i64) -> Day {
        self.days.get(&day).copied().unwrap_or_default()
    }

    /// Days in a row with answers, up to today, or up to yesterday while
    /// today has none yet.
    pub fn streak(&self, today: i64) -> u32 {
        let mut day = if self.day(today).answers > 0 { today } else { today - 1 };
        let mut n = 0;
        while self.day(day).answers > 0 {
            n += 1;
            day -= 1;
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn practice_does_not_move_a_word_early() {
        let mut w = WordState::default();
        w.answer(Curve::Ebbinghaus, Skill::Meaning, Grade::Good, 10);
        assert_eq!((w.card.due, w.stage()), (11, Stage::Learning));
        w.answer(Curve::Ebbinghaus, Skill::Spell, Grade::Good, 10);
        assert_eq!((w.card.due, w.right), (11, [0, 1, 1, 0]));
        w.answer(Curve::Ebbinghaus, Skill::Spell, Grade::Again, 10);
        assert_eq!((w.card.due, w.weak, w.misses), (10, [false, false, true, false], 1));
        assert!(w.skill_score(Skill::Spell) < w.skill_score(Skill::Meaning));
        w.answer(Curve::Ebbinghaus, Skill::Spell, Grade::Good, 10);
        assert!(!w.weak_any());
        assert_eq!(w.card.due, 11);
    }

    #[test]
    fn logs_reopens_and_refolds() {
        let save = std::env::temp_dir().join(format!("wordbook-progress-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&save);
        let mut p = Progress::open(&save, Curve::Ebbinghaus).unwrap();
        for (k, day) in [10, 11, 13, 17].into_iter().enumerate() {
            p.record("a", "pep/u04", Skill::Meaning, Grade::Good, "mixed", 100 + k as i64, day).unwrap();
        }
        p.record("b", "pep/u04", Skill::Hear, Grade::Again, "listen", 200, 17).unwrap();
        assert_eq!(p.word("a").card.due, 24);
        assert_eq!(p.word("a").stage(), Stage::Mastered);
        assert_eq!(p.day(10), Day { answers: 1, right: 1, new: 1 });
        assert_eq!((p.streak(17), p.streak(18), p.streak(19)), (1, 1, 0));
        p.set_curve(Curve::Leitner);
        assert_eq!(p.word("a").card.due, 25);
        std::fs::OpenOptions::new()
            .append(true)
            .open(save.join(FILE))
            .unwrap()
            .write_all(b"{\"t\":1,\"d\":5,\"id\":\"c\",\"s\":\"hear\",\"ok\":true}\n{\"t\":1,\"cut")
            .unwrap();
        let again = Progress::open(&save, Curve::Leitner).unwrap();
        assert_eq!(again.word("a"), p.word("a"));
        assert!(again.word("b").weak[0]);
        assert!(again.word("c").seen(), "an older line with ok is read");
        let text = std::fs::read_to_string(save.join(FILE)).unwrap();
        assert!(text.starts_with(
            "{\"t\":100,\"d\":10,\"id\":\"a\",\"l\":\"pep/u04\",\"s\":\"meaning\",\"g\":\"good\",\"m\":\"mixed\"}\n"
        ));
        std::fs::remove_dir_all(save).unwrap();
    }
}
