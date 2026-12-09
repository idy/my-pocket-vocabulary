//! The online catalogue and its downloads, copied from My Pocket Library's
//! `online.rs` (Copyright (c) 2026 idy, MIT) and fitted to lingo's catalogue.
//!
//! The catalogue, `pocket-dir.json`, describes the textbooks as a list of
//! folders: languages, series and textbooks, and books, whose units are
//! their episodes (see idy/lingo's publish_library.py). Syncing it only
//! makes the library folder grow: each folder is created if it is missing
//! and gets the catalogue's `.pocket-dir.json` and cover; nothing already
//! there is removed. Browsing only ever reads the library folder.
//!
//! A book's units download one at a time, each into a hidden folder beside
//! it that is renamed into place once every file matches its SHA-256, or all
//! together from the book's pack, unpacked as it arrives. A unit whose files
//! the pack did not deliver whole is then fetched on its own, so a pack cut
//! off halfway keeps what it brought. A unit already downloaded whose files
//! the catalogue changed is downloaded again; until then the old one stays.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

pub const CATALOG_URL: &str = "https://pocketlibrary.cc/my-pocket-vocabulary/pocket-dir.json";

/// The catalogue to sync: `WORDBOOK_CATALOG`, else the official one.
pub fn catalog_url() -> String {
    std::env::var("WORDBOOK_CATALOG").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| CATALOG_URL.to_string())
}

pub const DESCRIPTOR: &str = ".pocket-dir.json";
/// In the library folder: the catalogue last synced, and when.
pub const SYNCED: &str = ".pocket-sync.json";
/// In a unit's folder: the files of the edition put there.
pub const INSTALLED: &str = ".pocket-installed";
/// Room kept free on the card beyond what a download needs.
const SPARE: u64 = 32 << 20;
const CATALOG_LIMIT: u64 = 16 << 20;

/// A folder of the catalogue as kept in its `.pocket-dir.json`: a group,
/// or a book when it has units.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Dir {
    /// A book's stable ID, from its word list.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<i64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub title: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Publisher-hosted front cover, pinned to the edition in the catalogue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub book_cover: Option<BookCover>,
    /// A book's units, in textbook order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub episodes: Vec<Episode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pack: Option<Pack>,
    /// Changes whenever a unit of the book does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edition: Option<String>,
}

impl Dir {
    pub fn is_book(&self) -> bool {
        !self.episodes.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BookCover {
    pub url: String,
    pub sha256: String,
    pub size: u64,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub isbn: Option<String>,
}

impl BookCover {
    /// Cards from different folders may use the same edition's jacket.
    pub fn cached(&self, root: &Path) -> Option<PathBuf> {
        let uri = self.url.parse::<ureq::http::Uri>().ok()?;
        let authority = uri.authority()?;
        (uri.scheme_str() == Some("https")
            && !authority.host().is_empty()
            && !authority.as_str().contains('@')
            && (1..=4 * 1024 * 1024).contains(&self.size)
            && self.sha256.len() == 64
            && self.sha256.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| root.join(".book-covers").join(format!("{}.jpg", self.sha256.to_ascii_lowercase())))
    }
}

/// One unit of a book: its folder, names and files.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Episode {
    pub dir: String,
    /// The short name lists show: `Unit 4`, `导入`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// The textbook unit a Chinese lesson belongs to: `第一单元`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub words: u32,
    pub files: Vec<RemoteFile>,
}

impl Episode {
    pub fn size(&self) -> u64 {
        self.files.iter().fold(0u64, |total, file| total.saturating_add(file.size))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RemoteFile {
    pub name: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

/// A book's units in one `tar.gz`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pack {
    pub url: String,
    pub sha256: String,
    pub size: u64,
    /// What its units take once unpacked.
    #[serde(default)]
    pub installed_size: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    /// The server could not be reached or broke off.
    Network(String),
    /// The card lacks this many bytes.
    NoSpace(u64),
    /// A file did not match the catalogue, or could not be written.
    Broken(String),
}

type Result<T> = std::result::Result<T, Failure>;

/// What a download reports as it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// These many more bytes have come.
    Bytes(u64),
    /// A unit is now in place.
    Settled,
}

fn broken(e: impl std::fmt::Display) -> Failure {
    Failure::Broken(e.to_string())
}

#[derive(Deserialize)]
struct Catalog {
    version: u32,
    #[serde(default)]
    catalog: String,
    nodes: Vec<Node>,
}

#[derive(Deserialize)]
struct Node {
    path: String,
    #[serde(default)]
    cover: Option<Cover>,
    #[serde(flatten)]
    dir: Dir,
}

#[derive(Deserialize)]
struct Cover {
    url: String,
    sha256: String,
    size: u64,
}

#[derive(Serialize)]
struct Synced<'a> {
    url: &'a str,
    catalog: &'a str,
    synced: i64,
}

/// Whether the library folder has never been synced.
pub fn never_synced(root: &Path) -> bool {
    !root.join(SYNCED).is_file()
}

/// `url` relative to the catalogue at `base`.
fn resolve(base: &str, url: &str) -> String {
    if url.contains("://") {
        return url.to_string();
    }
    match base.rfind('/') {
        Some(i) => format!("{}{}", &base[..=i], url.trim_start_matches('/')),
        None => url.to_string(),
    }
}

/// A path inside the library, from the catalogue: plain names only.
pub fn inside(path: &str) -> Option<PathBuf> {
    path.split('/').all(|part| plain_name(part) && !part.starts_with('.')).then(|| path.split('/').collect())
}

/// A file or folder name from the catalogue.
fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && matches!(Path::new(name).components().next(), Some(Component::Normal(_)))
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(char::is_control)
}

