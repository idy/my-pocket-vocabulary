//! Deterministic English phonics engine: compound-root splitting, syllable
//! division, vowel-team / digraph / magic-e coloring, and compact rule tags.
//! Works offline for every English word without a dictionary, while letting
//! `lesson.json` optionally supply manual `phonics` overrides for irregulars.

use crate::i18n::{lang, Lang};
use crate::lesson::PhonicsOverride;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Consonant,
    Vowel,
    /// Vowel team or r-controlled vowel (`ee`, `ea`, `ai`, `oo`, `air`, `er`, `or`, ...).
    VowelTeam,
    /// Consonant digraph (`sh`, `ch`, `th`, `ph`, `wh`, `ck`, `ng`, `nk`, `qu`).
    Digraph,
    /// The vowel of a split digraph (`a_e`, `e_e`, `i_e`, `o_e`, `u_e`).
    MagicVowel,
    /// The silent `e` of a split digraph.
    MagicE,
    /// Digits, punctuation, apostrophes, hyphens.
    Punct,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chunk {
    pub text: String,
    pub kind: Kind,
    /// Links a `MagicVowel` and its matching `MagicE` within the word.
    pub magic_pair: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    Dot,
    Space,
    Hyphen,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    pub en: String,
    pub zh: String,
}

impl Tag {
    pub fn label(&self) -> &str {
        match lang() {
            Lang::Zh => &self.zh,
            Lang::En => &self.en,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Phonics {
    pub syllables: Vec<Vec<Chunk>>,
    /// Separator placed before `syllables[i + 1]`; length is `syllables.len().saturating_sub(1)`.
    pub joins: Vec<Join>,
    pub tags: Vec<Tag>,
}

impl Phonics {
    /// Joins all syllable texts with `·` inside words, spaces between words, and `-` for hyphens.
    pub fn dotted(&self) -> String {
        let mut out = String::new();
        for (i, syl) in self.syllables.iter().enumerate() {
            if i > 0 {
                match self.joins.get(i - 1).copied().unwrap_or(Join::Dot) {
                    Join::Dot => out.push('·'),
                    Join::Space => out.push(' '),
                    Join::Hyphen => out.push('-'),
                }
            }
            for ch in syl {
                out.push_str(&ch.text);
            }
        }
        out
    }

    /// Reconstructs the original word/phrase without syllable dots.
    pub fn plain(&self) -> String {
        let mut out = String::new();
        for (i, syl) in self.syllables.iter().enumerate() {
            if i > 0 {
                match self.joins.get(i - 1).copied().unwrap_or(Join::Dot) {
                    Join::Dot => {}
                    Join::Space => out.push(' '),
                    Join::Hyphen => out.push('-'),
                }
            }
            for ch in syl {
                out.push_str(&ch.text);
            }
        }
        out
    }

    /// Plain text of each syllable.
    pub fn syllable_texts(&self) -> Vec<String> {
        self.syllables.iter().map(|syl| syl.iter().map(|c| c.text.as_str()).collect::<String>()).collect()
    }
}

/// High-frequency elementary school compound words split into their roots
/// before syllabification so internal magic-e and vowel teams stay intact
/// (e.g. `notebook` -> `note·book`, `skateboard` -> `skate·board`).
const COMPOUNDS: &[(&str, &[&str])] = &[
    ("afternoon", &["after", "noon"]),
    ("airplane", &["air", "plane"]),
    ("airport", &["air", "port"]),
    ("anyone", &["any", "one"]),
    ("anything", &["any", "thing"]),
    ("anywhere", &["any", "where"]),
    ("armchair", &["arm", "chair"]),
    ("backpack", &["back", "pack"]),
    ("baseball", &["base", "ball"]),
    ("basketball", &["basket", "ball"]),
    ("bathroom", &["bath", "room"]),
    ("because", &["be", "cause"]),
    ("bedroom", &["bed", "room"]),
    ("bedtime", &["bed", "time"]),
    ("before", &["be", "fore"]),
    ("behind", &["be", "hind"]),
    ("beside", &["be", "side"]),
    ("between", &["be", "tween"]),
    ("birthday", &["birth", "day"]),
    ("blackbird", &["black", "bird"]),
    ("blackboard", &["black", "board"]),
    ("blueberry", &["blue", "berry"]),
    ("bluebird", &["blue", "bird"]),
    ("bookcase", &["book", "case"]),
    ("bookmark", &["book", "mark"]),
    ("bookshelf", &["book", "shelf"]),
    ("bookshop", &["book", "shop"]),
    ("bookstore", &["book", "store"]),
    ("breakfast", &["break", "fast"]),
    ("butterfly", &["butter", "fly"]),
    ("chessboard", &["chess", "board"]),
    ("classmate", &["class", "mate"]),
    ("classroom", &["class", "room"]),
    ("crosswalk", &["cross", "walk"]),
    ("cupboard", &["cup", "board"]),
    ("cupcake", &["cup", "cake"]),
    ("dartboard", &["dart", "board"]),
    ("daytime", &["day", "time"]),
    ("diningroom", &["dining", "room"]),
    ("doorbell", &["door", "bell"]),
    ("doormat", &["door", "mat"]),
    ("downstairs", &["down", "stairs"]),
    ("dragonfly", &["dragon", "fly"]),
    ("earache", &["ear", "ache"]),
    ("earphone", &["ear", "phone"]),
    ("earthquake", &["earth", "quake"]),
    ("earthworm", &["earth", "worm"]),
    ("everyday", &["every", "day"]),
    ("everyone", &["every", "one"]),
    ("everything", &["every", "thing"]),
    ("everywhere", &["every", "where"]),
    ("eyebrow", &["eye", "brow"]),
    ("eyelash", &["eye", "lash"]),
    ("farmhouse", &["farm", "house"]),
    ("fingernail", &["finger", "nail"]),
    ("firefighter", &["fire", "fighter"]),
    ("firefly", &["fire", "fly"]),
    ("fireman", &["fire", "man"]),
    ("firework", &["fire", "work"]),
    ("fisherman", &["fisher", "man"]),
    ("flashlight", &["flash", "light"]),
    ("football", &["foot", "ball"]),
    ("footballer", &["foot", "baller"]),
    ("footprint", &["foot", "print"]),
    ("footstep", &["foot", "step"]),
    ("goalkeeper", &["goal", "keeper"]),
    ("goldfish", &["gold", "fish"]),
    ("grandfather", &["grand", "father"]),
    ("grandma", &["grand", "ma"]),
    ("grandmother", &["grand", "mother"]),
    ("grandpa", &["grand", "pa"]),
    ("grandparent", &["grand", "parent"]),
    ("grasshopper", &["grass", "hopper"]),
    ("greenhouse", &["green", "house"]),
    ("hairbrush", &["hair", "brush"]),
    ("haircut", &["hair", "cut"]),
    ("handbag", &["hand", "bag"]),
    ("headache", &["head", "ache"]),
    ("headphone", &["head", "phone"]),
    ("hedgehog", &["hedge", "hog"]),
    ("homework", &["home", "work"]),
    ("hotdog", &["hot", "dog"]),
    ("housework", &["house", "work"]),
    ("inside", &["in", "side"]),
    ("into", &["in", "to"]),
    ("jellyfish", &["jelly", "fish"]),
    ("keyboard", &["key", "board"]),
    ("ladybird", &["lady", "bird"]),
    ("ladybug", &["lady", "bug"]),
    ("lighthouse", &["light", "house"]),
    ("livingroom", &["living", "room"]),
    ("lunchbox", &["lunch", "box"]),
    ("lunchtime", &["lunch", "time"]),
    ("maybe", &["may", "be"]),
    ("milkman", &["milk", "man"]),
    ("milkshake", &["milk", "shake"]),
    ("moonlight", &["moon", "light"]),
    ("newspaper", &["news", "paper"]),
    ("nightmare", &["night", "mare"]),
    ("notebook", &["note", "book"]),
    ("onto", &["on", "to"]),
    ("outside", &["out", "side"]),
    ("pancake", &["pan", "cake"]),
    ("peacock", &["pea", "cock"]),
    ("pineapple", &["pine", "apple"]),
    ("playground", &["play", "ground"]),
    ("playtime", &["play", "time"]),
    ("policeman", &["police", "man"]),
    ("popcorn", &["pop", "corn"]),
    ("postcard", &["post", "card"]),
    ("postman", &["post", "man"]),
    ("railroad", &["rail", "road"]),
    ("railway", &["rail", "way"]),
    ("rainbow", &["rain", "bow"]),
    ("raincoat", &["rain", "coat"]),
    ("raindrop", &["rain", "drop"]),
    ("rainforest", &["rain", "forest"]),
    ("restroom", &["rest", "room"]),
    ("rollerblade", &["roller", "blade"]),
    ("roommate", &["room", "mate"]),
    ("sandwich", &["sand", "wich"]),
    ("schoolbag", &["school", "bag"]),
    ("seafood", &["sea", "food"]),
    ("seahorse", &["sea", "horse"]),
    ("seashore", &["sea", "shore"]),
    ("seaside", &["sea", "side"]),
    ("sidewalk", &["side", "walk"]),
    ("silkworm", &["silk", "worm"]),
    ("skateboard", &["skate", "board"]),
    ("skateboarder", &["skate", "boarder"]),
    ("smartphone", &["smart", "phone"]),
    ("snowball", &["snow", "ball"]),
    ("snowboard", &["snow", "board"]),
    ("snowflake", &["snow", "flake"]),
    ("snowman", &["snow", "man"]),
    ("snowstorm", &["snow", "storm"]),
    ("someone", &["some", "one"]),
    ("something", &["some", "thing"]),
    ("sometime", &["some", "time"]),
    ("somewhere", &["some", "where"]),
    ("spaceship", &["space", "ship"]),
    ("spotlight", &["spot", "light"]),
    ("starfish", &["star", "fish"]),
    ("starlight", &["star", "light"]),
    ("stomachache", &["stomach", "ache"]),
    ("storybook", &["story", "book"]),
    ("strawberry", &["straw", "berry"]),
    ("subway", &["sub", "way"]),
    ("sunflower", &["sun", "flower"]),
    ("sunglass", &["sun", "glass"]),
    ("sunrise", &["sun", "rise"]),
    ("sunset", &["sun", "set"]),
    ("sunshine", &["sun", "shine"]),
    ("supermarket", &["super", "market"]),
    ("surfboard", &["surf", "board"]),
    ("swimsuit", &["swim", "suit"]),
    ("teacup", &["tea", "cup"]),
    ("teammate", &["team", "mate"]),
    ("teapot", &["tea", "pot"]),
    ("telephone", &["tele", "phone"]),
    ("textbook", &["text", "book"]),
    ("thunderstorm", &["thunder", "storm"]),
    ("today", &["to", "day"]),
    ("tomorrow", &["to", "mor", "row"]),
    ("tonight", &["to", "night"]),
    ("toothache", &["tooth", "ache"]),
    ("toothbrush", &["tooth", "brush"]),
    ("toothpaste", &["tooth", "paste"]),
    ("treehouse", &["tree", "house"]),
    ("upstairs", &["up", "stairs"]),
    ("volleyball", &["volley", "ball"]),
    ("washroom", &["wash", "room"]),
    ("waterfall", &["water", "fall"]),
    ("watermelon", &["water", "melon"]),
    ("weekday", &["week", "day"]),
    ("weekend", &["week", "end"]),
    ("wheelchair", &["wheel", "chair"]),
    ("whiteboard", &["white", "board"]),
    ("within", &["with", "in"]),
    ("without", &["with", "out"]),
    ("workbook", &["work", "book"]),
];

const VOWEL_TEAMS_3: &[&str] = &["igh", "air", "ear", "eer"];
const VOWEL_TEAMS_2: &[&str] =
    &["ee", "ea", "ai", "ay", "oa", "ow", "oo", "ou", "oi", "oy", "au", "aw", "ew", "ie", "ue", "ui", "ey"];
const R_VOWELS: &[&str] = &["ar", "er", "ir", "or", "ur"];
const DIGRAPHS: &[&str] = &["sh", "ch", "th", "ph", "wh", "ck", "ng", "nk", "qu"];
const ONSET_DIGRAPHS: &[&str] = &["sh", "ch", "th", "ph", "wh", "qu"];
const CODA_DIGRAPHS: &[&str] = &["ck", "ng", "nk"];
const ONSET_BLENDS: &[&str] =
    &["bl", "br", "cl", "cr", "dr", "fl", "fr", "gl", "gr", "pl", "pr", "sk", "sl", "sm", "sn", "sp", "st", "sw", "tr"];

/// Syllables ending in `<V><C>e` that are irregular / not magic-e.
const MAGIC_E_EXCEPTIONS: &[&str] =
    &["are", "come", "done", "give", "gone", "have", "live", "love", "none", "one", "some", "were"];

fn is_vowel(b: u8) -> bool {
    matches!(b, b'a' | b'e' | b'i' | b'o' | b'u')
}

fn is_vowel_or_y(b: u8) -> bool {
    is_vowel(b) || b == b'y'
}

/// Analyzes an English word or phrase, applying an optional manual override from `lesson.json`.
pub fn analyze(word: &str, manual: Option<&PhonicsOverride>) -> Phonics {
    let mut syllables: Vec<Vec<Chunk>> = Vec::new();
    let mut joins: Vec<Join> = Vec::new();
    let mut tags: Vec<Tag> = Vec::new();
    let mut next_magic: u8 = 0;

    if let Some(ov) = manual {
        if let Some(tip) = ov.tip.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            push_tag(&mut tags, tip.to_string(), tip.to_string());
        }
        if !ov.syllables.is_empty() {
            for (i, raw) in ov.syllables.iter().enumerate() {
                if i > 0 {
                    joins.push(Join::Dot);
                }
                let chunks = colorize_syllable(raw, &mut next_magic, &mut tags);
                syllables.push(chunks);
            }
            finalize_tags(&mut syllables, &joins, &mut tags);
            return Phonics { syllables, joins, tags };
        }
    }

    let trimmed = word.trim();
    if trimmed.is_empty() {
        return Phonics { syllables, joins, tags };
    }

    // Split by whitespace into words, preserving hyphens inside words.
    let space_words: Vec<&str> = trimmed.split_whitespace().collect();
    for (wi, token) in space_words.iter().enumerate() {
        if wi > 0 && !syllables.is_empty() {
            joins.push(Join::Space);
        }
        let hyphen_parts: Vec<&str> = token.split('-').collect();
        for (hi, part) in hyphen_parts.iter().enumerate() {
            if hi > 0 && !syllables.is_empty() {
                joins.push(Join::Hyphen);
            }
            if part.is_empty() {
                continue;
            }
            let raw_syls = split_token(part);
            for (si, syl) in raw_syls.iter().enumerate() {
                if si > 0 {
                    joins.push(Join::Dot);
                }
                let chunks = colorize_syllable(syl, &mut next_magic, &mut tags);
                syllables.push(chunks);
            }
        }
    }

    finalize_tags(&mut syllables, &joins, &mut tags);
    Phonics { syllables, joins, tags }
}

fn finalize_tags(syllables: &mut [Vec<Chunk>], joins: &[Join], tags: &mut Vec<Tag>) {
    // Count syllables of the main word (or total syllables across a short phrase).
    let n = syllables.len();
    let has_magic = syllables.iter().any(|s| s.iter().any(|c| matches!(c.kind, Kind::MagicVowel | Kind::MagicE)));
    let has_alpha = syllables.iter().any(|s| s.iter().any(|c| c.text.chars().any(|ch| ch.is_ascii_alphabetic())));
    let multi_word = joins.contains(&Join::Space);

    // Put syllable count ahead of feature tags (right after any manual tip), when informative.
    if has_alpha && !multi_word && (n >= 2 || has_magic || tags.is_empty()) {
        let count_tag = Tag { en: if n == 1 { "1 syl".into() } else { format!("{n} syl") }, zh: format!("{n} 音节") };
        // Keep manual tip (if any) at index 0; insert syllable count at index 0 if no manual tip.
        if !tags.iter().any(|t| t.zh == count_tag.zh) {
            let insert_at = usize::from(tags.first().is_some_and(|t| {
                !t.en.ends_with("team")
                    && !t.en.ends_with("digraph")
                    && !t.en.ends_with("r-vowel")
                    && !t.en.starts_with("magic ")
                    && t.en != "soft c"
            }));
            tags.insert(insert_at.min(tags.len()), count_tag);
        }
    }

    // Check for soft c (c followed by e/i/y) if we still have room in the 3-tag budget.
    if tags.len() < 3 {
        let joined: String =
            syllables.iter().flat_map(|s| s.iter().map(|c| c.text.as_str())).collect::<String>().to_ascii_lowercase();
        let bytes = joined.as_bytes();
        let has_soft_c = bytes.windows(2).enumerate().any(|(i, w)| {
            w[0] == b'c' && matches!(w[1], b'e' | b'i' | b'y') && !(i > 0 && bytes[i - 1] == b's')
            // skip `sc` like scissors/science? actually science has soft c, scissors has silent c
        });
        if has_soft_c {
            push_tag(tags, "soft c".into(), "软音 c".into());
        }
    }

    tags.truncate(3);
}

fn push_tag(tags: &mut Vec<Tag>, en: String, zh: String) {
    if !tags.iter().any(|t| t.en == en && t.zh == zh) {
        tags.push(Tag { en, zh });
    }
}

/// Splits one non-whitespace, non-hyphen token into syllable slices preserving exact characters.
fn split_token(token: &str) -> Vec<String> {
    // Strip leading/trailing non-ASCII-alpha punctuation, syllabify the core if pure ASCII alpha.
    let bytes = token.as_bytes();
    let start = bytes.iter().position(|b| b.is_ascii_alphabetic()).unwrap_or(bytes.len());
    let end = bytes.iter().rposition(|b| b.is_ascii_alphabetic()).map_or(start, |i| i + 1);
    if start >= end {
        return vec![token.to_string()];
    }
    let prefix = &token[..start];
    let core = &token[start..end];
    let suffix = &token[end..];

    // If the core contains internal non-alpha (e.g. apostrophe in "don't", "o'clock", "1950s"),
    // leave it intact as one syllable so we never break contractions or numbers awkwardly.
    if !core.bytes().all(|b| b.is_ascii_alphabetic()) {
        return vec![token.to_string()];
    }

    let mut syls = split_alpha(core);
    if let Some(first) = syls.first_mut() {
        first.insert_str(0, prefix);
    }
    if let Some(last) = syls.last_mut() {
        last.push_str(suffix);
    }
    syls
}

/// Splits a pure ASCII-alphabetic word into syllables, preserving original letter casing.
fn split_alpha(word: &str) -> Vec<String> {
    let lower = word.to_ascii_lowercase();
    if lower.len() <= 3 {
        return vec![word.to_string()];
    }

    // 1. Compound word root lookup (also handles regular plural `-s` and `-es` on `sunglasses`).
    if let Some(parts) = lookup_compound(&lower) {
        let mut out = Vec::new();
        let mut offset = 0;
        for part in parts {
            let slice = &word[offset..offset + part.len()];
            offset += part.len();
            out.extend(split_alpha_simple(slice));
        }
        return out;
    }

    split_alpha_simple(word)
}

fn lookup_compound(lower: &str) -> Option<Vec<String>> {
    if let Ok(idx) = COMPOUNDS.binary_search_by_key(&lower, |(k, _)| *k) {
        return Some(COMPOUNDS[idx].1.iter().map(|s| (*s).to_string()).collect());
    }
    if let Some(stem) = lower.strip_suffix('s') {
        if let Ok(idx) = COMPOUNDS.binary_search_by_key(&stem, |(k, _)| *k) {
            let mut parts: Vec<String> = COMPOUNDS[idx].1.iter().map(|s| (*s).to_string()).collect();
            if let Some(last) = parts.last_mut() {
                last.push('s');
            }
            return Some(parts);
        }
    }
    if let Some(stem) = lower.strip_suffix("es") {
        if let Ok(idx) = COMPOUNDS.binary_search_by_key(&stem, |(k, _)| *k) {
            let mut parts: Vec<String> = COMPOUNDS[idx].1.iter().map(|s| (*s).to_string()).collect();
            if let Some(last) = parts.last_mut() {
                last.push_str("es");
            }
            return Some(parts);
        }
    }
    None
}

/// Core syllabifier for a single root word (pure ASCII alpha, preserving case).
fn split_alpha_simple(word: &str) -> Vec<String> {
    let lower = word.to_ascii_lowercase();
    let b = lower.as_bytes();
    let len = b.len();
    if len <= 3 {
        return vec![word.to_string()];
    }

    // Collect vowel nuclei as byte ranges (start, end).
    let mut nuclei: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < len {
        // `qu` is a consonant digraph; its `u` is not a vowel nucleus.
        if b[i] == b'q' && b.get(i + 1) == Some(&b'u') {
            i += 2;
            continue;
        }
        // 3-letter vowel teams (`igh`, `air`, `ear`, `eer`).
        if i + 3 <= len {
            let s3 = &lower[i..i + 3];
            let next_vowel = b.get(i + 3).is_some_and(|&c| is_vowel_or_y(c));
            if s3 == "igh" || (matches!(s3, "air" | "ear" | "eer") && !next_vowel) {
                nuclei.push((i, i + 3));
                i += 3;
                continue;
            }
        }
        // 2-letter vowel teams.
        if i + 2 <= len {
            let s2 = &lower[i..i + 2];
            if VOWEL_TEAMS_2.contains(&s2) {
                nuclei.push((i, i + 2));
                i += 2;
                continue;
            }
            // r-controlled vowels only when not immediately followed by a vowel.
            if R_VOWELS.contains(&s2) && !b.get(i + 2).is_some_and(|&c| is_vowel_or_y(c)) {
                nuclei.push((i, i + 2));
                i += 2;
                continue;
            }
        }
        // Single vowel or syllabic `y`.
        if is_vowel(b[i]) || (b[i] == b'y' && i > 0 && !b.get(i + 1).is_some_and(|&c| is_vowel(c))) {
            nuclei.push((i, i + 1));
        }
        i += 1;
    }

    if nuclei.len() <= 1 {
        return vec![word.to_string()];
    }

    // Detect consonant + `-le` / `-les` syllable ending (e.g. `ta·ble`, `tem·ple`, `ap·ple`, `pick·les`).
    let ends_c_le = (lower.ends_with("le") && len >= 4 && !is_vowel_or_y(b[len - 3]))
        || (lower.ends_with("les") && len >= 5 && !is_vowel_or_y(b[len - 4]));

    // Drop trailing silent `e` nucleus unless it belongs to `-le`/`-les`.
    if !ends_c_le && nuclei.len() >= 2 {
        let last = *nuclei.last().unwrap();
        let is_final_silent_e = last == (len - 1, len) && b[len - 1] == b'e';
        let is_silent_es = last == (len - 2, len - 1)
            && b[len - 2] == b'e'
            && b[len - 1] == b's'
            && len >= 4
            && matches!(b[len - 3], b'b' | b'd' | b'f' | b'k' | b'l' | b'm' | b'n' | b'p' | b't' | b'v');
        if is_final_silent_e || is_silent_es {
            nuclei.pop();
        }
    }

    if nuclei.len() <= 1 {
        return vec![word.to_string()];
    }

    // Determine split points between consecutive vowel nuclei.
    let mut splits: Vec<usize> = Vec::with_capacity(nuclei.len() - 1);
    for pair_idx in 0..nuclei.len() - 1 {
        let (_, left_end) = nuclei[pair_idx];
        let (right_start, _) = nuclei[pair_idx + 1];
        let is_le_boundary = ends_c_le && pair_idx + 2 == nuclei.len();

        let cluster = &lower[left_end..right_start];
        let split = if is_le_boundary {
            // Pull the single consonant before `le` into the final syllable (`ta·ble`, `tem·ple`),
            // except keep `ck` on the left (`pick·le`).
            let before_l = if lower.ends_with("les") { len - 3 } else { len - 2 };
            if before_l >= 2 && &lower[before_l - 2..before_l] == "ck" {
                before_l
            } else {
                before_l.saturating_sub(1).max(left_end)
            }
        } else {
            choose_cluster_split(cluster, left_end)
        };
        splits.push(split);
    }

    let mut out = Vec::with_capacity(splits.len() + 1);
    let mut start = 0;
    for split in splits {
        if split > start && split < len {
            out.push(word[start..split].to_string());
            start = split;
        }
    }
    out.push(word[start..].to_string());
    out
}

/// Picks the byte offset where a consonant cluster between two vowel nuclei splits.
fn choose_cluster_split(cluster: &str, base: usize) -> usize {
    let k = cluster.len();
    match k {
        0 => base,
        1 => {
            // `x` stays with the preceding vowel (`box·ing`, `tax·i`); all other single consonants start the next syllable.
            if cluster == "x" {
                base + 1
            } else {
                base
            }
        }
        2 => {
            if CODA_DIGRAPHS.contains(&cluster) {
                // `ck`, `ng`, `nk` stay left (`chick·en`, `sing·er`, `monk·ey`).
                base + 2
            } else if ONSET_DIGRAPHS.contains(&cluster) || ONSET_BLENDS.contains(&cluster) {
                // Protected onset digraphs & blends stay right (`el·e·phant`, `ze·bra`).
                base
            } else {
                // Ordinary VCCV split (`vol·ca·no`, `pen·cil`, `scis·sors`, `yel·low`).
                base + 1
            }
        }
        _ => {
            // For 3+ consonants (e.g. `um·brel·la`, `chil·dren`, `mon·ster`, `dol·phin`, `eng·lish`):
            // Keep a trailing protected onset digraph or onset blend together on the right.
            let tail2 = &cluster[k - 2..];
            if ONSET_DIGRAPHS.contains(&tail2) || ONSET_BLENDS.contains(&tail2) {
                return base + (k - 2);
            }
            // Otherwise keep an initial indivisible digraph together on the left.
            let head2 = &cluster[..2];
            if DIGRAPHS.contains(&head2) {
                return base + 2;
            }
            base + 1
        }
    }
}

/// Colors one syllable into `Vec<Chunk>` and records phonics rule tags.
fn colorize_syllable(syl: &str, next_magic: &mut u8, tags: &mut Vec<Tag>) -> Vec<Chunk> {
    let lower = syl.to_ascii_lowercase();
    let b = lower.as_bytes();
    let len = b.len();

    // Detect split-digraph magic e (`a_e`, `e_e`, `i_e`, `o_e`, `u_e`) inside this syllable.
    let magic_positions = detect_magic_e(&lower);
    let magic_id = if let Some((v_idx, _)) = magic_positions {
        let id = *next_magic;
        *next_magic = next_magic.wrapping_add(1);
        let v = b[v_idx] as char;
        push_tag(tags, format!("magic {v}_e"), format!("{v}_e 魔法e"));
        Some(id)
    } else {
        None
    };

    let mut raw: Vec<Chunk> = Vec::new();
    let mut i = 0;
    while i < len {
        if !b[i].is_ascii_alphabetic() {
            let start = i;
            // Advance one UTF-8 char at a time for non-ASCII punctuation safety.
            let ch_len = syl[i..].chars().next().map_or(1, char::len_utf8);
            i += ch_len;
            raw.push(Chunk { text: syl[start..i].to_string(), kind: Kind::Punct, magic_pair: None });
            continue;
        }

        if let (Some((v_idx, e_idx)), Some(pid)) = (magic_positions, magic_id) {
            if i == v_idx {
                raw.push(Chunk { text: syl[i..i + 1].to_string(), kind: Kind::MagicVowel, magic_pair: Some(pid) });
                i += 1;
                continue;
            }
            if i == e_idx {
                raw.push(Chunk { text: syl[i..i + 1].to_string(), kind: Kind::MagicE, magic_pair: Some(pid) });
                i += 1;
                continue;
            }
        }

        // Do not let multi-letter teams consume a magic-e vowel or magic-e itself.
        let hits_magic = |range: std::ops::Range<usize>| {
            magic_positions.is_some_and(|(v, e)| range.contains(&v) || range.contains(&e))
        };

        // 3-letter vowel teams (`igh`, `air`, `ear`, `eer`).
        if i + 3 <= len && !hits_magic(i..i + 3) {
            let s3 = &lower[i..i + 3];
            let next_vowel = b.get(i + 3).is_some_and(|&c| is_vowel_or_y(c));
            if s3 == "igh" || (VOWEL_TEAMS_3.contains(&s3) && !next_vowel) {
                push_tag(tags, format!("{s3} team"), format!("{s3} 元音组合"));
                raw.push(Chunk { text: syl[i..i + 3].to_string(), kind: Kind::VowelTeam, magic_pair: None });
                i += 3;
                continue;
            }
        }

        // 2-letter vowel teams.
        if i + 2 <= len && !hits_magic(i..i + 2) {
            let s2 = &lower[i..i + 2];
            if VOWEL_TEAMS_2.contains(&s2) {
                push_tag(tags, format!("{s2} team"), format!("{s2} 元音组合"));
                raw.push(Chunk { text: syl[i..i + 2].to_string(), kind: Kind::VowelTeam, magic_pair: None });
                i += 2;
                continue;
            }
            if R_VOWELS.contains(&s2) && !b.get(i + 2).is_some_and(|&c| is_vowel_or_y(c)) {
                push_tag(tags, format!("{s2} r-vowel"), format!("{s2} r控元音"));
                raw.push(Chunk { text: syl[i..i + 2].to_string(), kind: Kind::VowelTeam, magic_pair: None });
                i += 2;
                continue;
            }
            if DIGRAPHS.contains(&s2) {
                push_tag(tags, format!("{s2} digraph"), format!("{s2} 辅音组合"));
                raw.push(Chunk { text: syl[i..i + 2].to_string(), kind: Kind::Digraph, magic_pair: None });
                i += 2;
                continue;
            }
        }

        // Single vowel (or non-initial syllabic `y`).
        let single_vowel = is_vowel(b[i]) || (b[i] == b'y' && i > 0 && !b.get(i + 1).is_some_and(|&c| is_vowel(c)));
        let kind = if single_vowel { Kind::Vowel } else { Kind::Consonant };
        raw.push(Chunk { text: syl[i..i + 1].to_string(), kind, magic_pair: None });
        i += 1;
    }

    // Merge consecutive plain `Consonant` or `Punct` chunks to keep the render list tidy.
    let mut merged: Vec<Chunk> = Vec::with_capacity(raw.len());
    for chunk in raw {
        if let Some(last) = merged.last_mut() {
            if last.kind == chunk.kind
                && matches!(chunk.kind, Kind::Consonant | Kind::Punct)
                && last.magic_pair.is_none()
                && chunk.magic_pair.is_none()
            {
                last.text.push_str(&chunk.text);
                continue;
            }
        }
        merged.push(chunk);
    }
    merged
}

/// Detects `<single vowel><single consonant>e` (or plural `es`) at the end of a syllable.
fn detect_magic_e(lower: &str) -> Option<(usize, usize)> {
    let b = lower.as_bytes();
    let end = b.iter().rposition(|c| c.is_ascii_alphabetic()).map(|i| i + 1)?;
    let start = b.iter().position(|c| c.is_ascii_alphabetic())?;
    let alpha = &lower[start..end];
    if alpha.len() < 3 || MAGIC_E_EXCEPTIONS.contains(&alpha) {
        return None;
    }
    let e_idx = if b[end - 1] == b'e' {
        end - 1
    } else if alpha.len() >= 4
        && b[end - 1] == b's'
        && b[end - 2] == b'e'
        && matches!(b[end - 3], b'b' | b'd' | b'f' | b'k' | b'l' | b'm' | b'n' | b'p' | b't' | b'v')
    {
        end - 2
    } else {
        return None;
    };
    if e_idx < start + 2 {
        return None;
    }
    let c_idx = e_idx - 1;
    let v_idx = e_idx - 2;
    // Consonant between vowel and `e` must be a true consonant (not w, y, h, x, or a vowel).
    if is_vowel_or_y(b[c_idx]) || matches!(b[c_idx], b'w' | b'h' | b'x') {
        return None;
    }
    if !is_vowel(b[v_idx]) {
        return None;
    }
    // Reject if the vowel is part of a preceding vowel team (e.g. `house`, `cheese`, `please`) or `qu` (`quite` is ok: `qu` + `i_e`!).
    if v_idx > start && is_vowel(b[v_idx - 1]) {
        let is_qu = v_idx >= start + 2 && b[v_idx - 2] == b'q' && b[v_idx - 1] == b'u';
        if !is_qu {
            return None;
        }
    }
    // Reject `-le` syllables (e.g. `table`, `apple`) where consonant is `l` and syllable starts right before or is a `-le` ending.
    if b[c_idx] == b'l' && v_idx == start && alpha.len() == 3 && alpha == "ole" {
        // `ole` like `hole` starts with `h` so v_idx > start; bare `ale`/`ole` is rare.
    }
    Some((v_idx, e_idx))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(p: &Phonics) -> Vec<Kind> {
        p.syllables.iter().flat_map(|s| s.iter().map(|c| c.kind)).collect()
    }

    #[test]
    fn splits_and_colors_typical_textbook_words() {
        // Core spec showcase words.
        let p = analyze("volcano", None);
        assert_eq!(p.dotted(), "vol·ca·no");
        assert_eq!(p.plain(), "volcano");
        assert!(p.tags.iter().any(|t| t.zh == "3 音节"));

        let p = analyze("bike", None);
        assert_eq!(p.dotted(), "bike");
        assert!(kinds(&p).contains(&Kind::MagicVowel));
        assert!(kinds(&p).contains(&Kind::MagicE));
        assert!(p.tags.iter().any(|t| t.zh == "i_e 魔法e"));

        let p = analyze("chair", None);
        assert_eq!(p.dotted(), "chair");
        assert_eq!(kinds(&p), vec![Kind::Digraph, Kind::VowelTeam]);

        let p = analyze("ruler", None);
        assert_eq!(p.dotted(), "ru·ler");
        assert!(kinds(&p).contains(&Kind::VowelTeam));
        assert!(p.tags.iter().any(|t| t.zh == "er r控元音"));

        let p = analyze("notebook", None);
        assert_eq!(p.dotted(), "note·book");
        assert!(kinds(&p).contains(&Kind::MagicVowel));
        assert!(kinds(&p).contains(&Kind::VowelTeam));
        assert!(p.tags.iter().any(|t| t.zh == "o_e 魔法e"));
        assert!(p.tags.iter().any(|t| t.zh == "oo 元音组合"));

        // Single-syllable words.
        assert_eq!(analyze("bag", None).dotted(), "bag");
        assert_eq!(analyze("books", None).dotted(), "books");
        assert_eq!(analyze("night", None).dotted(), "night");
        assert!(kinds(&analyze("night", None)).contains(&Kind::VowelTeam));
        assert_eq!(analyze("queen", None).dotted(), "queen");
        assert_eq!(kinds(&analyze("queen", None)), vec![Kind::Digraph, Kind::VowelTeam, Kind::Consonant]);
        assert_eq!(analyze("house", None).dotted(), "house");
        assert!(!kinds(&analyze("house", None)).contains(&Kind::MagicE), "ou is a vowel team, not magic e");
        assert_eq!(analyze("cheese", None).dotted(), "cheese");
        assert!(!kinds(&analyze("cheese", None)).contains(&Kind::MagicE));
        assert_eq!(analyze("these", None).dotted(), "these");
        assert!(kinds(&analyze("these", None)).contains(&Kind::MagicE));
        assert_eq!(analyze("cute", None).dotted(), "cute");
        assert!(kinds(&analyze("cute", None)).contains(&Kind::MagicE));
        assert_eq!(analyze("cake", None).dotted(), "cake");
        assert!(kinds(&analyze("cake", None)).contains(&Kind::MagicE));
        assert_eq!(analyze("bikes", None).dotted(), "bikes");
        assert!(kinds(&analyze("bikes", None)).contains(&Kind::MagicE));
    }

    #[test]
    fn handles_multisyllable_le_compounds_phrases_and_punctuation() {
        // Multi-syllable & r-controlled vs vowel-followed r.
        assert_eq!(analyze("pencil", None).dotted(), "pen·cil");
        assert!(analyze("pencil", None).tags.iter().any(|t| t.zh == "软音 c"));
        assert_eq!(analyze("scissors", None).dotted(), "scis·sors");
        assert_eq!(analyze("crayon", None).dotted(), "cray·on");
        assert_eq!(analyze("eraser", None).dotted(), "e·ra·ser");
        let elephant = analyze("elephant", None);
        assert_eq!(elephant.dotted(), "e·le·phant");
        assert!(kinds(&elephant).contains(&Kind::Digraph));
        assert_eq!(analyze("yellow", None).dotted(), "yel·low");
        assert_eq!(analyze("umbrella", None).dotted(), "um·brel·la");
        assert_eq!(analyze("dolphin", None).dotted(), "dol·phin");
        assert_eq!(analyze("chicken", None).dotted(), "chick·en");
        assert_eq!(analyze("monkey", None).dotted(), "monk·ey");
        assert_eq!(analyze("singer", None).dotted(), "sing·er");
        assert_eq!(analyze("happy", None).dotted(), "hap·py");
        assert_eq!(analyze("Monday", None).dotted(), "Mon·day");

        // `-le` endings.
        assert_eq!(analyze("table", None).dotted(), "ta·ble");
        assert_eq!(analyze("temple", None).dotted(), "tem·ple");
        assert_eq!(analyze("apple", None).dotted(), "ap·ple");
        assert_eq!(analyze("little", None).dotted(), "lit·tle");
        assert_eq!(analyze("bicycle", None).dotted(), "bi·cy·cle");
        assert_eq!(analyze("apples", None).dotted(), "ap·ples");

        // Compounds (including plurals).
        assert_eq!(analyze("classroom", None).dotted(), "class·room");
        assert_eq!(analyze("playground", None).dotted(), "play·ground");
        assert_eq!(analyze("homework", None).dotted(), "home·work");
        assert_eq!(analyze("football", None).dotted(), "foot·ball");
        assert_eq!(analyze("skateboard", None).dotted(), "skate·board");
        assert!(kinds(&analyze("skateboard", None)).contains(&Kind::MagicE));
        assert_eq!(analyze("notebooks", None).dotted(), "note·books");
        assert_eq!(analyze("sunflowers", None).dotted(), "sun·flow·ers");

        // Phrases, hyphens, contractions, digits, acronyms.
        let phrase = analyze("pencil case", None);
        assert_eq!(phrase.dotted(), "pen·cil case");
        assert_eq!(phrase.plain(), "pencil case");
        assert!(kinds(&phrase).contains(&Kind::MagicE));

        let hyph = analyze("window-shopping", None);
        assert_eq!(hyph.dotted(), "win·dow-shop·ping");
        assert_eq!(hyph.plain(), "window-shopping");

        assert_eq!(analyze("don't", None).plain(), "don't");
        assert_eq!(analyze("TV", None).dotted(), "TV");
        assert_eq!(analyze("1950s guitar", None).plain(), "1950s guitar");
        assert_eq!(analyze("book!", None).plain(), "book!");
    }

    #[test]
    fn honors_manual_lesson_override_and_caps_tags() {
        let ov = PhonicsOverride {
            syllables: vec!["vol".into(), "ca".into(), "no".into()],
            tip: Some("开音节 a 读 /eɪ/".into()),
        };
        let p = analyze("volcano", Some(&ov));
        assert_eq!(p.dotted(), "vol·ca·no");
        assert_eq!(p.tags[0].zh, "开音节 a 读 /eɪ/");
        assert!(p.tags.len() <= 3);

        // Even complex words stay capped at 3 tags.
        let p = analyze("skateboard", None);
        assert!(p.tags.len() <= 3);

        // Compound table must stay sorted for binary_search_by_key.
        for pair in COMPOUNDS.windows(2) {
            assert!(pair[0].0 < pair[1].0, "COMPOUNDS out of order: {} >= {}", pair[0].0, pair[1].0);
        }
    }
}
