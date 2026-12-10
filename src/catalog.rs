//! My Pocket Vocabulary's online catalogue schema and thin wrapper around
//! `my_pocket_core::catalog`.

use my_pocket_core::catalog as core;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub use core::{
    free_space, inside, never_synced, present, Downloads, Failure, Pack, RemoteFile, Result, Status, Step, Task,
    DESCRIPTOR, INSTALLED, SYNCED,
};

pub const PROJECT: &str = "my-pocket-vocabulary";
pub const CATALOG_URL: &str = "https://pocketlibrary.cc/my-pocket-vocabulary/pocket-dir.json";

pub const POLICY: core::Policy = core::Policy {
    allow_hidden_files: &[],
    pack_only_when_empty: true,
    auto_queue_outdated: true,
    required_kind: None,
};

/// The catalogue to sync: `WORDBOOK_CATALOG`, else the official one.
pub fn catalog_url() -> String {
    core::catalog_url(PROJECT, "WORDBOOK_CATALOG", None)
}

/// MPV-specific folder fields stored alongside common `.pocket-dir.json` keys.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DirExtra {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Publisher-hosted front cover, pinned to the edition in the catalogue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub book_cover: Option<BookCover>,
}

/// MPV-specific unit fields stored inside `.pocket-dir.json` episodes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EpisodeExtra {
    /// The short name lists show: `Unit 4`, `导入`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// The textbook unit a Chinese lesson belongs to: `第一单元`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    #[serde(default)]
    pub words: u32,
}

pub type Dir = core::Dir<DirExtra, EpisodeExtra>;
pub type Episode = core::Episode<EpisodeExtra>;

