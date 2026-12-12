//! The app: what every screen shares, the screen stack and the frame loop.

use super::audio::{self, NativeAudio};
use super::canvas::{self, Canvas};
use super::input::{Button, Controls};
use super::text::Text;
use super::{start, widgets};
use raylib_sys::{self as ffi, Texture2D};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use wordbook::catalog::{self, Downloads, Failure, Status, Task};
use wordbook::gst::Player;
use wordbook::i18n::{fill, t};
use wordbook::lesson::{self, Lesson};
use wordbook::memory::SenseIndex;
use wordbook::power::{Hold, Power, PowerEvent};
use wordbook::progress::Progress;
use wordbook::rng::Rng;
use wordbook::settings::Settings;
use wordbook::tree::{self, Node};
use wordbook::volume::Volume;

pub enum Nav {
    Stay,
    Push(Box<dyn Screen>),
    /// Opens several screens at once, the last on top.
    PushAll(Vec<Box<dyn Screen>>),
    Pop,
    /// Closes this screen and opens another in its place.
    Replace(Box<dyn Screen>),
    /// Closes every screen and opens these, the last on top.
    Reset(Vec<Box<dyn Screen>>),
    Quit,
}

pub trait Screen {
    fn update(&mut self, ctx: &mut Ctx) -> Nav;
    fn draw(&mut self, ctx: &mut Ctx, c: &Canvas);
    /// Called before each frame is drawn, to paint off-screen pictures.
    fn prepare(&mut self, _ctx: &mut Ctx) {}
    /// Called when the screen above it closes.
    fn resume(&mut self, _ctx: &mut Ctx) {}
    /// What the screen asks of the power service.
    fn hold(&self) -> Hold {
        Hold::None
    }
}

/// Recordings played one after another.
///
/// On Gizlet OS (`feature = "gizlet-os"`), prefers Gizlet runtime 1's GStreamer
/// (`wordbook::gst`) and falls back to raylib's built-in `raudio` player. On
/// desktop builds (macOS / Windows / Linux), prefers `raudio` (`miniaudio` +
/// `dr_mp3`, no GStreamer needed) and falls back to GStreamer for formats
/// `raudio` does not decode. Scripted runs (`WORDBOOK_SCRIPT` or
/// `WORDBOOK_MUTE=1`) stay completely silent without opening any audio device.
pub struct Sound {
    queue: VecDeque<PathBuf>,
    gst: Option<Player>,
    native: NativeAudio,
    muted: bool,
    warned: bool,
}

impl Default for Sound {
    fn default() -> Self {
        let muted =
            std::env::var_os("WORDBOOK_SCRIPT").is_some() || std::env::var("WORDBOOK_MUTE").is_ok_and(|v| v == "1");
        Self { queue: VecDeque::new(), gst: None, native: NativeAudio::default(), muted, warned: false }
    }
}

impl Sound {
    /// Stops what is playing and plays `paths` in turn.
    pub fn play(&mut self, paths: impl IntoIterator<Item = Option<PathBuf>>) {
        self.stop();
        if self.muted {
            return;
        }
        self.queue = paths.into_iter().flatten().collect();
    }

    pub fn stop(&mut self) {
        self.gst = None;
        self.native.stop();
        self.queue.clear();
    }

    pub fn shutdown(&mut self) {
        self.stop();
        self.native.shutdown();
    }

    /// Whether something is playing or waiting to.
    pub fn busy(&self) -> bool {
        self.gst.is_some() || self.native.busy() || !self.queue.is_empty()
    }

    /// Whether an audio playback backend is available on this device.
    pub fn available(&self) -> bool {
        if self.muted {
            return false;
        }
        #[cfg(feature = "gizlet-os")]
        {
            wordbook::gst::available().is_ok() || !self.native.failed()
        }
        #[cfg(not(feature = "gizlet-os"))]
        {
            !self.native.failed() || wordbook::gst::available().is_ok()
        }
    }

