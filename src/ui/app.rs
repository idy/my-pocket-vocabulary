//! The app: what every screen shares, the screen stack and the frame loop.

use super::canvas::{self, Canvas};
use super::input::{Button, Controls};
use super::text::Text;
use super::{home, widgets};
use wordbook::badges::{self, Facts};
use wordbook::stats::Stats;
use raylib_sys::{self as ffi, Image, Texture2D};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use wordbook::curve::Grade;
use wordbook::gst::Player;
use wordbook::i18n::t;
use wordbook::lesson::{self, Lesson};
use wordbook::progress::{Progress, Skill};
use wordbook::rng::Rng;
use wordbook::settings::Settings;
use wordbook::volume::Volume;

pub enum Nav {
    Stay,
    Push(Box<dyn Screen>),
    Pop,
    /// Closes this screen and opens another in its place.
    Replace(Box<dyn Screen>),
    Quit,
}

pub trait Screen {
    fn update(&mut self, ctx: &mut Ctx) -> Nav;
    fn draw(&mut self, ctx: &mut Ctx, c: &Canvas);
    /// Called when the screen above it closes.
    fn resume(&mut self, _ctx: &mut Ctx) {}
}

/// Recordings played one after another.
#[derive(Default)]
pub struct Sound {
    queue: VecDeque<PathBuf>,
    player: Option<Player>,
    warned: bool,
}

impl Sound {
    /// Stops what is playing and plays `paths` in turn.
    pub fn play(&mut self, paths: impl IntoIterator<Item = Option<PathBuf>>) {
        self.player = None;
        self.queue = paths.into_iter().flatten().collect();
    }

    pub fn stop(&mut self) {
        self.player = None;
        self.queue.clear();
    }

    /// Whether something is playing or waiting to.
    pub fn busy(&self) -> bool {
        self.player.is_some() || !self.queue.is_empty()
    }

