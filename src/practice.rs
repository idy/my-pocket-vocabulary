//! Practice: spelling each word of a unit on a small keyboard.
//!
//! The keyboard has 10 keys, 2 rows of 5: every letter the word uses, and
//! decoys, letters easily mistaken for them first (b and d, m and n, the
//! vowels). A word using more than 8 different letters gets 12 keys. Keys
//! can be pressed again and again. A Chinese word is spelled from its
//! characters among others of the same book. Spaces, hyphens, apostrophes
//! and digits are filled in from the start.
//!
//! A round asks every word once, in a shuffled order. A word spelled with a
//! slip or a hint comes back three words later; only its first time counts.

use crate::rng::Rng;

const CONFUSE: [(char, &str); 26] = [
    ('a', "eou"),
    ('b', "dpq"),
    ('c', "kse"),
    ('d', "bpq"),
    ('e', "aio"),
    ('f', "tv"),
    ('g', "qjy"),
    ('h', "nk"),
    ('i', "lje"),
    ('j', "ig"),
    ('k', "ch"),
    ('l', "it"),
    ('m', "nw"),
    ('n', "mhu"),
    ('o', "aeu"),
    ('p', "qbd"),
    ('q', "pgd"),
    ('r', "nt"),
    ('s', "cz"),
    ('t', "fl"),
    ('u', "vnwo"),
    ('v', "wuy"),
    ('w', "vm"),
    ('x', "zk"),
    ('y', "vgj"),
    ('z', "sx"),
];

/// Words come back this many words later after a slip.
pub const AGAIN_AFTER: usize = 3;

pub fn is_han(c: char) -> bool {
    matches!(c as u32, 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff | 0x20000..=0x2ebef)
}

/// Whether the learner types `c`, or it is filled in.
pub fn typed(c: char, chinese: bool) -> bool {
    if chinese {
        is_han(c)
    } else {
        c.is_alphabetic()
    }
}

fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// Whether a word can be practised: it has something to type.
pub fn practisable(word: &str, chinese: bool) -> bool {
    word.chars().any(|c| typed(c, chinese))
}

/// How many keys a keyboard has for `distinct` letters.
pub fn key_count(distinct: usize) -> usize {
    match distinct {
        0..=8 => 10,
        9..=10 => 12,
        n => (n + 2).div_ceil(6) * 6,
    }
}

/// Keys in a row: 5 for 10 keys, else 6.
pub fn columns(keys: usize) -> usize {
    if keys <= 10 {
        5
    } else {
        6
    }
}

/// The keyboard for `word`. `pool` gives a Chinese word's decoys: other
/// characters of the same book.
pub fn keyboard(word: &str, chinese: bool, pool: &[char], rng: &mut Rng) -> Vec<char> {
    let mut need: Vec<char> = Vec::new();
    for c in word.chars().filter(|&c| typed(c, chinese)).map(fold) {
        if !need.contains(&c) {
            need.push(c);
        }
    }
    let total = key_count(need.len());
    let mut keys = need.clone();
    if chinese {
        let mut others: Vec<char> = Vec::new();
        for &c in pool {
            if is_han(c) && !need.contains(&c) && !others.contains(&c) {
                others.push(c);
            }
        }
        rng.shuffle(&mut others);
        keys.extend(others.into_iter().take(total - need.len()));
    } else {
        let mut near: Vec<char> = Vec::new();
        for c in &need {
            for d in CONFUSE.iter().find(|(k, _)| k == c).map(|(_, s)| *s).unwrap_or("").chars() {
                if !need.contains(&d) && !near.contains(&d) {
                    near.push(d);
                }
            }
        }
        rng.shuffle(&mut near);
        near.truncate(((total - need.len()) * 3).div_ceil(5));
        let mut rest: Vec<char> = ('a'..='z').filter(|c| !need.contains(c) && !near.contains(c)).collect();
        rng.shuffle(&mut rest);
        keys.extend(near);
        keys.extend(rest);
        keys.truncate(total);
        let letters: Vec<char> = word.chars().filter(|c| c.is_alphabetic()).collect();
        if !letters.is_empty() && letters.iter().all(|c| c.is_uppercase()) {
            keys = keys.iter().map(|c| c.to_uppercase().next().unwrap_or(*c)).collect();
        }
    }
    rng.shuffle(&mut keys);
    keys
}

/// One word being spelled.
#[derive(Clone, Debug)]
pub struct Spelling {
    pub chars: Vec<char>,
    pub filled: Vec<bool>,
    chinese: bool,
    pub slips: u32,
    pub hinted: bool,
}

impl Spelling {
    pub fn new(word: &str, chinese: bool) -> Spelling {
        let chars: Vec<char> = word.chars().collect();
        let filled = chars.iter().map(|&c| !typed(c, chinese)).collect();
        Spelling { chars, filled, chinese, slips: 0, hinted: false }
    }

    /// The slot to fill next.
    pub fn at(&self) -> Option<usize> {
        self.filled.iter().position(|f| !f)
    }

    /// Whether the slot `i` is typed rather than filled in.
    pub fn typed(&self, i: usize) -> bool {
        typed(self.chars[i], self.chinese)
    }

    /// Presses `key`: fills the next slot when it is right.
    pub fn press(&mut self, key: char) -> bool {
        let Some(i) = self.at() else { return false };
        if fold(self.chars[i]) == fold(key) {
            self.filled[i] = true;
            true
        } else {
            self.slips += 1;
            false
        }
    }

