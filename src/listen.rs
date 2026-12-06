//! Listen repeats a word and its optional example as one round.

use crate::settings::Settings;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Word,
    Example,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub word: usize,
    /// One-based, shared by both recordings in a round.
    pub round: u32,
    pub phase: Phase,
}

impl Step {
    pub fn first(word: usize) -> Self {
        Self { word, round: 1, phase: Phase::Word }
    }

    /// Finish this step of a nonempty unit and return the pause before the next recording, in seconds.
    pub fn finish(&mut self, words: usize, settings: &Settings, has_example_audio: bool) -> f64 {
        let gap = match self.phase {
            Phase::Word => 0.65,
            Phase::Example => 0.8,
        };
        if self.phase == Phase::Word && settings.example && has_example_audio {
            self.phase = Phase::Example;
        } else if self.round < settings.reps {
            self.round += 1;
            self.phase = Phase::Word;
        } else {
            *self = Self::first((self.word + 1) % words);
            return gap + 0.4;
        }
        gap
    }
}

#[cfg(test)]
mod tests {
    use super::{Phase::*, *};
    use crate::settings::REPS;

    #[test]
    fn default_plays_a_word_and_its_example_in_each_of_three_rounds() {
        let settings = Settings::default();
        let mut step = Step::first(0);
        let expected =
            [(0, 1, Word), (0, 1, Example), (0, 2, Word), (0, 2, Example), (0, 3, Word), (0, 3, Example), (1, 1, Word)];
        for (word, round, phase) in expected {
            assert_eq!(step, Step { word, round, phase });
            step.finish(2, &settings, true);
        }
    }

    #[test]
    fn disabled_or_missing_examples_leave_one_word_per_round() {
        for (enabled, recording) in [(false, true), (true, false)] {
            let settings = Settings { example: enabled, ..Settings::default() };
            let mut step = Step::first(0);
            for round in 1..=3 {
                assert_eq!(step, Step { word: 0, round, phase: Word });
                step.finish(2, &settings, recording);
            }
            assert_eq!(step, Step::first(1));
            // The next word can have an example even when the first had none.
            step.finish(2, &settings, true);
            assert_eq!(step.phase, if enabled { Example } else { Word });
        }
    }

    #[test]
    fn the_final_example_of_the_last_word_wraps_at_the_chosen_round_count() {
        for reps in REPS {
            let settings = Settings { reps, ..Settings::default() };
            let mut step = Step::first(1);
            for round in 1..=reps {
                assert_eq!(step, Step { word: 1, round, phase: Word });
                step.finish(2, &settings, true);
                assert_eq!(step, Step { word: 1, round, phase: Example });
                step.finish(2, &settings, true);
            }
            assert_eq!(step, Step::first(0));
        }
    }
}