    /// Moves to the next recording when one ends. Returns a warning to show once.
    fn update(&mut self, volume: f64) -> Option<&'static str> {
        if self.player.as_mut().is_some_and(|p| p.finished()) {
            self.player = None;
        }
        while self.player.is_none() {
            let path = self.queue.pop_front()?;
            match Player::play(&path, volume) {
                Ok(p) => self.player = Some(p),
                Err(e) => {
                    eprintln!("wordbook: {}: {e}", path.display());
                    if wordbook::gst::available().is_err() && !self.warned {
                        self.warned = true;
                        self.queue.clear();
                        return Some(t("no_player"));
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
    pub today: i64,
    pub save: PathBuf,
    pub settings: Settings,
    pub tf2: Option<PathBuf>,
    pub lessons: Vec<Lesson>,
    pub progress: Progress,
    pub stats: Stats,
    /// The app's folder of fonts, badges and its own word lists.
    pub assets: PathBuf,
    pub volume: Volume,
    pub sound: Sound,
    pub rng: Rng,
    /// Scripted runs answer right, for screenshots: `WORDBOOK_RIGHT=1`.
    pub right_answers: bool,
    /// The players' own volume, where the system volume cannot be set.
    player_volume: f64,
    images: HashMap<PathBuf, Option<Texture2D>>,
    toast: Option<(String, f64)>,
    volume_until: f64,
    tf2_checked: f64,
}

fn assets_dir() -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(dir) = std::env::var_os("GIZLET_APP_DIR") {
        candidates.push(PathBuf::from(dir).join("assets"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(bin) = exe.parent() {
            candidates.push(bin.join("../assets"));
        }
    }
    candidates.push("assets".into());
    candidates.into_iter().find(|d| d.join("fonts/Inter-Regular.ttf").is_file()).unwrap_or_else(|| "assets".into())
}

const RGBA: i32 = ffi::PixelFormat::PIXELFORMAT_UNCOMPRESSED_R8G8B8A8 as i32;

impl Ctx {
    fn new(scale: f32) -> Ctx {
        let save = wordbook::save_dir();
        let settings = Settings::load(&save);
        let progress = Progress::open(&save, settings.curve).unwrap_or_else(|e| {
            eprintln!("wordbook: cannot open the history in {}: {e}", save.display());
            std::process::exit(1);
        });
        let mut extra = wordbook::i18n::all();
        extra.push_str("0123456789/·…：，。！？×+");
        let volume = Volume::detect();
        let seed = std::env::var("WORDBOOK_SEED").ok().and_then(|s| s.parse().ok());
        let assets = assets_dir();
        let mut ctx = Ctx {
            text: Text::load(&assets.join("fonts"), scale, &extra),
            assets,
            input: Controls::new(),
            dt: 0.0,
            time: 0.0,
            today: wordbook::today(),
            player_volume: if volume.system() { 1.0 } else { volume.level() as f64 },
            volume,
            progress,
            stats: Stats::load(&save),
            settings,
            save,
            tf2: wordbook::places::detect_tf2(),
            lessons: Vec::new(),
            sound: Sound::default(),
            rng: seed.map_or_else(Rng::from_time, Rng::new),
            right_answers: std::env::var_os("WORDBOOK_SCRIPT").is_some() && std::env::var("WORDBOOK_RIGHT").is_ok_and(|v| v == "1"),
            images: HashMap::new(),
            toast: None,
            volume_until: 0.0,
            tf2_checked: 0.0,
        };
        ctx.rescan();
        ctx
    }

    /// The library folder, when one is chosen and present.
    pub fn root(&self) -> Option<PathBuf> {
        self.settings.root(self.tf2.as_deref())
    }

    /// Whether the library folder is there to read.
    pub fn online(&self) -> bool {
        self.root().is_some_and(|r| r.is_dir())
    }

    /// Reads the lessons again. Returns how many there are.
    pub fn rescan(&mut self) -> usize {
        let mut lessons = lesson::scan(&self.assets.join("library"));
        for l in self.root().map(|r| lesson::scan(&r)).unwrap_or_default() {
            if !lessons.iter().any(|m| m.id == l.id) {
                lessons.push(l);
            }
        }
        self.lessons = lessons;
        for (_, tex) in self.images.drain() {
            if let Some(tex) = tex {
                unsafe { ffi::UnloadTexture(tex) };
            }
        }
        let mut chars = String::new();
        for l in &self.lessons {
            chars.push_str(&l.book);
            chars.push_str(&l.title);
            for w in &l.words {
                for s in [&w.word, &w.meaning, &w.example, &w.example_meaning] {
                    chars.push_str(s);
                }
            }
        }
        self.text.need(&chars);
        if self.lesson().is_none() && !self.lessons.is_empty() {
            self.settings.lesson = Some(self.lessons[0].id.clone());
            self.save_settings();
        }
        self.lessons.len()
    }

    /// The unit being learned, when it is in the library.
    pub fn lesson(&self) -> Option<usize> {
        let id = self.settings.lesson.as_deref()?;
        self.lessons.iter().position(|l| l.id == id)
    }

    /// New words still allowed today.
    pub fn new_left(&self) -> usize {
        (self.settings.new_per_day as usize).saturating_sub(self.progress.day(self.today).new as usize)
    }

    /// A picture, scaled to fit 320×320; nothing when it cannot be read.
    pub fn image(&mut self, path: &Path) -> Option<Texture2D> {
        if let Some(tex) = self.images.get(path) {
            return *tex;
        }
        let tex = match wordbook::images::load(path, (320, 320)) {
            Ok(p) => unsafe {
                let image = Image {
                    data: p.rgba.as_ptr() as *mut _,
                    width: p.width as i32,
                    height: p.height as i32,
                    mipmaps: 1,
                    format: RGBA,
                };
                let tex = ffi::LoadTextureFromImage(image);
                ffi::SetTextureFilter(tex, ffi::TextureFilter::TEXTURE_FILTER_BILINEAR as i32);
                Some(tex)
            },
            Err(e) => {
                eprintln!("wordbook: {}: {e}", path.display());
                None
            }
        };
        self.images.insert(path.to_path_buf(), tex);
        tex
    }

    /// A badge's picture.
    pub fn badge_icon(&mut self, icon: &str) -> Option<Texture2D> {
        let path = self.assets.join("badges").join(format!("{icon}.png"));
        self.image(&path)
    }

    pub fn facts(&self) -> Facts {
        Facts::gather(&self.stats, &self.progress, &self.lessons, self.today)
    }

    /// Earns the badges now due and keeps the stats. Returns the new ones.
    pub fn earn(&mut self) -> Vec<&'static str> {
        let facts = self.facts();
        let new = badges::earn(&mut self.stats, &facts, self.today);
        self.save_stats();
        new
    }

    pub fn save_stats(&mut self) {
        if let Err(e) = self.stats.store() {
            eprintln!("wordbook: cannot keep the stats: {e}");
        }
    }

    pub fn record(&mut self, word: &str, lesson: &str, skill: Skill, grade: Grade, mode: &str) {
        let (now, today) = (wordbook::now(), self.today);
        if let Err(e) = self.progress.record(word, lesson, skill, grade, mode, now, today) {
            eprintln!("wordbook: cannot write the history: {e}");
        }
    }

    pub fn toast(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), self.time + 2.5));
    }

    pub fn save_settings(&mut self) {
        if let Err(e) = self.settings.store(&self.save) {
            self.toast(format!("{e}"));
        }
    }
}

pub struct App {
    ctx: Ctx,
    stack: Vec<Box<dyn Screen>>,
}

impl App {
    pub fn new() -> App {
        let ctx = Ctx::new(Canvas::now().scale());
        let home = home::Home::new(&ctx);
        App { ctx, stack: vec![Box::new(home)] }
    }

    /// One frame. False to quit.
    pub fn frame(&mut self) -> bool {
        let ctx = &mut self.ctx;
        ctx.dt = unsafe { ffi::GetFrameTime() }.min(0.1);
        ctx.time = unsafe { ffi::GetTime() };
        ctx.input.poll(ctx.dt, ctx.time);
        if ctx.time - ctx.tf2_checked > 5.0 {
            ctx.tf2_checked = ctx.time;
            let was_online = ctx.online();
            ctx.tf2 = wordbook::places::detect_tf2();
            if ctx.online() != was_online {
                ctx.rescan();
            }
        }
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
        match top.update(ctx) {
            Nav::Stay => {}
            Nav::Push(screen) => self.stack.push(screen),
            Nav::Replace(screen) => {
                self.stack.pop();
                ctx.sound.stop();
                self.stack.push(screen);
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
        self.draw();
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

    fn draw(&mut self) {
        let ctx = &mut self.ctx;
        let c = Canvas::now();
        unsafe {
            ffi::BeginDrawing();
            ffi::ClearBackground(canvas::BG);
        }
        if let Some(top) = self.stack.last_mut() {
            top.draw(ctx, &c);
        }
        if ctx.time < ctx.volume_until {
            widgets::volume(ctx, &c, ctx.volume.level());
        }
        if let Some((s, until)) = ctx.toast.clone() {
            if ctx.time < until {
                widgets::toast(ctx, &c, &s);
            }
        }
        unsafe { ffi::EndDrawing() };
    }

    pub fn close(&mut self) {
        self.ctx.sound.stop();
        self.stack.clear();
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}
