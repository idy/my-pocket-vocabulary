//! Badges: what each asks for, how far along it is, and earning them. A
//! badge, once earned, is kept with its day in the stats.

use crate::lesson::Lesson;
use crate::progress::{Progress, Skill, Stage};
use crate::stats::Stats;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    Streak,
    Combo,
    Heard,
    Fast,
    Cleared,
    Lessons,
    Unit,
    Spelled,
    Mastered,
    Perfect,
}

pub struct Badge {
    pub id: &'static str,
    /// The picture's file in `assets/badges`, without `.png`.
    pub icon: &'static str,
    /// The colour of its disc.
    pub color: u32,
    pub rule: Rule,
    pub need: u32,
}

const fn badge(id: &'static str, icon: &'static str, color: u32, rule: Rule, need: u32) -> Badge {
    Badge { id, icon, color, rule, need }
}

pub const ALL: [Badge; 12] = [
    badge("streak3", "1f525", 0xff8a3d, Rule::Streak, 3),
    badge("combo15", "26a1", 0xffc83d, Rule::Combo, 15),
    badge("heard50", "1f442", 0x3fa9f5, Rule::Heard, 50),
    badge("fast", "1f680", 0x7b61ff, Rule::Fast, 1),
    badge("cleared", "1f9f9", 0x21c07a, Rule::Cleared, 1),
    badge("streak7", "1f4c5", 0xff6b6b, Rule::Streak, 7),
    badge("first", "1f423", 0xffb020, Rule::Lessons, 1),
    badge("unit", "1f3c6", 0x8bc34a, Rule::Unit, 1),
    badge("spelled50", "270f", 0x3fa9f5, Rule::Spelled, 50),
    badge("mastered50", "1f4da", 0x7b61ff, Rule::Mastered, 50),
    badge("perfect", "1f4af", 0xff6b6b, Rule::Perfect, 1),
    badge("streak30", "1f319", 0x5b6bd6, Rule::Streak, 30),
];

/// What the badges are measured against.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Facts {
    pub streak: u32,
    pub best_combo: u32,
    pub heard: u32,
    pub spelled: u32,
    pub mastered: u32,
    pub lessons: u32,
    pub perfect: u32,
    pub fast: u32,
    /// Lessons of mistakes that left none.
    pub cleared: u32,
    /// Units with every word mastered.
    pub units_done: u32,
}

impl Facts {
    pub fn gather(stats: &Stats, progress: &Progress, lessons: &[Lesson], today: i64) -> Facts {
        let mut f = Facts {
            streak: progress.streak(today),
            best_combo: stats.best_combo,
            lessons: stats.lessons,
            perfect: stats.perfect,
            fast: stats.fast,
            cleared: stats.cleared,
            ..Facts::default()
        };
        for w in progress.words.values() {
            f.heard += w.right[Skill::Hear.index()];
            f.spelled += w.right[Skill::Spell.index()];
            f.mastered += (w.stage() == Stage::Mastered) as u32;
        }
        f.units_done = lessons
            .iter()
            .filter(|l| !l.words.is_empty() && l.words.iter().all(|w| progress.word(&w.id).stage() == Stage::Mastered))
            .count() as u32;
        f
    }

    /// How far a badge's rule has come.
    pub fn have(&self, rule: Rule) -> u32 {
        match rule {
            Rule::Streak => self.streak,
            Rule::Combo => self.best_combo,
            Rule::Heard => self.heard,
            Rule::Fast => self.fast,
            Rule::Cleared => self.cleared,
            Rule::Lessons => self.lessons,
            Rule::Unit => self.units_done,
            Rule::Spelled => self.spelled,
            Rule::Mastered => self.mastered,
            Rule::Perfect => self.perfect,
        }
    }
}

pub fn find(id: &str) -> Option<&'static Badge> {
    ALL.iter().find(|b| b.id == id)
}

/// Progress towards a badge: what it has and needs, capped at the need.
pub fn progress(b: &Badge, facts: &Facts) -> (u32, u32) {
    (facts.have(b.rule).min(b.need), b.need)
}

/// Earns every badge whose rule is met, on `today`. Returns those new.
pub fn earn(stats: &mut Stats, facts: &Facts, today: i64) -> Vec<&'static str> {
    let mut new = Vec::new();
    for b in &ALL {
        if !stats.badges.contains_key(b.id) && facts.have(b.rule) >= b.need {
            stats.badges.insert(b.id.to_string(), today);
            new.push(b.id);
        }
    }
    new
}

/// The streak badge to show off on the home screen: the highest earned,
/// or the first one when none is.
pub fn streak_badge(stats: &Stats) -> &'static Badge {
    ALL.iter().filter(|b| b.rule == Rule::Streak).rev().find(|b| stats.badges.contains_key(b.id)).unwrap_or(&ALL[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn earns_once_with_the_day() {
        let mut stats = Stats::default();
        let facts = Facts { streak: 7, lessons: 1, cleared: 1, ..Facts::default() };
        let new = earn(&mut stats, &facts, 100);
        assert_eq!(new, vec!["streak3", "cleared", "streak7", "first"]);
        assert!(earn(&mut stats, &facts, 101).is_empty());
        assert_eq!(stats.badges.get("streak7"), Some(&100));
        assert_eq!(streak_badge(&stats).id, "streak7");
        assert_eq!(progress(find("streak30").unwrap(), &facts), (7, 30));
        let unique: std::collections::HashSet<_> = ALL.iter().map(|b| b.id).collect();
        assert_eq!(unique.len(), ALL.len());
    }
}