    /// Moves to the next recording when one ends. Returns a warning to show once.
    fn update(&mut self, volume: f64) -> Option<&'static str> {
        if self.muted {
            return None;
        }
        self.native.set_volume(volume as f32);
        if self.gst.as_mut().is_some_and(|p| p.finished()) {
            self.gst = None;
        }
        while self.gst.is_none() && !self.native.busy() {
            let path = self.queue.pop_front()?;
            let prefer_gst = cfg!(feature = "gizlet-os") || !audio::supports(&path) || self.native.failed();
            if prefer_gst {
                match Player::play(&path, volume) {
                    Ok(p) => {
                        self.gst = Some(p);
                        continue;
                    }
                    Err(e) => {
                        if audio::supports(&path)
                            && !self.native.failed()
                            && self.native.play(path.clone(), volume as f32)
                        {
                            continue;
                        }
                        eprintln!("wordbook: {}: {e}", path.display());
                        if !self.available() && !self.warned {
                            self.warned = true;
                            self.queue.clear();
                            return Some(t("no_player"));
                        }
                    }
                }
            } else if !self.native.play(path.clone(), volume as f32) {
                match Player::play(&path, volume) {
                    Ok(p) => self.gst = Some(p),
                    Err(e) => {
                        eprintln!("wordbook: {}: {e}", path.display());
                        if !self.available() && !self.warned {
                            self.warned = true;
                            self.queue.clear();
                            return Some(t("no_player"));
                        }
                    }
                }
            }
        }
        None
    }
}

pub struct Ctx {
    pub text: Text,
    pub input: Controls,
    pub dt: f32,
    pub time: f64,
    pub save: PathBuf,
    library: wordbook::Library,
    pub settings: Settings,
    /// The textbooks in the library folder, as the catalogue laid them out.
    pub tree: Vec<Node>,
    /// Monotonic revision bumped whenever `tree` is reloaded.
    pub tree_rev: u64,
    /// Cached sense_id -> word index over currently downloaded units.
    pub index: SenseIndex,
    pub progress: Progress,
    pub downloads: Downloads,
    /// The downloads as of this frame.
    pub status: Status,
    pub power: Power,
    pub power_events: Vec<PowerEvent>,
    pub volume: Volume,
    pub sound: Sound,
    pub rng: Rng,
    /// The players' own volume, where the system volume cannot be set.
    player_volume: f64,
    /// Pictures made in memory (shaded boxes, card covers), by key.
    made: HashMap<String, Texture2D>,
    /// Bounded LRU cache of decoded word photos (`key -> (last_use_tick, tex)`).
    photos: HashMap<String, (u64, Texture2D)>,
    photo_tick: u64,
    requested_covers: std::collections::HashSet<String>,
    /// Physical pixels per logical unit on the screen this frame (`scale * dpi`).
    pub px: f32,
    /// Current local calendar day, refreshed once per second.
    pub today: i64,
    today_checked: f64,
    toast: Option<(String, f64)>,
    volume_until: f64,
    seen_finished: u64,
    seen_settled: u64,
    last_settled_reload: f64,
    reload_rx: Option<Receiver<(Vec<Node>, SenseIndex, String)>>,
    reload_pending: bool,
    /// The last sync failed because the network was out.
    pub offline: bool,
}

/// Maximum cached word-photo textures kept in VRAM before LRU eviction.
const PHOTO_CACHE_CAP: usize = 80;
/// Minimum seconds between live tree reloads while a multi-unit pack unpacks.
const SETTLED_RELOAD_INTERVAL: f64 = 1.0;

fn collect_tree_chars(tree: &[Node]) -> String {
    let mut chars = String::new();
    let mut stack: Vec<&Node> = tree.iter().collect();
    while let Some(node) = stack.pop() {
        for title in node.info.title.values() {
            chars.push_str(title);
        }
        for e in &node.info.episodes {
            chars.push_str(&e.extra.label);
            chars.push_str(&e.extra.group);
            chars.push_str(&e.title);
        }
        stack.extend(node.children.iter());
    }
    chars
}

impl Ctx {
    fn new(pixel_scale: f32) -> Ctx {
        let save = wordbook::save_dir();
        let settings = Settings::load(&save);
        let progress = Progress::open(&save).unwrap_or_else(|e| {
            eprintln!("wordbook: cannot open the history in {}: {e}", save.display());
            std::process::exit(1);
        });
        let extra = wordbook::i18n::all();
        let volume = Volume::detect();
        let seed = std::env::var("WORDBOOK_SEED").ok().and_then(|s| s.parse().ok());
        let library = wordbook::Library::open(&save).unwrap_or_else(|e| {
            eprintln!("wordbook: cannot open library: {e}");
            std::process::exit(1);
        });
        let font_cache = library.base.join("cache").join("fonts");
        let mut ctx = Ctx {
            text: Text::new(pixel_scale, &extra, Some(&font_cache)),
            input: Controls::new(),
            dt: 0.0,
            time: 0.0,
            player_volume: if volume.system() { 1.0 } else { volume.level() as f64 },
            volume,
            progress,
            settings,
            save,
            tree: Vec::new(),
            tree_rev: 0,
            index: SenseIndex::default(),
            downloads: catalog::start_downloads(&library.root),
            library,
            status: Status::default(),
            power: Power::new(),
            power_events: Vec::new(),
            sound: Sound::default(),
            made: HashMap::new(),
            photos: HashMap::new(),
            photo_tick: 0,
            requested_covers: Default::default(),
            px: pixel_scale,
            today: wordbook::today(),
            today_checked: 0.0,
            rng: seed.map_or_else(Rng::from_time, Rng::new),
            toast: None,
            volume_until: 0.0,
            seen_finished: 0,
            seen_settled: 0,
            last_settled_reload: 0.0,
            reload_rx: None,
            reload_pending: false,
            offline: false,
        };
        // Include books installed by the system worker while the app was closed.
        ctx.reload();
        ctx.text.prewarm();
        ctx.sync();
        ctx
    }

