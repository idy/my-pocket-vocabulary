//! The rules of the word challenge, apart from the screen: the modes, the
//! word sets a level draws from, which words a level asks and how each is
//! asked, the questions, and the score.
//!
//! A level takes the words due on the memory curve first, then new words up
//! to the day's limit, then the rest least recently due. The challenge mode
//! asks each word at the skill it is weakest at.

use crate::curve::Grade;
use crate::lesson::{Lesson, Word};
use crate::progress::{Progress, Skill, WordState};
use crate::rng::Rng;
use std::cmp::Reverse;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WordRef {
    pub lesson: usize,
    pub word: usize,
}

pub fn word(lessons: &[Lesson], r: WordRef) -> &Word {
    &lessons[r.lesson].words[r.word]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Every kind of question, at each word's weakest skill.
    Mixed,
    Dictation,
    Meaning,
    Listen,
    Cloze,
    Typo,
}

impl Mode {
    pub const ALL: [Mode; 6] = [Mode::Mixed, Mode::Dictation, Mode::Meaning, Mode::Listen, Mode::Cloze, Mode::Typo];

    pub fn name(self) -> &'static str {
        match self {
            Mode::Mixed => "mixed",
            Mode::Dictation => "dictation",
            Mode::Meaning => "meaning",
            Mode::Listen => "listen",
            Mode::Cloze => "cloze",
            Mode::Typo => "typo",
        }
    }

    pub fn parse(s: &str) -> Option<Mode> {
        Mode::ALL.into_iter().find(|m| m.name() == s.trim())
    }
}

/// The words a level draws from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// The unit being learned.
    Unit,
    /// Every word due today.
    Review,
    /// Every word missed and not answered right since.
    Mistakes,
    All,
}

impl Scope {
    pub const ALL: [Scope; 4] = [Scope::Unit, Scope::Review, Scope::Mistakes, Scope::All];

    pub fn name(self) -> &'static str {
        match self {
            Scope::Unit => "unit",
            Scope::Review => "review",
            Scope::Mistakes => "mistakes",
            Scope::All => "all",
        }
    }

    pub fn parse(s: &str) -> Option<Scope> {
        Scope::ALL.into_iter().find(|m| m.name() == s.trim())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difficulty {
    Easy,
    Normal,
    Hard,
}

impl Difficulty {
    pub const ALL: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard];

    pub fn name(self) -> &'static str {
        match self {
            Difficulty::Easy => "easy",
            Difficulty::Normal => "normal",
            Difficulty::Hard => "hard",
        }
    }

    pub fn parse(s: &str) -> Option<Difficulty> {
        Difficulty::ALL.into_iter().find(|m| m.name() == s.trim())
    }

    pub fn hearts(self) -> u32 {
        if self == Difficulty::Easy {
            5
        } else {
            3
        }
    }

    /// Seconds a question allows; none for no limit.
    pub fn seconds(self) -> Option<f32> {
        match self {
            Difficulty::Easy => None,
            Difficulty::Normal => Some(20.0),
            Difficulty::Hard => Some(12.0),
        }
    }

    /// Letters added to a word's own on the spelling tiles; none for the
    /// whole keyboard.
    pub fn spare_letters(self) -> Option<usize> {
        match self {
            Difficulty::Easy => Some(2),
            Difficulty::Normal => Some(5),
            Difficulty::Hard => None,
        }
    }
}