    /// The key that fills the next slot, counted as a hint.
    pub fn hint(&mut self) -> Option<char> {
        let c = self.chars[self.at()?];
        self.hinted = true;
        Some(fold(c))
    }

    pub fn done(&self) -> bool {
        self.at().is_none()
    }

    /// Spelled without a slip or a hint.
    pub fn clean(&self) -> bool {
        self.slips == 0 && !self.hinted
    }
}

/// A round over a unit's words, by their index.
#[derive(Clone, Debug)]
pub struct Round {
    /// Word and whether it is coming back.
    queue: Vec<(usize, bool)>,
    pos: usize,
    pub first_right: Vec<usize>,
    pub slipped: Vec<usize>,
    pub words: usize,
}

impl Round {
    pub fn new(words: &[usize], rng: &mut Rng) -> Round {
        let mut order = words.to_vec();
        rng.shuffle(&mut order);
        Round {
            queue: order.into_iter().map(|w| (w, false)).collect(),
            pos: 0,
            first_right: Vec::new(),
            slipped: Vec::new(),
            words: words.len(),
        }
    }

    pub fn current(&self) -> Option<usize> {
        self.queue.get(self.pos).map(|&(w, _)| w)
    }

    /// Which question this is, from 0, and how many there are now.
    pub fn progress(&self) -> (usize, usize) {
        (self.pos, self.queue.len())
    }

    /// Ends the current word. Returns whether it counts and was right, when
    /// it is its first time.
    pub fn finish(&mut self, clean: bool) -> Option<bool> {
        let (word, again) = *self.queue.get(self.pos)?;
        self.pos += 1;
        if again {
            return None;
        }
        if clean {
            self.first_right.push(word);
        } else {
            self.slipped.push(word);
            let at = (self.pos + AGAIN_AFTER - 1).min(self.queue.len());
            self.queue.insert(at, (word, true));
        }
        Some(clean)
    }

    pub fn over(&self) -> bool {
        self.pos >= self.queue.len()
    }

    /// Stars for the result: 3 when nearly all were right the first time.
    pub fn stars(&self) -> u32 {
        let (right, n) = (self.first_right.len() as f32, self.words.max(1) as f32);
        if right >= n * 0.9 {
            3
        } else if right >= n * 0.6 {
            2
        } else {
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboards_hold_every_letter_and_decoys() {
        let mut rng = Rng::new(3);
        for word in ["ruler", "pencil case", "elephant", "window-shopping", "Monday", "TV", "1950s electric guitar"] {
            let keys = keyboard(word, false, &[], &mut rng);
            let distinct: std::collections::HashSet<char> =
                word.chars().filter(|c| c.is_alphabetic()).map(fold).collect();
            assert_eq!(keys.len(), key_count(distinct.len()), "{word}");
            assert!(distinct.iter().all(|c| keys.iter().any(|k| fold(*k) == *c)), "{word}: {keys:?}");
            let unique: std::collections::HashSet<char> = keys.iter().copied().collect();
            assert_eq!(unique.len(), keys.len(), "{word}: no key twice");
        }
        assert_eq!(keyboard("ruler", false, &[], &mut rng).len(), 10);
        assert_eq!(keyboard("window-shopping", false, &[], &mut rng).len(), 12);
        assert!(keyboard("TV", false, &[], &mut rng).iter().all(|c| c.is_uppercase()));
        let pool: Vec<char> = "天地人你我他一二三四五上下".chars().collect();
        let keys = keyboard("天空", true, &pool, &mut rng);
        assert!(keys.contains(&'天') && keys.contains(&'空') && keys.len() == 10);
        assert_eq!(columns(10), 5);
        assert_eq!(columns(12), 6);
    }

    #[test]
    fn spells_with_repeats_and_fills_in_the_rest() {
        let mut s = Spelling::new("pencil case", false);
        assert_eq!(s.at(), Some(0));
        assert!(!s.press('b'));
        for c in "pencilcase".chars() {
            assert!(s.press(c), "{c}");
        }
        assert!(s.done() && !s.clean() && s.slips == 1);
        let mut s = Spelling::new("Monday", false);
        assert_eq!(s.hint(), Some('m'));
        assert!(s.press('m'));
        assert!(s.hinted && !s.clean());
        let s = Spelling::new("1950s guitar", false);
        assert_eq!(s.at(), Some(4), "digits and spaces are filled in");
        let mut s = Spelling::new("天上", true);
        assert!(s.press('天') && s.press('上') && s.done() && s.clean());
    }

    #[test]
    fn a_slipped_word_comes_back_once() {
        let mut rng = Rng::new(1);
        let mut round = Round::new(&[0, 1, 2, 3], &mut rng);
        let first = round.current().unwrap();
        assert_eq!(round.finish(false), Some(false));
        let mut asked = vec![first];
        while let Some(w) = round.current() {
            asked.push(w);
            let again = round.finish(true);
            if asked.len() == 4 {
                assert_eq!((w, again), (first, None), "it comes back three words later and does not count");
            }
        }
        assert_eq!(asked.len(), 5);
        assert!(round.over());
        assert_eq!((round.first_right.len(), round.slipped.clone(), round.stars()), (3, vec![first], 2));
    }
}
