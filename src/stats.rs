//! What the profile has done beyond single answers, in `stats.json` in the
//! save folder: experience, the combo running across lessons, lessons
//! finished, and the day each badge was earned.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const FILE: &str = "stats.json";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stats {
    /// Experience: points from right answers, never spent.
    pub xp: u32,
    /// Right answers in a row, across lessons.
    pub combo: u32,
    pub best_combo: u32,
    pub lessons: u32,
    /// Lessons with every word right the first time.
    pub perfect: u32,
    /// Lessons answered at under four seconds a question.
    pub fast: u32,
    /// Lessons of mistakes that left none.
    pub cleared: u32,
    /// Badge ID to the local day it was earned.
    pub badges: BTreeMap<String, i64>,
    #[serde(skip)]
    path: PathBuf,
}

/// A finished lesson.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lesson {
    pub words: usize,
    /// Words right the first time they were asked.
    pub first_try: usize,
    pub answers: usize,
    pub seconds: f32,
}

impl Lesson {
    pub fn perfect(&self) -> bool {
        self.words > 0 && self.first_try == self.words
    }

    pub fn fast(&self) -> bool {
        self.answers >= 6 && self.seconds / (self.answers as f32) < 4.0
    }
}

/// Experience for a right answer: 10, and 5 more from a combo of 3.
pub fn xp_for(combo: u32) -> u32 {
    if combo >= 3 {
        15
    } else {
        10
    }
}

impl Stats {
    pub fn load(save: &Path) -> Stats {
        let path = save.join(FILE);
        let mut s: Stats = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        s.path = path;
        s
    }

    pub fn store(&self) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("json.new");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?)?;
        std::fs::rename(tmp, &self.path)
    }

    /// Counts an answer. Returns the experience it earned.
    pub fn answer(&mut self, right: bool) -> u32 {
        if !right {
            self.combo = 0;
            return 0;
        }
        self.combo += 1;
        self.best_combo = self.best_combo.max(self.combo);
        let xp = xp_for(self.combo);
        self.xp += xp;
        xp
    }

    pub fn finish(&mut self, lesson: Lesson) {
        self.lessons += 1;
        self.perfect += lesson.perfect() as u32;
        self.fast += lesson.fast() as u32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_keeps() {
        let save = std::env::temp_dir().join(format!("wordbook-stats-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&save);
        let mut s = Stats::load(&save);
        assert_eq!(s.answer(true) + s.answer(true), 20);
        assert_eq!(s.answer(true), 15);
        assert_eq!(s.answer(false), 0);
        assert_eq!((s.combo, s.best_combo, s.xp), (0, 3, 35));
        s.finish(Lesson { words: 6, first_try: 6, answers: 6, seconds: 20.0 });
        s.finish(Lesson { words: 6, first_try: 5, answers: 7, seconds: 60.0 });
        s.badges.insert("first".into(), 20_000);
        s.store().unwrap();
        let back = Stats::load(&save);
        assert_eq!((back.lessons, back.perfect, back.fast, back.xp), (2, 1, 1, 35));
        assert_eq!(back.badges.get("first"), Some(&20_000));
        std::fs::remove_dir_all(save).unwrap();
    }
}
