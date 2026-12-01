//! Lessons: one textbook unit each, in a folder holding `lesson.json` and the
//! pictures and recordings it names, as `idy/lingo` writes them under
//! `content/lessons/<book>/<unit>/`. The library is every lesson found under
//! the library folder. A book's title comes from `books/<book>.json` in a
//! folder above the lesson, when there is one. The format is in
//! docs/lesson-format.md.

use crate::natural;
use serde::Deserialize;
use std::path::{Component, Path, PathBuf};

pub const FILE: &str = "lesson.json";
const MAX_DEPTH: usize = 6;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Word {
    /// The sense's ID: progress is kept under it.
    pub id: String,
    pub word: String,
    pub meaning: String,
    pub example: String,
    pub example_meaning: String,
    pub audio: Option<PathBuf>,
    pub example_audio: Option<PathBuf>,
    pub image: Option<PathBuf>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lesson {
    pub id: String,
    pub book: String,
    pub title: String,
    pub target: String,
    pub prompt: String,
    pub dir: PathBuf,
    pub words: Vec<Word>,
}

#[derive(Deserialize)]
struct RawExample {
    #[serde(default)]
    text: String,
    #[serde(default)]
    translation: String,
    #[serde(default)]
    audio: Option<String>,
}

#[derive(Deserialize)]
struct RawEntry {
    id: String,
    headword: String,
    #[serde(default)]
    meaning: String,
    #[serde(default)]
    example: Option<RawExample>,
    #[serde(default)]
    audio: Option<String>,
    #[serde(default)]
    image: Option<String>,
}

#[derive(Deserialize)]
struct RawLesson {
    schema_version: u32,
    id: String,
    #[serde(default)]
    book_id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    target_language: String,
    #[serde(default)]
    prompt_language: String,
    entries: Vec<RawEntry>,
}

#[derive(Deserialize)]
struct RawBook {
    title: String,
}

/// Whether a file or folder is shown: not hidden and not the system's.
pub fn visible(name: &str) -> bool {
    !name.starts_with('.') && name != "System Volume Information" && name != "lost+found" && name != "$RECYCLE.BIN"
}

/// A file the lesson names, when it is inside the lesson's folder and there.
fn asset(dir: &Path, rel: Option<&str>) -> Option<PathBuf> {
    let rel = Path::new(rel?.trim());
    if rel.as_os_str().is_empty() || !rel.components().all(|c| matches!(c, Component::Normal(_))) {
        return None;
    }
    let path = dir.join(rel);
    path.is_file().then_some(path)
}

fn book_title(dir: &Path, book: &str) -> Option<String> {
    if book.is_empty() || !book.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) {
        return None;
    }
    dir.ancestors().skip(1).take(4).find_map(|up| {
        let text = std::fs::read(up.join("books").join(format!("{book}.json"))).ok()?;
        serde_json::from_slice::<RawBook>(&text).ok().map(|b| b.title)
    })
}

/// Reads the lesson in `dir`.
pub fn load(dir: &Path) -> Result<Lesson, String> {
    let bytes = std::fs::read(dir.join(FILE)).map_err(|e| e.to_string())?;
    let raw: RawLesson = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if raw.schema_version != 1 {
        return Err(format!("schema_version {} is not supported", raw.schema_version));
    }
    let mut words: Vec<Word> = Vec::new();
    for e in raw.entries {
        let (word, id) = (e.headword.trim().to_string(), e.id.trim().to_string());
        if word.is_empty() || id.is_empty() || words.iter().any(|w| w.id == id) {
            continue;
        }
        let example = e.example.unwrap_or(RawExample { text: String::new(), translation: String::new(), audio: None });
        words.push(Word {
            id,
            word,
            meaning: e.meaning.trim().to_string(),
            example: example.text.trim().to_string(),
            example_meaning: example.translation.trim().to_string(),
            audio: asset(dir, e.audio.as_deref()),
            example_audio: asset(dir, example.audio.as_deref()),
            image: asset(dir, e.image.as_deref()),
        });
    }
    let title = if raw.title.trim().is_empty() { raw.id.clone() } else { raw.title.trim().to_string() };
    Ok(Lesson {
        book: book_title(dir, &raw.book_id).unwrap_or(raw.book_id),
        id: raw.id,
        title,
        target: raw.target_language,
        prompt: raw.prompt_language,
        dir: dir.to_path_buf(),
        words,
    })
}