/// Every word in a word set, each once. `lesson` is the unit being learned.
pub fn scope_words(
    lessons: &[Lesson],
    scope: Scope,
    lesson: Option<usize>,
    progress: &Progress,
    today: i64,
) -> Vec<WordRef> {
    let range: Vec<usize> = match scope {
        Scope::Unit => lesson.into_iter().filter(|&l| l < lessons.len()).collect(),
        _ => (0..lessons.len()).collect(),
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for l in range {
        for (n, w) in lessons[l].words.iter().enumerate() {
            if !seen.insert(w.id.as_str()) {
                continue;
            }
            let keep = match scope {
                Scope::Unit | Scope::All => true,
                Scope::Review => progress.word(&w.id).due_on(today),
                Scope::Mistakes => progress.word(&w.id).weak_any(),
            };
            if keep {
                out.push(WordRef { lesson: l, word: n });
            }
        }
    }
    out
}

/// The words of a level: up to `size`, those due or missed first, the most
/// overdue first; then up to `new_left` new ones; then the rest, soonest due
/// first; then any further new ones. Shuffled.
#[allow(clippy::too_many_arguments)]
pub fn pick(
    lessons: &[Lesson],
    scope: Scope,
    lesson: Option<usize>,
    progress: &Progress,
    today: i64,
    size: usize,
    new_left: usize,
    rng: &mut Rng,
) -> Vec<WordRef> {
    let mut due = Vec::new();
    let mut new = Vec::new();
    let mut rest = Vec::new();
    for r in scope_words(lessons, scope, lesson, progress, today) {
        let s = progress.word(&word(lessons, r).id);
        if !s.seen() {
            new.push(r);
        } else if s.due_on(today) || s.weak_any() {
            due.push((s.card.due, Reverse(s.misses), r.lesson, r.word));
        } else {
            rest.push((s.card.due, r.lesson, r.word));
        }
    }
    due.sort();
    rest.sort();
    let later = new.split_off(new_left.min(new.len()));
    let mut out: Vec<WordRef> = due.into_iter().map(|(.., lesson, word)| WordRef { lesson, word }).collect();
    out.extend(new);
    out.extend(rest.into_iter().map(|(_, lesson, word)| WordRef { lesson, word }));
    out.extend(later);
    out.truncate(size);
    rng.shuffle(&mut out);
    out
}

/// How a word is asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Hear it, pick the word.
    Listen,
    /// See the word, pick its meaning.
    ToMeaning,
    /// See the meaning and picture, pick the word.
    ToWord,
    /// Pick the word for the gap in its example.
    Cloze,
    /// Spell it from letter tiles or the keyboard.
    Spell,
    /// Find the wrong letter and put it right.
    Typo,
}

impl Kind {
    pub fn skill(self) -> Skill {
        match self {
            Kind::Listen => Skill::Hear,
            Kind::ToMeaning | Kind::ToWord => Skill::Meaning,
            Kind::Cloze => Skill::Use,
            Kind::Spell | Kind::Typo => Skill::Spell,
        }
    }
}

/// Spaces and marks shown in a word rather than spelled.
pub fn joiner(c: char) -> bool {
    c.is_whitespace() || matches!(c, '-' | '\'' | '’' | '.')
}

/// The letters to spell, without spaces and marks.
pub fn letters(word: &str) -> Vec<char> {
    word.chars().filter(|&c| !joiner(c)).collect()
}

/// Whether a word can be spelled: 2 to 14 letters, and only spaces and
/// joining marks besides.
pub fn spellable(word: &str) -> bool {
    (2..=14).contains(&letters(word).len()) && word.chars().all(|c| joiner(c) || c.is_alphabetic())
}

/// Whether two letters are the same, ignoring case.
pub fn same(a: char, b: char) -> bool {
    a.to_lowercase().eq(b.to_lowercase())
}

/// The example around the word: the text before it and after it.
pub fn blank(example: &str, word: &str) -> Option<(String, String)> {
    let word = word.trim();
    if word.is_empty() {
        return None;
    }
    let lower = word.to_lowercase();
    for (i, _) in example.char_indices() {
        let Some(slice) = example.get(i..i + word.len()) else { continue };
        if slice.to_lowercase() != lower {
            continue;
        }
        let before = example[..i].chars().next_back();
        let after = example[i + word.len()..].chars().next();
        if before.is_some_and(char::is_alphanumeric) || after.is_some_and(char::is_alphanumeric) {
            continue;
        }
        return Some((example[..i].to_string(), example[i + word.len()..].to_string()));
    }
    None
}