    pub fn root(&self) -> PathBuf {
        self.library.root.clone()
    }

    /// Reads the textbook tree again and refreshes the cached downloaded sense index.
    pub fn reload(&mut self) {
        self.tree = tree::load(&self.root());
        self.tree_rev = self.tree_rev.wrapping_add(1);
        self.index = SenseIndex::build(&self.tree);
        let chars = collect_tree_chars(&self.tree);
        self.text.need(&chars);
    }

    /// Starts an asynchronous tree + sense-index reload on a worker thread so
    /// downloads and cover fetches never stall the 60 FPS UI thread.
    fn start_reload(&mut self) {
        if self.reload_rx.is_some() {
            self.reload_pending = true;
            return;
        }
        let root = self.root();
        let (tx, rx) = mpsc::channel();
        self.reload_rx = Some(rx);
        std::thread::spawn(move || {
            let tree = tree::load(&root);
            let index = SenseIndex::build(&tree);
            let chars = collect_tree_chars(&tree);
            let _ = tx.send((tree, index, chars));
        });
    }

    /// Evicts stale rendered card textures while keeping shaded boxes and word photos warm.
    fn evict_cards(&mut self) {
        self.made.retain(|key, tex| {
            if key.starts_with("card:") {
                unsafe { ffi::UnloadTexture(*tex) };
                false
            } else {
                true
            }
        });
    }

    fn poll_reload(&mut self) {
        let result = match &self.reload_rx {
            Some(rx) => rx.try_recv(),
            None => return,
        };
        match result {
            Ok((tree, index, chars)) => {
                self.reload_rx = None;
                self.tree = tree;
                self.tree_rev = self.tree_rev.wrapping_add(1);
                self.index = index;
                self.evict_cards();
                self.text.need(&chars);
                if self.reload_pending {
                    self.reload_pending = false;
                    self.start_reload();
                }
            }
            Err(TryRecvError::Disconnected) => {
                self.reload_rx = None;
                if self.reload_pending {
                    self.reload_pending = false;
                    self.start_reload();
                }
            }
            Err(TryRecvError::Empty) => {}
        }
    }

    /// Fetch a visible edition's jacket once per catalogue refresh.
    pub fn request_cover(&mut self, node: &Node) {
        let Some(cover) = &node.info.extra.book_cover else { return };
        if node.cover.is_none() && !self.offline && self.requested_covers.insert(cover.sha256.clone()) {
            if let Some(task) = cover.task(&self.root()) {
                self.downloads.push(task);
            }
        }
    }

    pub fn sync(&mut self) {
        self.requested_covers.clear();
        let root = self.root();
        let _ = std::fs::create_dir_all(&root);
        self.downloads.push(Task::Sync { url: self.library.url.clone(), root });
    }

    pub fn download_book(&mut self, book: &str) {
        self.downloads.push(Task::Collection { root: self.root(), path: book.to_string() });
    }

    pub fn download_unit(&mut self, book: &str, dir: &str) {
        self.downloads.push(Task::Episode { root: self.root(), path: book.to_string(), dir: dir.to_string() });
    }

    /// Whether the catalogue has never come.
    pub fn never_synced(&self) -> bool {
        catalog::never_synced(&self.root())
    }