fn valid_episode(episode: &Episode) -> bool {
    let mut names = HashSet::new();
    plain_name(&episode.dir)
        && !episode.dir.starts_with('.')
        && !episode.files.is_empty()
        && episode
            .files
            .iter()
            .all(|file| plain_name(&file.name) && !file.name.starts_with('.') && names.insert(file.name.to_lowercase()))
}

fn managed_path(root: &Path, rel: &Path) -> Result<PathBuf> {
    let mut path = root.to_path_buf();
    for part in rel {
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => return Err(broken(format!("{} is not a library directory", path.display()))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(broken(error)),
        }
    }
    Ok(path)
}

fn open(url: &str) -> Result<Box<dyn Read + Send>> {
    if let Some(path) = url.strip_prefix("file://") {
        #[cfg(windows)]
        let path = path.strip_prefix('/').filter(|p| p.as_bytes().get(1) == Some(&b':')).unwrap_or(path);
        return std::fs::File::open(path)
            .map(|f| Box::new(f) as Box<dyn Read + Send>)
            .map_err(|e| Failure::Network(e.to_string()));
    }
    let config = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(30)))
        .build();
    let agent: ureq::Agent = config.into();
    match agent.get(url).call() {
        Ok(response) => Ok(Box::new(response.into_body().into_reader())),
        Err(e) => Err(Failure::Network(e.to_string())),
    }
}

fn hex(digest: &[u8]) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn file_sha(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher).ok()?;
    Some(hex(&hasher.finalize()))
}

/// Copies `from` into `to`, reporting each block, and checks its SHA-256.
fn copy_checked(from: &mut dyn Read, to: &Path, size: u64, sha256: &str, progress: &dyn Fn(Step)) -> Result<()> {
    let mut out = fs::File::create_new(to).map_err(broken)?;
    let mut hasher = Sha256::new();
    let mut remaining = size;
    let mut buf = vec![0u8; 64 << 10];
    loop {
        let n = match from.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(Failure::Network(e.to_string())),
        };
        remaining = remaining.checked_sub(n as u64).ok_or_else(|| broken("download exceeds its declared size"))?;
        out.write_all(&buf[..n]).map_err(broken)?;
        hasher.update(&buf[..n]);
        progress(Step::Bytes(n as u64));
    }
    out.flush().map_err(broken)?;
    let got = hex(&hasher.finalize());
    if remaining != 0 || !got.eq_ignore_ascii_case(sha256) {
        return Err(Failure::Broken(format!("{} does not match the catalogue", to.display())));
    }
    Ok(())
}