/// Whether a word has what a kind of question needs.
pub fn can(kind: Kind, w: &Word) -> bool {
    match kind {
        Kind::Listen => w.audio.is_some(),
        Kind::ToMeaning => !w.meaning.is_empty(),
        Kind::ToWord => !w.meaning.is_empty() || w.image.is_some(),
        Kind::Cloze => blank(&w.example, &w.word).is_some(),
        Kind::Spell => spellable(&w.word),
        Kind::Typo => spellable(&w.word) && w.word.chars().filter(char::is_ascii_alphabetic).count() >= 3,
    }
}

/// How to ask a word in a mode. A word without what the mode needs is asked
/// for its meaning instead. The challenge asks a new word for its meaning,
/// and a known one at its weakest skill, finding typos before spelling.
pub fn kind_for(mode: Mode, w: &Word, state: &WordState, rng: &mut Rng) -> Kind {
    let fallback = if can(Kind::ToMeaning, w) { Kind::ToMeaning } else { Kind::ToWord };
    let meaning = if rng.below(2) == 0 { Kind::ToMeaning } else { Kind::ToWord };
    let wanted = match mode {
        Mode::Dictation => Kind::Spell,
        Mode::Meaning => meaning,
        Mode::Listen => Kind::Listen,
        Mode::Cloze => Kind::Cloze,
        Mode::Typo => Kind::Typo,
        Mode::Mixed => {
            if !state.seen() {
                return fallback;
            }
            let mut best: Option<(f32, Kind)> = None;
            for skill in Skill::ALL {
                let kind = match skill {
                    Skill::Hear => Kind::Listen,
                    Skill::Meaning => meaning,
                    Skill::Use => Kind::Cloze,
                    Skill::Spell if state.card.reps < 2 => Kind::Typo,
                    Skill::Spell => Kind::Spell,
                };
                if !can(kind, w) {
                    continue;
                }
                let score = state.skill_score(skill) + rng.below(100) as f32 * 0.001;
                if best.is_none_or(|(b, _)| score < b) {
                    best = Some((score, kind));
                }
            }
            return best.map_or(fallback, |b| b.1);
        }
    };
    if can(wanted, w) {
        wanted
    } else if can(Kind::ToWord, w) && mode == Mode::Meaning {
        Kind::ToWord
    } else {
        fallback
    }
}

/// A word with one letter wrong.
#[derive(Clone, Debug, PartialEq)]
pub struct Typo {
    pub shown: Vec<char>,
    /// Where the wrong letter is.
    pub at: usize,
    /// Letters to put right with, one of them right.
    pub choices: Vec<char>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub word: WordRef,
    pub kind: Kind,
    /// For choosing: the words whose meaning or spelling is shown.
    pub options: Vec<WordRef>,
    pub answer: usize,
    pub typo: Option<Typo>,
}

pub const OPTIONS: usize = 4;

fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.to_lowercase().chars().collect();
    let b: Vec<char> = b.to_lowercase().chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            cur.push((prev[j] + (ca != cb) as usize).min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[b.len()]
}

/// A question about `r`. Wrong options come from its lesson, then from other
/// lessons of its language; they never share its spelling or meaning, and
/// when the word is heard or picked by spelling they look alike.
pub fn question(lessons: &[Lesson], r: WordRef, kind: Kind, rng: &mut Rng) -> Question {
    let target = word(lessons, r);
    if matches!(kind, Kind::Spell | Kind::Typo) {
        let typo = if kind == Kind::Typo { make_typo(&target.word, rng) } else { None };
        let kind = if typo.is_none() { Kind::Spell } else { kind };
        return Question { word: r, kind, options: vec![r], answer: 0, typo };
    }
    let lesson = &lessons[r.lesson];
    let mut pool: Vec<WordRef> =
        (0..lesson.words.len()).filter(|&n| n != r.word).map(|word| WordRef { lesson: r.lesson, word }).collect();
    rng.shuffle(&mut pool);
    if matches!(kind, Kind::Listen | Kind::ToWord) {
        pool.sort_by_key(|&o| distance(&target.word, &word(lessons, o).word));
        let head = pool.len().min(6);
        rng.shuffle(&mut pool[..head]);
    }
    let mut more: Vec<WordRef> = lessons
        .iter()
        .enumerate()
        .filter(|&(l, other)| l != r.lesson && other.target == lesson.target)
        .flat_map(|(l, other)| (0..other.words.len()).map(move |word| WordRef { lesson: l, word }))
        .collect();
    rng.shuffle(&mut more);
    pool.extend(more);
    let mut options = vec![r];
    for o in pool {
        if options.len() >= OPTIONS {
            break;
        }
        let w = word(lessons, o);
        if kind == Kind::ToMeaning && w.meaning.is_empty() {
            continue;
        }
        let clash = options.iter().any(|&p| {
            let p = word(lessons, p);
            p.id == w.id || p.word.eq_ignore_ascii_case(&w.word) || (!w.meaning.is_empty() && p.meaning == w.meaning)
        });
        if !clash {
            options.push(o);
        }
    }
    let answer = rng.below(options.len());
    options.swap(0, answer);
    Question { word: r, kind, options, answer, typo: None }
}