pub fn is_book(dir: &Dir) -> bool {
    !dir.episodes.is_empty()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookCover {
    pub url: String,
    pub sha256: String,
    pub size: u64,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub isbn: Option<String>,
}

impl BookCover {
    fn valid_filename(&self) -> Option<String> {
        (core::is_valid_https_url(&self.url)
            && (1..=4 * 1024 * 1024).contains(&self.size)
            && self.sha256.len() == 64
            && self.sha256.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| format!("{}.jpg", self.sha256.to_ascii_lowercase()))
    }

    /// Cards from different folders may use the same edition's jacket.
    pub fn cached(&self, root: &Path) -> Option<PathBuf> {
        Some(root.join(".book-covers").join(self.valid_filename()?))
    }

    /// Background download task placing the verified jacket under `.book-covers/`.
    pub fn task(&self, root: &Path) -> Option<Task> {
        let name = self.valid_filename()?;
        Some(Task::File {
            root: root.to_path_buf(),
            rel_dir: PathBuf::from(".book-covers"),
            name,
            url: self.url.clone(),
            size: self.size,
            sha256: self.sha256.clone(),
        })
    }
}

pub fn sync(url: &str, root: &Path, now: i64) -> Result<usize> {
    core::sync::<DirExtra, EpisodeExtra>(url, root, now, POLICY)
}

pub fn installed(book: &Path, episode: &Episode) -> bool {
    core::installed(book, episode, POLICY)
}

pub fn install_episode(book: &Path, episode: &Episode, progress: &dyn Fn(Step)) -> Result<()> {
    core::install_episode(book, episode, POLICY, progress)
}

pub fn install_book(book: &Path, info: &Dir, progress: &dyn Fn(Step)) -> Result<()> {
    core::install_collection(book, info, POLICY, progress)
}

pub fn outdated(root: &Path) -> Vec<(String, String)> {
    core::outdated::<DirExtra, EpisodeExtra>(root, POLICY)
}

pub fn read_dir_info(dir: &Path) -> Option<Dir> {
    core::read_dir_info::<DirExtra, EpisodeExtra>(dir)
}

pub fn start_downloads() -> Downloads {
    Downloads::start::<DirExtra, EpisodeExtra>(POLICY)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::fs;

    fn sha(bytes: &[u8]) -> String {
        Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
    }

    pub fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wordbook-catalog-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A site holding one book of two units and its pack, and its catalogue.
    pub fn site(dir: &Path, pack_units: &[&str], picture: &[u8]) -> String {
        fs::create_dir_all(dir.join("files")).unwrap();
        let mut episodes = Vec::new();
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
        for (k, (unit, word)) in [("u01", "ruler"), ("u02", "kite")].into_iter().enumerate() {
            let lesson = serde_json::json!({"schema_version": 1, "id": format!("sm1/{unit}"), "title": format!("Unit {k}"),
                "target_language": "en", "prompt_language": "zh-Hans",
                "entries": [{"id": format!("en.{word}"), "headword": word, "meaning": "词", "image": format!("{word}.jpg")}]})
            .to_string()
            .into_bytes();
            let image = if k == 0 { picture.to_vec() } else { b"kite picture".to_vec() };
            let mut files = Vec::new();
            for (name, bytes) in [("lesson.json".to_string(), &lesson), (format!("{word}.jpg"), &image)] {
                let digest = sha(bytes);
                fs::write(dir.join("files").join(&digest), bytes).unwrap();
                files.push(RemoteFile {
                    name: name.clone(),
                    url: format!("files/{digest}"),
                    sha256: digest,
                    size: bytes.len() as u64,
                });
                if pack_units.contains(&unit) {
                    let mut header = tar::Header::new_gnu();
                    header.set_size(bytes.len() as u64);
                    header.set_mode(0o644);
                    header.set_cksum();
                    tar.append_data(&mut header, format!("{unit}/{name}"), bytes.as_slice()).unwrap();
                }
            }
            episodes.push(Episode {
                dir: unit.into(),
                title: format!("Unit {k}"),
                files,
                extra: EpisodeExtra { label: format!("Unit {}", k + 1), group: String::new(), words: 1 },
            });
        }
        let packed = tar.into_inner().unwrap().finish().unwrap();
        fs::write(dir.join("pack.tar.gz"), &packed).unwrap();
        let pack =
            Pack { url: "pack.tar.gz".into(), sha256: sha(&packed), size: packed.len() as u64, installed_size: 0 };
        let cover = b"not really a jpeg";
        fs::write(dir.join("files/cover.jpg"), cover).unwrap();
        let catalog = serde_json::json!({
            "version": 1,
            "catalog": "c1",
            "nodes": [
                {"path": "en", "order": 1, "language": "en", "title": {"zh-Hans": "英语"}},
                {"path": "en/cambridge", "order": 2, "title": {"zh-Hans": "剑桥英语"}},
                {"path": "en/cambridge/sm", "order": 1, "title": {"zh-Hans": "Super Minds"},
                 "cover": {"url": "files/cover.jpg", "sha256": sha(cover), "size": cover.len()}},
                {"path": "en/../escape", "order": 9},
                {"path": "en/cambridge/sm/1", "order": 1, "id": "sm1", "language": "en", "title": {"zh-Hans": "Level 1"},
                 "episodes": episodes, "pack": pack, "edition": sha(picture)},
            ]
        });
        fs::write(dir.join("pocket-dir.json"), catalog.to_string()).unwrap();
        let file = dir.join("pocket-dir.json").to_string_lossy().replace('\\', "/");
        format!("file:///{}", file.trim_start_matches('/'))
    }

    #[test]
    fn syncs_folders_and_installs_with_resume_and_update() {
        let base = temp("sync");
        let site_dir = base.join("site");
        let url = site(&site_dir, &["u01"], b"old picture");
        let root = base.join("library");
        assert!(never_synced(&root));
        assert_eq!(sync(&url, &root, 7), Ok(4));
        assert!(!never_synced(&root));
        assert!(root.join("en/cambridge/sm/cover.jpg").is_file());
        assert!(!base.join("escape").exists() && !root.join("escape").exists());
        let book = root.join("en/cambridge/sm/1");
        let info = read_dir_info(&book).unwrap();
        assert!(is_book(&info));
        assert_eq!((info.id.as_str(), info.episodes[0].extra.label.as_str()), ("sm1", "Unit 1"));

        // Install from partial pack + individual fallback, including replacing an unmanaged leftover dir.
        fs::create_dir_all(book.join("u02")).unwrap();
        fs::write(book.join("u02/leftover.txt"), b"stale").unwrap();
        install_book(&book, &info, &|_| {}).unwrap();
        assert!(info.episodes.iter().all(|e| installed(&book, e) && present(&book, e)));
        assert!(!book.join("u02/leftover.txt").exists());
        assert!(outdated(&root).is_empty());

        // New picture for u01 marks it outdated; installing replaces it.
        let url2 = site(&site_dir, &["u01", "u02"], b"new picture");
        sync(&url2, &root, 8).unwrap();
        assert_eq!(outdated(&root), [("en/cambridge/sm/1".to_string(), "u01".to_string())]);
        let info2 = read_dir_info(&book).unwrap();
        assert!(present(&book, &info2.episodes[0]));
        assert!(!installed(&book, &info2.episodes[0]));
        install_episode(&book, &info2.episodes[0], &|_| {}).unwrap();
        assert_eq!(fs::read(book.join("u01/ruler.jpg")).unwrap(), b"new picture");
        assert!(outdated(&root).is_empty());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn book_cover_cache_is_scoped_to_the_digest_and_refuses_invalid_references() {
        let root = Path::new("library");
        let cover = BookCover {
            url: "https://publisher.example/front.jpg".into(),
            sha256: "ab".repeat(32),
            size: 10,
            source: "https://publisher.example/book".into(),
            isbn: None,
        };
        let cached = cover.cached(root).unwrap();
        assert_eq!(cached, root.join(".book-covers").join(format!("{}.jpg", cover.sha256)));
        assert!(cover.task(root).is_some());
        let rejected = [
            BookCover { url: "file:///cover.jpg".into(), ..cover.clone() },
            BookCover { sha256: "../out".into(), ..cover.clone() },
            BookCover { size: 4 * 1024 * 1024 + 1, ..cover },
        ];
        assert!(rejected.iter().all(|c| c.cached(root).is_none() && c.task(root).is_none()));
    }
}