/// Every lesson with words under `root`, by book and then by its ID.
pub fn scan(root: &Path) -> Vec<Lesson> {
    let mut lessons = Vec::new();
    walk(root, 0, &mut lessons);
    lessons.sort_by(|a, b| natural::compare(&a.book, &b.book).then_with(|| natural::compare(&a.id, &b.id)));
    lessons.dedup_by(|a, b| a.id == b.id);
    lessons
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<Lesson>) {
    if dir.join(FILE).is_file() {
        match load(dir) {
            Ok(l) if !l.words.is_empty() => out.push(l),
            Ok(_) => {}
            Err(e) => eprintln!("wordbook: {}: {e}", dir.join(FILE).display()),
        }
        return;
    }
    if depth >= MAX_DEPTH {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| visible(&e.file_name().to_string_lossy()) && e.path().is_dir())
        .map(|e| e.path())
        .collect();
    dirs.sort();
    for d in dirs {
        walk(&d, depth + 1, out);
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Writes a lesson of `words` (headword, meaning) with a picture and
    /// recording for the first, under `root/lessons/<id>`.
    pub fn write(root: &Path, id: &str, words: &[(&str, &str)]) -> PathBuf {
        let dir = root.join("lessons").join(id);
        std::fs::create_dir_all(dir.join("audio")).unwrap();
        std::fs::create_dir_all(dir.join("images")).unwrap();
        let entries: Vec<serde_json::Value> = words
            .iter()
            .map(|(w, m)| {
                serde_json::json!({
                    "id": format!("en.{w}.x"), "headword": w, "meaning": m,
                    "example": {"text": format!("I see a {w}."), "translation": "例句", "audio": format!("audio/{w}-sentence.mp3")},
                    "audio": format!("audio/{w}.mp3"), "image": format!("images/{w}.jpg"),
                })
            })
            .collect();
        let (book, unit) = id.split_once('/').unwrap_or((id, "u01"));
        let lesson = serde_json::json!({"schema_version": 1, "id": id, "book_id": book, "unit_id": unit,
            "title": format!("Unit {unit}"), "target_language": "en", "prompt_language": "zh-Hans", "entries": entries});
        std::fs::write(dir.join(FILE), lesson.to_string()).unwrap();
        if let Some((w, _)) = words.first() {
            std::fs::write(dir.join(format!("audio/{w}.mp3")), b"x").unwrap();
            std::fs::write(dir.join(format!("images/{w}.jpg")), b"x").unwrap();
        }
        dir
    }

    #[test]
    fn finds_and_reads_lessons() {
        let root = std::env::temp_dir().join(format!("wordbook-lessons-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        write(&root, "pep/u04", &[("duck", "鸭子"), ("pig", "猪"), ("duck", "重复")]);
        write(&root, "pep/u10", &[("red", "红色")]);
        write(&root, "pep/u02", &[("ear", "耳朵")]);
        std::fs::create_dir_all(root.join("books")).unwrap();
        std::fs::write(root.join("books/pep.json"), r#"{"title": "PEP English 3A", "units": []}"#).unwrap();
        std::fs::create_dir_all(root.join(".hidden/x")).unwrap();
        std::fs::write(root.join(".hidden/x/lesson.json"), "{}").unwrap();
        std::fs::create_dir_all(root.join("broken")).unwrap();
        std::fs::write(root.join("broken/lesson.json"), "{").unwrap();
        let lessons = scan(&root);
        let ids: Vec<&str> = lessons.iter().map(|l| l.id.as_str()).collect();
        assert_eq!(ids, ["pep/u02", "pep/u04", "pep/u10"]);
        let u04 = &lessons[1];
        assert_eq!((u04.book.as_str(), u04.title.as_str(), u04.target.as_str()), ("PEP English 3A", "Unit u04", "en"));
        assert_eq!(u04.words.len(), 2, "a repeated id is read once");
        let duck = &u04.words[0];
        assert_eq!((duck.id.as_str(), duck.meaning.as_str(), duck.example.as_str()), ("en.duck.x", "鸭子", "I see a duck."));
        assert_eq!(duck.audio, Some(u04.dir.join("audio/duck.mp3")));
        assert_eq!(duck.example_audio, None, "a missing file is left out");
        assert_eq!(u04.words[1].image, None);
        assert_eq!(asset(&u04.dir, Some("../u02/lesson.json")), None);
        assert_eq!(asset(&u04.dir, Some("/etc/hosts")), None);
        std::fs::remove_dir_all(root).unwrap();
    }
}