    /// A unit's lesson, when it is downloaded and readable; its text joins the fonts.
    pub fn lesson(&mut self, book: &Node, dir: &str) -> Option<Lesson> {
        let path = book.dir.join(dir);
        if !path.join(lesson::FILE).is_file() {
            return None;
        }
        match lesson::load(&path) {
            Ok(l) => {
                let mut chars = l.title.clone();
                for w in &l.words {
                    for s in [&w.word, &w.meaning, &w.example, &w.example_meaning] {
                        chars.push_str(s);
                    }
                    if let Some(ph) = &w.phonics {
                        if let Some(tip) = &ph.tip {
                            chars.push_str(tip);
                        }
                    }
                }
                self.text.need(&chars);
                Some(l)
            }
            Err(e) => {
                eprintln!("wordbook: {}: {e}", path.display());
                None
            }
        }
    }

    fn forget_images(&mut self) {
        for (_, tex) in self.made.drain() {
            unsafe { ffi::UnloadTexture(tex) };
        }
        for (_, (_, tex)) in self.photos.drain() {
            unsafe { ffi::UnloadTexture(tex) };
        }
    }

    /// The picture `key`, made by `make` the first time it is asked for.
    pub fn made(&mut self, key: String, make: impl FnOnce(&mut Ctx) -> wordbook::images::Pixels) -> Texture2D {
        if let Some(tex) = self.made.get(&key) {
            return *tex;
        }
        let pixels = make(self);
        let tex = canvas::upload(&pixels);
        self.made.insert(key, tex);
        tex
    }

    /// A decoded word photo cached with LRU eviction so VRAM stays bounded.
    pub fn photo(&mut self, key: String, make: impl FnOnce() -> wordbook::images::Pixels) -> Texture2D {
        self.photo_tick = self.photo_tick.wrapping_add(1);
        let tick = self.photo_tick;
        if let Some((last, tex)) = self.photos.get_mut(&key) {
            *last = tick;
            return *tex;
        }
        if self.photos.len() >= PHOTO_CACHE_CAP {
            if let Some(oldest) = self.photos.iter().min_by_key(|(_, (t, _))| *t).map(|(k, _)| k.clone()) {
                if let Some((_, tex)) = self.photos.remove(&oldest) {
                    unsafe { ffi::UnloadTexture(tex) };
                }
            }
        }
        let pixels = make();
        let tex = canvas::upload(&pixels);
        self.photos.insert(key, (tick, tex));
        tex
    }

    /// A length in logical units as whole pixels on this screen.
    pub fn pixels(&self, v: f32) -> u32 {
        (v * self.px).round().max(1.0) as u32
    }

    pub fn toast(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), self.time + 2.5));
    }

    pub fn save_settings(&mut self) {
        if let Err(e) = self.settings.store(&self.save) {
            self.toast(format!("{e}"));
        }
    }

    pub fn record_mode(&mut self, id: &str, lesson: &str, mode: &str, right: bool) {
        let (now, day) = (wordbook::now(), wordbook::today());
        if let Err(e) = self.progress.record_mode(id, lesson, mode, right, now, day) {
            eprintln!("wordbook: cannot write the history: {e}");
        }
    }

    pub fn mark_seen(&mut self, id: &str) {
        if let Err(e) = self.progress.mark_seen(id, wordbook::now()) {
            eprintln!("wordbook: cannot keep what was seen: {e}");
        }
    }

    /// Follows the downloads: reloads the tree asynchronously when one
    /// finishes (or periodically as units unpack), and tells of failures.
    fn follow_downloads(&mut self) {
        self.status = self.downloads.status();
        self.poll_reload();
        if self.status.finished != self.seen_finished {
            self.seen_finished = self.status.finished;
            self.seen_settled = self.status.settled;
            self.last_settled_reload = self.time;
            self.start_reload();
        } else if self.status.settled != self.seen_settled
            && self.time - self.last_settled_reload >= SETTLED_RELOAD_INTERVAL
        {
            self.seen_settled = self.status.settled;
            self.last_settled_reload = self.time;
            self.start_reload();
        }
        if self.status.synced > 0 {
            self.offline = false;
        }
        for (task, failure) in std::mem::take(&mut self.status.failures) {
            if matches!(task, Task::File { .. }) {
                eprintln!("wordbook: cover unavailable: {failure:?}");
                continue;
            }
            let quiet_sync = matches!(task, Task::Sync { .. });
            if quiet_sync && matches!(failure, Failure::Network(_)) {
                self.offline = true;
                continue;
            }
            eprintln!("wordbook: {task:?}: {failure:?}");
            let message = match failure {
                Failure::Network(_) => t("offline").to_string(),
                Failure::NoSpace(bytes) => fill("no_space", &[&bytes.div_ceil(1_000_000)]),
                Failure::Broken(_) => t("broken").to_string(),
            };
            self.toast(message);
        }
    }
}