/// Letters easily written for `c`.
fn confusions(c: char) -> &'static str {
    match c {
        'a' => "eou",
        'e' => "aio",
        'i' => "eya",
        'o' => "aue",
        'u' => "oav",
        'y' => "ie",
        'b' => "dpv",
        'd' => "bt",
        'p' => "bq",
        'q' => "pg",
        'm' => "nw",
        'n' => "mh",
        'c' => "ks",
        'k' => "cg",
        's' => "cz",
        'g' => "jq",
        'j' => "gi",
        'f' => "vp",
        'v' => "fw",
        'w' => "vu",
        't' => "dl",
        'l' => "ri",
        'r' => "ln",
        'h' => "nk",
        'x' => "ks",
        'z' => "sx",
        _ => "aeiou",
    }
}

/// `word` with one letter, never the first, swapped for one easily
/// confused with it.
pub fn make_typo(word: &str, rng: &mut Rng) -> Option<Typo> {
    let chars: Vec<char> = word.chars().collect();
    let spots: Vec<usize> = (0..chars.len()).filter(|&i| chars[i].is_ascii_alphabetic()).collect();
    if spots.len() < 3 {
        return None;
    }
    let at = spots[1 + rng.below(spots.len() - 1)];
    let right = chars[at];
    let lower = right.to_ascii_lowercase();
    let case = |c: char| if right.is_ascii_uppercase() { c.to_ascii_uppercase() } else { c };
    let near: Vec<char> = confusions(lower).chars().filter(|&c| c != lower).collect();
    let wrong = case(near[rng.below(near.len())]);
    let mut shown = chars;
    shown[at] = wrong;
    let mut others: Vec<char> = Vec::new();
    for c in confusions(lower).chars().chain("aeioustrnl".chars()).map(case) {
        if c != right && c != wrong && !others.contains(&c) {
            others.push(c);
        }
    }
    rng.shuffle(&mut others);
    let mut choices = vec![right];
    choices.extend(others.into_iter().take(3));
    rng.shuffle(&mut choices);
    Some(Typo { shown, at, choices })
}

/// Tiles for spelling `word`: its letters and `spare` that are not in it,
/// shuffled out of order.
pub fn bank(word: &str, spare: usize, rng: &mut Rng) -> Vec<char> {
    let answer = letters(word);
    let upper = answer.iter().any(|c| c.is_uppercase()) && answer.iter().all(|c| !c.is_lowercase());
    let mut pool: Vec<char> = ('a'..='z')
        .map(|c| if upper { c.to_ascii_uppercase() } else { c })
        .filter(|&c| !answer.iter().any(|&a| same(a, c)))
        .collect();
    rng.shuffle(&mut pool);
    let mut tiles = answer.clone();
    tiles.extend(pool.into_iter().take(spare));
    for _ in 0..8 {
        rng.shuffle(&mut tiles);
        if tiles[..answer.len()] != answer[..] {
            break;
        }
    }
    tiles
}

/// How much a combo of right answers in a row multiplies the score by.
pub fn multiplier(combo: u32) -> f32 {
    match combo {
        0..=2 => 1.0,
        3..=5 => 1.5,
        6..=9 => 2.0,
        _ => 3.0,
    }
}