/// Downloads `url` to `dest` through a hidden file beside it.
fn download(url: &str, size: u64, sha256: &str, dest: &Path, progress: &dyn Fn(Step)) -> Result<()> {
    let name = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = dest.with_file_name(format!(".{name}.part"));
    let mut from = open(url)?;
    let _ = fs::remove_file(&tmp);
    let result = copy_checked(&mut from, &tmp, size, sha256, progress)
        .and_then(|()| crate::replace_file(&tmp, dest).map_err(broken));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn write_if_changed(path: &Path, text: &str) -> Result<()> {
    if std::fs::read_to_string(path).is_ok_and(|old| old == text) {
        return Ok(());
    }
    let tmp = path.with_extension("json.part");
    let _ = fs::remove_file(&tmp);
    fs::File::create_new(&tmp).and_then(|mut file| file.write_all(text.as_bytes())).map_err(broken)?;
    crate::replace_file(&tmp, path).map_err(broken)
}

/// Syncs the catalogue at `url` into the library folder `root`, creating
/// what is missing and updating descriptions and covers. Returns how many
/// folders the catalogue holds.
pub fn sync(url: &str, root: &Path, now: i64) -> Result<usize> {
    let mut text = String::new();
    open(url)?.take(CATALOG_LIMIT + 1).read_to_string(&mut text).map_err(|e| Failure::Network(e.to_string()))?;
    if text.len() as u64 > CATALOG_LIMIT {
        return Err(broken("catalogue exceeds its size limit"));
    }
    let catalog: Catalog = serde_json::from_str(&text).map_err(broken)?;
    if catalog.version != 1 {
        return Err(broken("unsupported catalogue version"));
    }
    std::fs::create_dir_all(root).map_err(broken)?;
    let mut count = 0;
    for node in catalog.nodes {
        let Some(rel) = inside(&node.path) else { continue };
        let dir = managed_path(root, &rel)?;
        std::fs::create_dir_all(&dir).map_err(broken)?;
        let mut info = node.dir;
        let mut names = HashSet::new();
        info.episodes.retain(|episode| valid_episode(episode) && names.insert(episode.dir.to_lowercase()));
        for file in info.episodes.iter_mut().flat_map(|e| e.files.iter_mut()) {
            file.url = resolve(url, &file.url);
        }
        if let Some(pack) = &mut info.pack {
            pack.url = resolve(url, &pack.url);
        }
        let text = serde_json::to_string_pretty(&info).map_err(broken)? + "\n";
        write_if_changed(&dir.join(DESCRIPTOR), &text)?;
        if let Some(cover) = node.cover {
            let dest = dir.join("cover.jpg");
            if file_sha(&dest).is_none_or(|sha| !sha.eq_ignore_ascii_case(&cover.sha256)) {
                download(&resolve(url, &cover.url), cover.size, &cover.sha256, &dest, &|_| {})?;
            }
        }
        count += 1;
    }
    let synced = Synced { url, catalog: &catalog.catalog, synced: now };
    write_if_changed(&root.join(SYNCED), &(serde_json::to_string(&synced).map_err(broken)? + "\n"))?;
    Ok(count)
}

fn episode_stamp(episode: &Episode) -> String {
    let mut hash = Sha256::new();
    for file in &episode.files {
        hash.update(file.sha256.as_bytes());
    }
    hex(&hash.finalize())
}

/// Whether this edition of the unit is complete.
pub fn installed(book: &Path, episode: &Episode) -> bool {
    if !valid_episode(episode) {
        return false;
    }
    let dir = book.join(&episode.dir);
    if !fs::symlink_metadata(&dir).is_ok_and(|metadata| metadata.is_dir()) {
        return false;
    }
    let verified = fs::read_to_string(dir.join(INSTALLED)).is_ok_and(|stamp| stamp == episode_stamp(episode));
    episode.files.iter().all(|file| {
        let path = dir.join(&file.name);
        fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.is_file() && metadata.len() == file.size)
            && (verified || file_sha(&path).is_some_and(|digest| digest.eq_ignore_ascii_case(&file.sha256)))
    })
}

/// Whether some edition of the unit was put in place: it can be learned,
/// even when the catalogue has a newer one.
pub fn present(book: &Path, episode: &Episode) -> bool {
    plain_name(&episode.dir) && book.join(&episode.dir).join(INSTALLED).is_file()
}