pub struct App {
    ctx: Ctx,
    stack: Vec<Box<dyn Screen>>,
}

impl App {
    pub fn new() -> App {
        let ctx = Ctx::new(Canvas::now().pixel_scale());
        let start = start::Start::new(&ctx);
        App { ctx, stack: vec![Box::new(start)] }
    }

    /// One frame. False to quit.
    pub fn frame(&mut self) -> bool {
        let ctx = &mut self.ctx;
        ctx.dt = unsafe { ffi::GetFrameTime() }.min(0.1);
        ctx.time = unsafe { ffi::GetTime() };
        if ctx.time - ctx.today_checked >= 1.0 {
            ctx.today_checked = ctx.time;
            ctx.today = wordbook::today();
        }
        ctx.input.poll(ctx.dt, ctx.time);
        ctx.power_events = ctx.power.events();
        ctx.follow_downloads();
        for (button, step) in [(Button::VolUp, 0.05), (Button::VolDown, -0.05)] {
            if ctx.input.pressed(button) {
                let level = ctx.volume.nudge(step);
                if !ctx.volume.system() {
                    ctx.player_volume = level as f64;
                }
                ctx.volume_until = ctx.time + 1.5;
            }
        }
        if let Some(warning) = ctx.sound.update(ctx.player_volume) {
            ctx.toast(warning);
        }

        let Some(top) = self.stack.last_mut() else { return false };
        let nav = top.update(ctx);
        match nav {
            Nav::Stay => {}
            Nav::Push(screen) => self.stack.push(screen),
            Nav::PushAll(screens) => self.stack.extend(screens),
            Nav::Replace(screen) => {
                self.stack.pop();
                ctx.sound.stop();
                self.stack.push(screen);
            }
            Nav::Reset(screens) => {
                ctx.sound.stop();
                self.stack = screens;
            }
            Nav::Pop => {
                self.stack.pop();
                ctx.sound.stop();
                match self.stack.last_mut() {
                    Some(below) => below.resume(ctx),
                    None => return false,
                }
            }
            Nav::Quit => return false,
        }
        let hold = self.stack.last().map_or(Hold::None, |s| s.hold());
        self.ctx.power.set(hold);
        self.draw(hold);
        if let (Some(end), Some(path)) = (self.ctx.input.script_end(), std::env::var_os("WORDBOOK_CAPTURE")) {
            if self.ctx.time > end + 1.0 {
                let c = std::ffi::CString::new(path.to_string_lossy().as_bytes()).unwrap_or_default();
                unsafe {
                    let image = ffi::LoadImageFromScreen();
                    ffi::ExportImage(image, c.as_ptr());
                    ffi::UnloadImage(image);
                }
                return false;
            }
        }
        true
    }

    fn draw(&mut self, hold: Hold) {
        let t0 = std::time::Instant::now();
        canvas::profile_begin_frame();
        let ctx = &mut self.ctx;
        let c = Canvas::now();
        let pixel_scale = c.pixel_scale();
        if (ctx.px - pixel_scale).abs() > 1e-3 {
            ctx.px = pixel_scale;
            ctx.text.resize(ctx.px);
            ctx.text.prewarm();
            ctx.forget_images();
        }
        ctx.text.flush();
        if let Some(top) = self.stack.last_mut() {
            top.prepare(ctx);
        }
        ctx.text.flush();
        unsafe {
            ffi::BeginDrawing();
            ffi::ClearBackground(if hold == Hold::ScreenOff { canvas::BLACK } else { canvas::BG });
        }
        if let Some(top) = self.stack.last_mut() {
            top.draw(ctx, &c);
        }
        if ctx.time < ctx.volume_until && hold != Hold::ScreenOff {
            widgets::volume(ctx, &c, ctx.volume.level());
        }
        if let Some((s, until)) = ctx.toast.clone() {
            if ctx.time < until && hold != Hold::ScreenOff {
                widgets::toast(ctx, &c, &s);
            }
        }
        let record = ctx.input.script_end().is_none_or(|end| ctx.time > end + 0.25);
        canvas::profile_end_frame(record, t0.elapsed().as_secs_f64() * 1000.0);
        unsafe { ffi::EndDrawing() };
    }

    pub fn close(&mut self) {
        self.ctx.sound.shutdown();
        self.ctx.power.set(Hold::None);
        self.stack.clear();
        self.ctx.forget_images();
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}