/// Points for a right answer: 100, up to 50 more for time to spare,
/// multiplied by the combo, halved after a hint.
pub fn points(combo: u32, time_left: Option<f32>, hinted: bool) -> u32 {
    let bonus = time_left.map_or(0.0, |f| 50.0 * f.clamp(0.0, 1.0));
    let p = ((100.0 + bonus) * multiplier(combo)).round() as u32;
    if hinted {
        p / 2
    } else {
        p
    }
}

/// Stars for a level: none when lost; three for 90% right the first time,
/// two for 70%, else one.
pub fn stars(right: usize, total: usize, cleared: bool) -> u8 {
    if !cleared || total == 0 {
        return 0;
    }
    let accuracy = right as f32 / total as f32;
    if accuracy >= 0.9 {
        3
    } else if accuracy >= 0.7 {
        2
    } else {
        1
    }
}

/// The grade an answer gives the memory curve. Recognising a word among
/// options is never easy; recalling it quickly is.
pub fn grade(right: bool, hinted: bool, seconds: f32, kind: Kind, letters: usize) -> Grade {
    if !right {
        return Grade::Again;
    }
    if hinted {
        return Grade::Hard;
    }
    let quick = match kind {
        Kind::Spell => 2.0 + 0.8 * letters as f32,
        Kind::Typo | Kind::Cloze => 6.0,
        _ => 4.0,
    };
    if seconds > quick * 3.0 {
        Grade::Hard
    } else if seconds <= quick && matches!(kind, Kind::Spell | Kind::Typo) {
        Grade::Easy
    } else {
        Grade::Good
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::Curve;
    use crate::lesson::{self, tests::write};

    fn library(name: &str) -> (std::path::PathBuf, Vec<Lesson>) {
        let root = std::env::temp_dir().join(format!("wordbook-game-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        write(&root, "pep/u04", &[("duck", "鸭子"), ("pig", "猪"), ("hog", "猪"), ("cat", "猫"), ("ice cream", "冰淇淋")]);
        write(&root, "pep/u05", &[("red", "红色"), ("blue", "蓝色")]);
        let lessons = lesson::scan(&root);
        (root, lessons)
    }

    fn words(mut refs: Vec<WordRef>) -> Vec<(usize, usize)> {
        refs.sort_by_key(|r| (r.lesson, r.word));
        refs.into_iter().map(|r| (r.lesson, r.word)).collect()
    }

    #[test]
    fn levels_take_due_words_then_new() {
        let (root, lessons) = library("pick");
        let mut p = Progress::open(&root.join("save"), Curve::Ebbinghaus).unwrap();
        p.record("en.duck.x", "pep/u04", Skill::Meaning, Grade::Good, "mixed", 0, 100).unwrap();
        p.record("en.pig.x", "pep/u04", Skill::Meaning, Grade::Again, "mixed", 0, 100).unwrap();
        let rng = &mut Rng::new(1);
        let pick = |size, new_left, rng: &mut Rng| pick(&lessons, Scope::Unit, Some(0), &p, 100, size, new_left, rng);
        assert_eq!(words(pick(2, 1, rng)), [(0, 1), (0, 2)], "the missed word, then one new");
        assert_eq!(words(pick(3, 1, rng)), [(0, 0), (0, 1), (0, 2)], "then words not due");
        assert_eq!(words(pick(9, 0, rng)).len(), 5, "new words fill a level past the day's limit");
        let review = scope_words(&lessons, Scope::Review, None, &p, 101);
        assert_eq!(words(review), [(0, 0), (0, 1)]);
        assert_eq!(words(scope_words(&lessons, Scope::Mistakes, None, &p, 101)), [(0, 1)]);
        assert_eq!(scope_words(&lessons, Scope::All, None, &p, 101).len(), 7);
        assert!(scope_words(&lessons, Scope::Unit, None, &p, 101).is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn kinds_follow_what_a_word_has() {
        let (root, lessons) = library("kind");
        let rng = &mut Rng::new(2);
        let (duck, pig) = (&lessons[0].words[0], &lessons[0].words[1]);
        let new = WordState::default();
        assert_eq!(kind_for(Mode::Dictation, duck, &new, rng), Kind::Spell);
        assert_eq!(kind_for(Mode::Listen, duck, &new, rng), Kind::Listen);
        assert_eq!(kind_for(Mode::Listen, pig, &new, rng), Kind::ToMeaning, "pig has no recording");
        assert_eq!(kind_for(Mode::Cloze, duck, &new, rng), Kind::Cloze);
        assert_eq!(kind_for(Mode::Mixed, duck, &new, rng), Kind::ToMeaning);
        let mut known = WordState::default();
        known.answer(Curve::Ebbinghaus, Skill::Meaning, Grade::Good, 1);
        known.answer(Curve::Ebbinghaus, Skill::Hear, Grade::Good, 1);
        known.answer(Curve::Ebbinghaus, Skill::Use, Grade::Good, 1);
        assert_eq!(kind_for(Mode::Mixed, duck, &known, rng), Kind::Typo, "spelling is weakest; typos come first");
        known.answer(Curve::Ebbinghaus, Skill::Meaning, Grade::Good, 2);
        assert_eq!(kind_for(Mode::Mixed, duck, &known, rng), Kind::Spell, "after two reviews, spell it whole");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn options_have_one_right_answer() {
        let (root, lessons) = library("question");
        let rng = &mut Rng::new(3);
        let pig = WordRef { lesson: 0, word: 1 };
        for kind in [Kind::ToMeaning, Kind::ToWord, Kind::Listen, Kind::Cloze] {
            for _ in 0..30 {
                let q = question(&lessons, pig, kind, rng);
                assert_eq!(q.options[q.answer], pig);
                assert_eq!(q.options.len(), OPTIONS);
                assert!(!q.options.contains(&WordRef { lesson: 0, word: 2 }), "hog means the same");
            }
        }
        let spell = question(&lessons, WordRef { lesson: 0, word: 4 }, Kind::Typo, rng);
        assert_eq!(spell.kind, Kind::Typo);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn makes_blanks_typos_and_tiles() {
        assert_eq!(blank("The Duck is here.", "duck"), Some(("The ".into(), " is here.".into())));
        assert_eq!(blank("Two ducks.", "duck"), None);
        assert_eq!(blank("I like ice cream!", "ice cream"), Some(("I like ".into(), "!".into())));
        assert!(spellable("ice cream") && spellable("l'eau") && !spellable("a") && !spellable("R2-D2"));
        let rng = &mut Rng::new(4);
        for _ in 0..50 {
            let t = make_typo("elephant", rng).unwrap();
            let word: Vec<char> = "elephant".chars().collect();
            assert!(t.at > 0 && t.shown[t.at] != word[t.at]);
            assert_eq!(t.shown.iter().zip(&word).filter(|(a, b)| a != b).count(), 1);
            assert_eq!(t.choices.len(), 4);
            assert!(t.choices.contains(&word[t.at]) && !t.choices.contains(&t.shown[t.at]));
        }
        assert!(make_typo("ox", rng).is_none());
        let tiles = bank("ice cream", 2, rng);
        assert_eq!(tiles.len(), 10);
        assert_eq!(tiles.iter().filter(|c| !"icecream".contains(**c)).count(), 2);
    }

    #[test]
    fn scores_and_grades() {
        assert_eq!(points(1, None, false), 100);
        assert_eq!(points(3, Some(1.0), false), 225);
        assert_eq!(points(12, Some(0.5), true), 187);
        assert_eq!((stars(9, 10, true), stars(7, 10, true), stars(2, 10, true), stars(10, 10, false)), (3, 2, 1, 0));
        assert_eq!(grade(false, false, 1.0, Kind::Spell, 4), Grade::Again);
        assert_eq!(grade(true, true, 1.0, Kind::Spell, 4), Grade::Hard);
        assert_eq!(grade(true, false, 3.0, Kind::Spell, 4), Grade::Easy);
        assert_eq!(grade(true, false, 2.0, Kind::ToMeaning, 4), Grade::Good);
        assert_eq!(grade(true, false, 30.0, Kind::ToMeaning, 4), Grade::Hard);
    }
}
