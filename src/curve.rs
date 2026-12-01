//! Memory curves: how long a word waits before it is asked again. The
//! history keeps every answer, so the curve can be changed at any time and
//! every word's schedule is worked out again from its answers.
//!
//! - Ebbinghaus: reviews 1, 2, 4, 7, 15, 30 and 60 days apart, after the
//!   forgetting curve. A forgotten word starts again.
//! - Leitner: five boxes, reviewed every 1, 2, 4, 8 and 16 days. A word
//!   remembered moves up a box, a word forgotten goes back to the first.
//! - SM-2: SuperMemo's algorithm. Each word's ease follows how hard its
//!   answers were, and its gap grows by that much.
//! - Cram: gaps of 1 to 5 days, for a test coming soon.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Curve {
    #[default]
    Ebbinghaus,
    Leitner,
    Sm2,
    Cram,
}

const EBBINGHAUS: [i64; 7] = [1, 2, 4, 7, 15, 30, 60];
const LEITNER: [i64; 5] = [1, 2, 4, 8, 16];
const CRAM: [i64; 5] = [1, 1, 2, 3, 5];
const MAX_GAP: i64 = 365;
const MIN_EASE: f32 = 1.3;

impl Curve {
    pub const ALL: [Curve; 4] = [Curve::Ebbinghaus, Curve::Leitner, Curve::Sm2, Curve::Cram];

    pub fn name(self) -> &'static str {
        match self {
            Curve::Ebbinghaus => "ebbinghaus",
            Curve::Leitner => "leitner",
            Curve::Sm2 => "sm2",
            Curve::Cram => "cram",
        }
    }

    pub fn parse(s: &str) -> Option<Curve> {
        Curve::ALL.into_iter().find(|c| c.name() == s.trim())
    }

    fn steps(self) -> Option<&'static [i64]> {
        match self {
            Curve::Ebbinghaus => Some(&EBBINGHAUS),
            Curve::Leitner => Some(&LEITNER),
            Curve::Cram => Some(&CRAM),
            Curve::Sm2 => None,
        }
    }

    /// The gaps, in days, after each of the first `n` reviews of a word
    /// remembered every time.
    pub fn preview(self, n: usize) -> Vec<i64> {
        let mut card = Card::default();
        (0..n)
            .map(|k| {
                card.review(self, Grade::Good, k as i64 * 1000);
                card.interval
            })
            .collect()
    }
}

/// How an answer went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grade {
    /// Wrong.
    Again,
    /// Right, with a hint or slowly.
    Hard,
    Good,
    /// Right and quick.
    Easy,
}

impl Grade {
    pub const ALL: [Grade; 4] = [Grade::Again, Grade::Hard, Grade::Good, Grade::Easy];

    pub fn name(self) -> &'static str {
        match self {
            Grade::Again => "again",
            Grade::Hard => "hard",
            Grade::Good => "good",
            Grade::Easy => "easy",
        }
    }

    pub fn parse(s: &str) -> Option<Grade> {
        Grade::ALL.into_iter().find(|g| g.name() == s)
    }
}

/// A word's place on its curve.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    /// The step of a stepped curve, from 1; 0 when new or forgotten.
    pub step: u32,
    /// SM-2's ease factor.
    pub ease: f32,
    /// Days until the next review after the last one.
    pub interval: i64,
    /// The day it is next due.
    pub due: i64,
    /// Reviews remembered in a row.
    pub reps: u32,
    /// Times forgotten after it had been remembered.
    pub lapses: u32,
}

impl Default for Card {
    fn default() -> Card {
        Card { step: 0, ease: 2.5, interval: 0, due: 0, reps: 0, lapses: 0 }
    }
}

impl Card {
    /// Moves the card along `curve` after an answer on `day`.
    pub fn review(&mut self, curve: Curve, grade: Grade, day: i64) {
        if grade == Grade::Again {
            if self.reps > 0 {
                self.lapses += 1;
            }
            if curve == Curve::Sm2 {
                self.ease = (self.ease - 0.2).max(MIN_EASE);
            }
            self.reps = 0;
            self.step = 0;
            self.interval = 0;
            self.due = day;
            return;
        }
        self.reps += 1;
        match curve.steps() {
            Some(steps) => {
                let up = match grade {
                    Grade::Hard => 0,
                    Grade::Easy => 2,
                    _ => 1,
                };
                self.step = (self.step + up).clamp(1, steps.len() as u32);
                self.interval = steps[self.step as usize - 1];
            }
            None => {
                let q: f32 = match grade {
                    Grade::Hard => 3.0,
                    Grade::Easy => 5.0,
                    _ => 4.0,
                };
                self.interval = match self.reps {
                    1 => 1,
                    2 => 6,
                    _ => (self.interval.max(1) as f32 * self.ease).round() as i64,
                };
                self.ease = (self.ease + 0.1 - (5.0 - q) * (0.08 + (5.0 - q) * 0.02)).max(MIN_EASE);
            }
        }
        self.interval = self.interval.min(MAX_GAP);
        self.due = day + self.interval;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_space_reviews() {
        assert_eq!(Curve::Ebbinghaus.preview(7), [1, 2, 4, 7, 15, 30, 60]);
        assert_eq!(Curve::Leitner.preview(6), [1, 2, 4, 8, 16, 16]);
        assert_eq!(Curve::Sm2.preview(4), [1, 6, 15, 38]);
        assert_eq!(Curve::Cram.preview(6), [1, 1, 2, 3, 5, 5]);
        assert_eq!(Curve::parse("sm2"), Some(Curve::Sm2));
        assert_eq!(Grade::parse("hard"), Some(Grade::Hard));
    }

    #[test]
    fn forgetting_starts_again() {
        let mut c = Card::default();
        for day in [10, 11, 13] {
            c.review(Curve::Ebbinghaus, Grade::Good, day);
        }
        assert_eq!((c.step, c.interval, c.due, c.reps), (3, 4, 17, 3));
        c.review(Curve::Ebbinghaus, Grade::Again, 17);
        assert_eq!((c.step, c.interval, c.due, c.reps, c.lapses), (0, 0, 17, 0, 1));
        c.review(Curve::Ebbinghaus, Grade::Hard, 17);
        assert_eq!((c.step, c.due), (1, 18));
        c.review(Curve::Ebbinghaus, Grade::Easy, 18);
        assert_eq!((c.step, c.due), (3, 22));
        let mut s = Card::default();
        s.review(Curve::Sm2, Grade::Easy, 0);
        assert!((s.ease - 2.6).abs() < 1e-4);
        s.review(Curve::Sm2, Grade::Again, 1);
        assert!((s.ease - 2.4).abs() < 1e-4);
        assert_eq!(s.due, 1);
    }
}