/// Puts a complete unit folder from `from` in its place in the book.
fn settle(from: &Path, book: &Path, episode: &Episode) -> Result<()> {
    let dest = book.join(&episode.dir);
    fs::write(from.join(INSTALLED), episode_stamp(episode)).map_err(broken)?;
    let previous = book.join(format!(".{}.pocket-previous", episode.dir));
    let _ = fs::remove_dir_all(&previous);
    let mut backed_up = false;
    if fs::symlink_metadata(&dest).is_ok() {
        if !fs::symlink_metadata(&dest).is_ok_and(|metadata| metadata.is_dir())
            || !fs::symlink_metadata(dest.join(INSTALLED)).is_ok_and(|metadata| metadata.is_file())
        {
            return Err(broken(format!("{} already contains local files", dest.display())));
        }
        fs::rename(&dest, &previous).map_err(broken)?;
        backed_up = true;
    }
    if let Err(error) = fs::rename(from, &dest) {
        if backed_up {
            let _ = fs::rename(&previous, &dest);
        }
        return Err(broken(error));
    }
    if backed_up {
        let _ = fs::remove_dir_all(previous);
    }
    Ok(())
}

/// Downloads one unit of the book at `book`, file by file.
pub fn install_episode(book: &Path, episode: &Episode, progress: &dyn Fn(Step)) -> Result<()> {
    if !valid_episode(episode) {
        return Err(broken("invalid unit files"));
    }
    if installed(book, episode) {
        return Ok(());
    }
    let tmp = book.join(format!(".{}.part", episode.dir));
    let _ = std::fs::remove_dir_all(&tmp);
    fs::create_dir(&tmp).map_err(broken)?;
    let result = (|| {
        for file in &episode.files {
            download(&file.url, file.size, &file.sha256, &tmp.join(&file.name), progress)?;
        }
        settle(&tmp, book, episode)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(tmp);
    }
    result?;
    progress(Step::Settled);
    Ok(())
}

/// Counts what passes through, for the progress of a pack.
struct Counting<'a> {
    inner: Box<dyn Read + Send>,
    progress: &'a dyn Fn(Step),
}

impl Read for Counting<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n > 0 {
            (self.progress)(Step::Bytes(n as u64));
        }
        Ok(n)
    }
}

/// Unpacks the book's pack as it downloads, settling each unit once all its
/// files have come and match. Returns the error that cut it short.
fn unpack(book: &Path, info: &Dir, progress: &dyn Fn(Step)) -> Result<()> {
    let pack = info.pack.as_ref().ok_or_else(|| broken("the book has no pack"))?;
    let wanted: HashMap<&str, &Episode> =
        info.episodes.iter().filter(|e| valid_episode(e) && !installed(book, e)).map(|e| (e.dir.as_str(), e)).collect();
    let staging = book.join(".pack.part");
    let _ = std::fs::remove_dir_all(&staging);
    let mut done = HashMap::<String, HashSet<String>>::new();
    fs::create_dir(&staging).map_err(broken)?;
    let result = (|| -> Result<()> {
        let reader = Counting { inner: open(&pack.url)?, progress };
        let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(reader));
        let network = |e: std::io::Error| Failure::Network(e.to_string());
        for entry in archive.entries().map_err(network)? {
            let mut entry = entry.map_err(network)?;
            if !entry.header().entry_type().is_file() {
                continue;
            }
            let path = entry.path().map_err(broken)?.into_owned();
            let parts: Vec<String> = path.iter().map(|p| p.to_string_lossy().into_owned()).collect();
            let [dir, name] = parts.as_slice() else { continue };
            let Some(episode) = wanted.get(dir.as_str()) else { continue };
            let Some(file) = episode.files.iter().find(|f| &f.name == name) else { continue };
            let files = done.entry(dir.clone()).or_default();
            if files.contains(name) || entry.size() != file.size {
                continue;
            }
            let into = staging.join(dir);
            std::fs::create_dir_all(&into).map_err(broken)?;
            copy_checked(&mut entry, &into.join(name), file.size, &file.sha256, &|_| {})?;
            files.insert(name.clone());
            if files.len() == episode.files.len() {
                settle(&into, book, episode)?;
                progress(Step::Settled);
            }
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&staging);
    result
}

/// Installs every unit of the book at `book` not there yet: from its pack
/// when none is there, then one by one for any the pack did not bring. Once
/// some units are there, as after an interrupted download, only the missing
/// ones are fetched, each on its own.
pub fn install_book(book: &Path, info: &Dir, progress: &dyn Fn(Step)) -> Result<()> {
    let missing: Vec<&Episode> = info.episodes.iter().filter(|e| !installed(book, e)).collect();
    if missing.is_empty() {
        return Ok(());
    }
    let need = missing.iter().fold(0u64, |total, episode| total.saturating_add(episode.size())).saturating_add(SPARE);
    if let Some(free) = free_space(book) {
        if free < need {
            return Err(Failure::NoSpace(need - free));
        }
    }
    let whole = missing.len() > 1 && missing.len() == info.episodes.len() && info.pack.is_some();
    let packed = if whole { unpack(book, info, progress) } else { Ok(()) };
    let mut first = packed.err();
    for episode in info.episodes.iter().filter(|e| !installed(book, e)) {
        if let Err(e) = install_episode(book, episode, progress) {
            first.get_or_insert(e);
        }
    }
    match first {
        Some(e) if info.episodes.iter().any(|e| !installed(book, e)) => Err(e),
        _ => Ok(()),
    }
}

/// The units already downloaded whose files the catalogue has changed since,
/// as (book path, unit) under `root`.
pub fn outdated(root: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if let Some(info) = read_dir_info(&dir) {
            if info.is_book() {
                let rel = dir.strip_prefix(root).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default();
                for episode in &info.episodes {
                    let stamp = fs::read_to_string(dir.join(&episode.dir).join(INSTALLED)).ok();
                    if stamp.is_some_and(|s| s != episode_stamp(episode)) {
                        out.push((rel.clone(), episode.dir.clone()));
                    }
                }
                continue;
            }
        }
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if !name.starts_with('.') && entry.file_type().is_ok_and(|t| t.is_dir()) {
                    stack.push(entry.path());
                }
            }
        }
    }
    out.sort();
    out
}

