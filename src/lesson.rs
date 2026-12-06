//! A unit's lesson: `lesson.json` in the unit's folder and the pictures and
//! recordings it names beside it, as idy/lingo publishes them. The format
//! is in docs/lesson-format.md.

use serde::Deserialize;
use std::path::{Component, Path, PathBuf};

pub const FILE: &str = "lesson.json";

/// Optional manual phonics annotation supplied by `lesson.json` for irregulars.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct PhonicsOverride {
    #[serde(default)]
    pub syllables: Vec<String>,
    #[serde(default)]
    pub tip: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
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
    /// Optional manual phonics override (computed automatically when absent).
    pub phonics: Option<PhonicsOverride>,
    /// Optional pinyin for Chinese worksheets (falls back to meaning hint when absent).
    pub pinyin: Option<String>,
    /// Whether this entry is included in default Chinese dictation worksheets (`true` by default).
    pub dictation: bool,
}

impl Default for Word {
    fn default() -> Word {
        Word {
            id: String::new(),
            word: String::new(),
            meaning: String::new(),
            example: String::new(),
            example_meaning: String::new(),
            audio: None,
            example_audio: None,
            image: None,
            phonics: None,
            pinyin: None,
            dictation: true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lesson {
    pub id: String,
    pub title: String,
    /// The language of the words, such as `en` or `zh-Hans`.
    pub target: String,
    /// The language of their meanings.
    pub prompt: String,
    pub dir: PathBuf,
    pub words: Vec<Word>,
}

impl Lesson {
    pub fn chinese(&self) -> bool {
        self.target.starts_with("zh")
    }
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

fn default_true() -> bool {
    true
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
    #[serde(default)]
    phonics: Option<PhonicsOverride>,
    #[serde(default)]
    pinyin: Option<String>,
    #[serde(default = "default_true")]
    dictation: bool,
}

#[derive(Deserialize)]
struct RawLesson {
    schema_version: u32,
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    target_language: String,
    #[serde(default)]
    prompt_language: String,
    entries: Vec<RawEntry>,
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
        let phonics = e.phonics.and_then(|mut p| {
            p.syllables = p.syllables.into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            p.tip = p.tip.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            (!p.syllables.is_empty() || p.tip.is_some()).then_some(p)
        });
        let pinyin = e.pinyin.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        words.push(Word {
            id,
            word,
            meaning: e.meaning.trim().to_string(),
            example: example.text.trim().to_string(),
            example_meaning: example.translation.trim().to_string(),
            audio: asset(dir, e.audio.as_deref()),
            example_audio: asset(dir, example.audio.as_deref()),
            image: asset(dir, e.image.as_deref()),
            phonics,
            pinyin,
            dictation: e.dictation,
        });
    }
    let title = if raw.title.trim().is_empty() { raw.id.clone() } else { raw.title.trim().to_string() };
    Ok(Lesson {
        id: raw.id,
        title,
        target: raw.target_language,
        prompt: raw.prompt_language,
        dir: dir.to_path_buf(),
        words,
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Writes a lesson of `words` (headword, meaning) into `dir`, with a
    /// picture and recording for the first word only.
    pub fn write(dir: &Path, id: &str, words: &[(&str, &str)]) {
        std::fs::create_dir_all(dir).unwrap();
        let entries: Vec<serde_json::Value> = words
            .iter()
            .map(|(w, m)| {
                serde_json::json!({
                    "id": format!("en.{w}.x"), "headword": w, "meaning": m,
                    "example": {"text": format!("I see a {w}."), "translation": "例句", "audio": format!("{w}.example.mp3")},
                    "audio": format!("{w}.mp3"), "image": format!("{w}.jpg"),
                })
            })
            .collect();
        let lesson = serde_json::json!({"schema_version": 1, "id": id, "title": "We love animals",
            "target_language": "en", "prompt_language": "zh-Hans", "entries": entries});
        std::fs::write(dir.join(FILE), lesson.to_string()).unwrap();
        if let Some((w, _)) = words.first() {
            std::fs::write(dir.join(format!("{w}.mp3")), b"x").unwrap();
            std::fs::write(dir.join(format!("{w}.jpg")), b"x").unwrap();
        }
    }

    #[test]
    fn reads_a_lesson() {
        let dir = std::env::temp_dir().join(format!("wordbook-lesson-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        write(&dir, "pep/u04", &[("duck", "鸭子"), ("pig", "猪"), ("duck", "重复")]);
        let lesson = load(&dir).unwrap();
        assert_eq!(
            (lesson.id.as_str(), lesson.title.as_str(), lesson.target.as_str()),
            ("pep/u04", "We love animals", "en")
        );
        assert!(!lesson.chinese());
        assert_eq!(lesson.words.len(), 2, "a repeated id is read once");
        let duck = &lesson.words[0];
        assert_eq!(
            (duck.id.as_str(), duck.meaning.as_str(), duck.example.as_str()),
            ("en.duck.x", "鸭子", "I see a duck.")
        );
        assert_eq!(duck.audio, Some(dir.join("duck.mp3")));
        assert_eq!(duck.example_audio, None, "a missing file is left out");
        assert!(duck.dictation, "dictation defaults to true");
        assert_eq!(duck.phonics, None);
        assert_eq!(duck.pinyin, None);
        assert_eq!(lesson.words[1].image, None);
        assert_eq!(asset(&dir, Some("../x/lesson.json")), None);
        assert_eq!(asset(&dir, Some("/etc/hosts")), None);

        // Optional phonics, pinyin and dictation fields on schema_version 1.
        std::fs::write(
            dir.join(FILE),
            r#"{
              "schema_version": 1,
              "id": "yw1a/u01",
              "title": "识字 1",
              "target_language": "zh-Hans",
              "prompt_language": "zh-Hans",
              "entries": [
                {"id": "zh.日.sun", "headword": "日", "meaning": "太阳", "pinyin": "rì", "dictation": true},
                {"id": "zh.看.look", "headword": "看", "meaning": "看见", "dictation": false},
                {"id": "en.volcano", "headword": "volcano", "meaning": "火山", "phonics": {"syllables": ["vol", "ca", "no"], "tip": "开音节 a 读 /eɪ/"}}
              ]
            }"#,
        )
        .unwrap();
        let ext = load(&dir).unwrap();
        assert_eq!(ext.words[0].pinyin.as_deref(), Some("rì"));
        assert!(ext.words[0].dictation);
        assert!(!ext.words[1].dictation);
        assert_eq!(
            ext.words[2].phonics,
            Some(PhonicsOverride {
                syllables: vec!["vol".into(), "ca".into(), "no".into()],
                tip: Some("开音节 a 读 /eɪ/".into()),
            })
        );

        std::fs::write(dir.join(FILE), "{").unwrap();
        assert!(load(&dir).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