/// A folder's `.pocket-dir.json`, when it has one.
pub fn read_dir_info(dir: &Path) -> Option<Dir> {
    serde_json::from_str(&fs::read_to_string(dir.join(DESCRIPTOR)).ok()?).ok()
}

/// Bytes free on the disk holding `path`.
#[cfg(unix)]
pub fn free_space(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    (unsafe { libc::statvfs(c.as_ptr(), &mut s) } == 0).then(|| s.f_bavail as u64 * s.f_frsize as u64)
}

#[cfg(not(unix))]
pub fn free_space(_path: &Path) -> Option<u64> {
    None
}

/// What the download thread is asked to do. Books and units are named by
/// their folder's path under the library folder.
#[derive(Clone, Debug, PartialEq)]
pub enum Task {
    Artwork {
        root: PathBuf,
        cover: BookCover,
    },
    /// Syncs the catalogue, then queues the units it changed.
    Sync {
        url: String,
        root: PathBuf,
    },
    Book {
        root: PathBuf,
        book: String,
    },
    Unit {
        root: PathBuf,
        book: String,
        dir: String,
    },
}

impl Task {
    /// Whether this task brings the unit `dir` of `book`.
    pub fn brings(&self, book_path: &str, unit: &str) -> bool {
        match self {
            Task::Book { book, .. } => book == book_path,
            Task::Unit { book, dir, .. } => book == book_path && dir == unit,
            Task::Sync { .. } | Task::Artwork { .. } => false,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Status {
    /// The task under way, with the bytes it has moved and expects.
    pub current: Option<(Task, u64, u64)>,
    pub queued: Vec<Task>,
    /// How many tasks have finished, to notice that the library changed.
    pub finished: u64,
    /// How many units have been put in place.
    pub settled: u64,
    /// How many syncs have succeeded.
    pub synced: u64,
    /// Failures not yet shown, with the task that failed.
    pub failures: Vec<(Task, Failure)>,
}

impl Status {
    pub fn syncing(&self) -> bool {
        self.current.as_ref().is_some_and(|(t, _, _)| matches!(t, Task::Sync { .. }))
            || self.queued.iter().any(|t| matches!(t, Task::Sync { .. }))
    }

    /// Whether the unit is waiting or downloading, and how far it is when it
    /// is the one under way.
    pub fn wanted(&self, book: &str, unit: &str) -> Option<Option<f32>> {
        if let Some((task, done, total)) = &self.current {
            if task.brings(book, unit) {
                return Some((*total > 0).then(|| (*done as f32 / *total as f32).min(1.0)));
            }
        }
        self.queued.iter().any(|t| t.brings(book, unit)).then_some(None)
    }

    /// How far the book's own download is, when one is waiting or under
    /// way; single units count too.
    pub fn book(&self, book_path: &str) -> Option<Option<f32>> {
        let mine = |t: &Task| matches!(t, Task::Book { book, .. } | Task::Unit { book, .. } if book == book_path);
        if let Some((task, done, total)) = &self.current {
            if mine(task) {
                return Some((*total > 0).then(|| (*done as f32 / *total as f32).min(1.0)));
            }
        }
        self.queued.iter().any(mine).then_some(None)
    }
}

/// The download thread and what it is doing.
pub struct Downloads {
    tx: mpsc::Sender<Task>,
    status: Arc<Mutex<Status>>,
}

impl Downloads {
    pub fn start() -> Downloads {
        let (tx, rx) = mpsc::channel::<Task>();
        let status = Arc::new(Mutex::new(Status::default()));
        let shared = status.clone();
        let again = tx.clone();
        std::thread::spawn(move || {
            for task in rx {
                {
                    let mut s = shared.lock().unwrap();
                    s.queued.retain(|t| t != &task);
                    s.current = Some((task.clone(), 0, expected(&task)));
                }
                let progress = |step: Step| {
                    let mut s = shared.lock().unwrap();
                    match step {
                        Step::Bytes(n) => {
                            if let Some((_, done, _)) = &mut s.current {
                                *done += n;
                            }
                        }
                        Step::Settled => s.settled += 1,
                    }
                };
                let result = run(&task, &progress);
                let mut s = shared.lock().unwrap();
                s.current = None;
                s.finished += 1;
                match result {
                    Err(e) => s.failures.push((task.clone(), e)),
                    Ok(()) => {
                        if let Task::Sync { root, .. } = &task {
                            s.synced += 1;
                            for (book, dir) in outdated(root) {
                                let update = Task::Unit { root: root.clone(), book, dir };
                                if !s.queued.contains(&update) {
                                    s.queued.push(update.clone());
                                    let _ = again.send(update);
                                }
                            }
                        }
                    }
                }
            }
        });
        Downloads { tx, status }
    }

    /// Adds a task, unless the same one is already waiting or under way.
    pub fn push(&self, task: Task) {
        let mut s = self.status.lock().unwrap();
        if s.queued.contains(&task) || s.current.as_ref().is_some_and(|(t, _, _)| t == &task) {
            return;
        }
        s.queued.push(task.clone());
        let _ = self.tx.send(task);
    }

    /// What is going on; failures are handed over once.
    pub fn status(&self) -> Status {
        let mut s = self.status.lock().unwrap();
        let copy = s.clone();
        s.failures.clear();
        copy
    }
}

fn book_info(root: &Path, book: &str) -> Result<(PathBuf, Dir)> {
    let dir = managed_path(root, &inside(book).ok_or_else(|| broken("not a book"))?)?;
    let info = read_dir_info(&dir).ok_or_else(|| broken("the book has no catalogue entry"))?;
    if !info.is_book() || !info.episodes.iter().all(valid_episode) {
        return Err(broken("invalid book"));
    }
    Ok((dir, info))
}

/// The bytes a task will move, as far as is known before it starts.
fn expected(task: &Task) -> u64 {
    match task {
        Task::Sync { .. } => 0,
        Task::Artwork { cover, .. } => cover.size,
        Task::Book { root, book } => book_info(root, book)
            .map(|(dir, info)| {
                let missing = info.episodes.iter().filter(|e| !installed(&dir, e)).count();
                match &info.pack {
                    Some(p) if missing > 1 => p.size,
                    _ => info.episodes.iter().filter(|e| !installed(&dir, e)).map(Episode::size).sum(),
                }
            })
            .unwrap_or(0),
        Task::Unit { root, book, dir } => book_info(root, book)
            .ok()
            .and_then(|(_, info)| info.episodes.iter().find(|e| &e.dir == dir).map(Episode::size))
            .unwrap_or(0),
    }
}

fn run(task: &Task, progress: &dyn Fn(Step)) -> Result<()> {
    match task {
        Task::Sync { url, root } => sync(url, root, crate::now()).map(|_| ()),
        Task::Artwork { root, cover } => {
            let dest = cover.cached(root).ok_or_else(|| broken("invalid book cover reference"))?;
            let cache = managed_path(root, Path::new(".book-covers"))?;
            fs::create_dir_all(cache).map_err(broken)?;
            if file_sha(&dest).is_some_and(|s| s.eq_ignore_ascii_case(&cover.sha256)) {
                return Ok(());
            }
            download(&cover.url, cover.size, &cover.sha256, &dest, &|_| {})
        }
        Task::Book { root, book } => {
            let (dir, info) = book_info(root, book)?;
            install_book(&dir, &info, progress)
        }
        Task::Unit { root, book, dir } => {
            let (path, info) = book_info(root, book)?;
            let episode = info.episodes.iter().find(|e| &e.dir == dir).ok_or_else(|| broken("no such unit"))?;
            if let Some(free) = free_space(&path) {
                let need = episode.size().saturating_add(SPARE);
                if free < need {
                    return Err(Failure::NoSpace(need - free));
                }
            }
            install_episode(&path, episode, progress)
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    fn sha(bytes: &[u8]) -> String {
        hex(&Sha256::digest(bytes))
    }

    pub fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wordbook-catalog-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A site holding one book of two units and its pack, and its catalogue.
    /// The pack holds the units in `pack_units`; `picture` is u01's picture.
    pub fn site(dir: &Path, pack_units: &[&str], picture: &[u8]) -> String {
        std::fs::create_dir_all(dir.join("files")).unwrap();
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
                std::fs::write(dir.join("files").join(&digest), bytes).unwrap();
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
                label: format!("Unit {}", k + 1),
                title: format!("Unit {k}"),
                words: 1,
                files,
                ..Episode::default()
            });
        }
        let packed = tar.into_inner().unwrap().finish().unwrap();
        std::fs::write(dir.join("pack.tar.gz"), &packed).unwrap();
        let pack =
            Pack { url: "pack.tar.gz".into(), sha256: sha(&packed), size: packed.len() as u64, installed_size: 0 };
        let cover = b"not really a jpeg";
        std::fs::write(dir.join("files/cover.jpg"), cover).unwrap();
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
        std::fs::write(dir.join("pocket-dir.json"), catalog.to_string()).unwrap();
        let file = dir.join("pocket-dir.json").to_string_lossy().replace('\\', "/");
        format!("file:///{}", file.trim_start_matches('/'))
    }

    #[test]
    fn syncs_folders_without_removing_anything() {
        let base = temp("sync");
        let url = site(&base.join("site"), &["u01", "u02"], b"ruler picture");
        let root = base.join("library");
        std::fs::create_dir_all(root.join("en/mine")).unwrap();
        std::fs::write(root.join("en/mine/note.txt"), b"x").unwrap();
        assert!(never_synced(&root));
        assert_eq!(sync(&url, &root, 7), Ok(4));
        assert!(!never_synced(&root));
        assert!(root.join("en/cambridge/sm/cover.jpg").is_file());
        assert!(root.join("en/mine/note.txt").is_file(), "what was there stays");
        assert!(!base.join("escape").exists() && !root.join("escape").exists());
        let info = read_dir_info(&root.join("en/cambridge/sm/1")).unwrap();
        assert!(info.is_book());
        assert_eq!((info.id.as_str(), info.episodes[0].label.as_str()), ("sm1", "Unit 1"));
        assert!(info.episodes[0].files[0].url.starts_with("file://"), "URLs are made whole");
        assert!(info.pack.unwrap().url.ends_with("/pack.tar.gz"));
        assert_eq!(sync(&url, &root, 8), Ok(4), "a second sync changes nothing that matters");
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn installs_from_a_pack_and_fills_in_what_it_lacks() {
        let base = temp("pack");
        // The pack holds only the first unit, as if it were cut short.
        let url = site(&base.join("site"), &["u01"], b"ruler picture");
        let root = base.join("library");
        sync(&url, &root, 1).unwrap();
        let book = root.join("en/cambridge/sm/1");
        let info = read_dir_info(&book).unwrap();
        let (moved, settled) = (std::cell::Cell::new(0), std::cell::Cell::new(0));
        let step = |s: Step| match s {
            Step::Bytes(n) => moved.set(moved.get() + n),
            Step::Settled => settled.set(settled.get() + 1),
        };
        install_book(&book, &info, &step).unwrap();
        assert!(info.episodes.iter().all(|e| installed(&book, e) && present(&book, e)));
        assert!(moved.get() > 0);
        assert_eq!(settled.get(), 2, "one from the pack, one on its own");
        assert!(!book.join(".pack.part").exists());
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn resuming_a_book_fetches_only_what_is_missing() {
        let base = temp("resume");
        let site_dir = base.join("site");
        let url = site(&site_dir, &["u01", "u02"], b"ruler picture");
        let root = base.join("library");
        sync(&url, &root, 1).unwrap();
        let book = root.join("en/cambridge/sm/1");
        let info = read_dir_info(&book).unwrap();
        // The first unit came before the network went; the pack is gone, so
        // fetching it again would fail.
        install_episode(&book, &info.episodes[0], &|_| {}).unwrap();
        std::fs::remove_file(site_dir.join("pack.tar.gz")).unwrap();
        let settled = std::cell::Cell::new(0);
        let step = |s: Step| {
            if s == Step::Settled {
                settled.set(settled.get() + 1)
            }
        };
        install_book(&book, &info, &step).unwrap();
        assert!(info.episodes.iter().all(|e| installed(&book, e)));
        assert_eq!(settled.get(), 1, "only the missing unit");
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_changed_unit_is_found_and_downloaded_again() {
        let base = temp("update");
        let root = base.join("library");
        let url = site(&base.join("site"), &["u01", "u02"], b"old picture");
        sync(&url, &root, 1).unwrap();
        let book = root.join("en/cambridge/sm/1");
        install_book(&book, &read_dir_info(&book).unwrap(), &|_| {}).unwrap();
        assert!(outdated(&root).is_empty());
        // A new picture for u01 is published.
        let url = site(&base.join("site"), &["u01", "u02"], b"new picture");
        sync(&url, &root, 2).unwrap();
        assert_eq!(outdated(&root), [("en/cambridge/sm/1".to_string(), "u01".to_string())]);
        let info = read_dir_info(&book).unwrap();
        assert!(present(&book, &info.episodes[0]), "the old edition can still be learned");
        assert!(!installed(&book, &info.episodes[0]));
        run(&Task::Unit { root: root.clone(), book: "en/cambridge/sm/1".into(), dir: "u01".into() }, &|_| {}).unwrap();
        assert_eq!(fs::read(book.join("u01/ruler.jpg")).unwrap(), b"new picture");
        assert!(outdated(&root).is_empty());
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn refuses_a_unit_that_does_not_match() {
        let base = temp("bad");
        let url = site(&base.join("site"), &[], b"ruler picture");
        let root = base.join("library");
        sync(&url, &root, 1).unwrap();
        let book = root.join("en/cambridge/sm/1");
        let info = read_dir_info(&book).unwrap();
        let mut episode = info.episodes[0].clone();
        episode.files[0].sha256 = "0".repeat(64);
        assert!(matches!(install_episode(&book, &episode, &|_| {}), Err(Failure::Broken(_))));
        assert!(!book.join(&episode.dir).exists(), "nothing half-made is left in place");
        install_episode(&book, &info.episodes[1], &|_| {}).unwrap();
        assert!(installed(&book, &info.episodes[1]));
        std::fs::remove_dir_all(base).unwrap();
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
        let rejected = [
            BookCover { url: "file:///cover.jpg".into(), ..cover.clone() },
            BookCover { sha256: "../out".into(), ..cover.clone() },
            BookCover { size: 4 * 1024 * 1024 + 1, ..cover },
        ];
        assert!(rejected.iter().all(|c| c.cached(root).is_none()));
    }

    #[test]
    fn resolves_urls_against_the_catalogue() {
        assert_eq!(resolve("https://x.dev/lingo/pocket-dir.json", "files/a.mp3"), "https://x.dev/lingo/files/a.mp3");
        assert_eq!(resolve("https://x.dev/pocket-dir.json", "https://cdn/x"), "https://cdn/x");
        assert_eq!(inside("zh/cn"), Some(PathBuf::from("zh").join("cn")));
        for bad in ["", "/etc", "a/../b", "a/.hidden", "./a"] {
            assert_eq!(inside(bad), None, "{bad}");
        }
    }
}
