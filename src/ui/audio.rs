//! Native desktop audio playback through raylib's `raudio` (`miniaudio` +
//! `dr_mp3` / `stb_vorbis` / WAV / QOA), running on a dedicated background
//! thread so opening CoreAudio / WASAPI / ALSA never stalls the UI loop and
//! the audio device closes automatically after idle quiet.
//!
//! Files are read through Rust's `std::fs::read` and decoded with
//! `LoadWaveFromMemory` so non-ASCII Windows paths work reliably.

use raylib_sys as ffi;
use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const IDLE_CLOSE: Duration = Duration::from_secs(8);
const RETRY_AFTER: Duration = Duration::from_secs(30);
const POLL_STEP: Duration = Duration::from_millis(25);

/// Whether raylib's built-in decoders (`config.h`) support `path`'s extension.
pub fn supports(path: &Path) -> bool {
    file_ext(path).is_some()
}

fn file_ext(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?;
    if ext.eq_ignore_ascii_case("mp3") {
        Some(".mp3")
    } else if ext.eq_ignore_ascii_case("wav") {
        Some(".wav")
    } else if ext.eq_ignore_ascii_case("ogg") {
        Some(".ogg")
    } else if ext.eq_ignore_ascii_case("qoa") {
        Some(".qoa")
    } else {
        None
    }
}

enum AudioCmd {
    Play { gen: u64, path: PathBuf, volume: f32 },
    SetVolume(f32),
    Stop { gen: u64 },
    Shutdown,
}

struct AudioWorker {
    tx: mpsc::Sender<AudioCmd>,
    handle: Option<JoinHandle<()>>,
}

pub struct NativeAudio {
    worker: Option<AudioWorker>,
    active_gen: Arc<AtomicU64>,
    failed: Arc<AtomicBool>,
    next_gen: u64,
    current_gen: u64,
    last_volume: f32,
}

impl Default for NativeAudio {
    fn default() -> Self {
        Self {
            worker: None,
            active_gen: Arc::new(AtomicU64::new(0)),
            failed: Arc::new(AtomicBool::new(false)),
            next_gen: 1,
            current_gen: 0,
            last_volume: -1.0,
        }
    }
}

impl NativeAudio {
    /// Whether the audio device failed to open on the last attempt.
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }

    /// Whether a recording queued on this backend is still playing or loading.
    pub fn busy(&self) -> bool {
        self.current_gen != 0 && self.active_gen.load(Ordering::Acquire) == self.current_gen
    }

    /// Starts playing `path` at `volume` (0–1), replacing any previous sound.
    pub fn play(&mut self, path: PathBuf, volume: f32) -> bool {
        if !supports(&path) {
            return false;
        }
        if self.worker.is_none() {
            let (tx, rx) = mpsc::channel();
            let active = self.active_gen.clone();
            let failed = self.failed.clone();
            let Ok(handle) = std::thread::Builder::new()
                .name("wordbook-audio".into())
                .spawn(move || audio_thread(rx, active, failed))
            else {
                return false;
            };
            self.worker = Some(AudioWorker { tx, handle: Some(handle) });
        }
        let gen = self.next_gen;
        self.next_gen = self.next_gen.wrapping_add(1).max(1);
        self.current_gen = gen;
        self.last_volume = volume;
        self.active_gen.store(gen, Ordering::Release);
        if let Some(worker) = &self.worker {
            if worker.tx.send(AudioCmd::Play { gen, path, volume }).is_ok() {
                return true;
            }
        }
        self.current_gen = 0;
        self.active_gen.store(0, Ordering::Release);
        false
    }

    /// Updates the playing sound's volume when it changes.
    pub fn set_volume(&mut self, volume: f32) {
        if (volume - self.last_volume).abs() < 1e-3 {
            return;
        }
        self.last_volume = volume;
        if let Some(worker) = &self.worker {
            let _ = worker.tx.send(AudioCmd::SetVolume(volume));
        }
    }

    /// Stops whatever is playing on this backend.
    pub fn stop(&mut self) {
        if self.current_gen == 0 {
            return;
        }
        let gen = self.current_gen;
        self.current_gen = 0;
        let _ = self.active_gen.compare_exchange(gen, 0, Ordering::AcqRel, Ordering::Acquire);
        if let Some(worker) = &self.worker {
            let _ = worker.tx.send(AudioCmd::Stop { gen });
        }
    }

    /// Stops playback and joins the background audio thread cleanly.
    pub fn shutdown(&mut self) {
        self.stop();
        if let Some(mut worker) = self.worker.take() {
            let _ = worker.tx.send(AudioCmd::Shutdown);
            if let Some(handle) = worker.handle.take() {
                let _ = handle.join();
            }
        }
    }
}

impl Drop for NativeAudio {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn clear_gen(active_gen: &AtomicU64, gen: u64) {
    let _ = active_gen.compare_exchange(gen, 0, Ordering::AcqRel, Ordering::Acquire);
}

fn unload_current(current: &mut Option<(u64, ffi::Sound)>, active_gen: &AtomicU64) {
    if let Some((gen, sound)) = current.take() {
        unsafe {
            ffi::StopSound(sound);
            ffi::UnloadSound(sound);
        }
        clear_gen(active_gen, gen);
    }
}

fn close_device(device_open: &mut bool, owned_device: &mut bool) {
    if *device_open && *owned_device {
        unsafe { ffi::CloseAudioDevice() };
    }
    *device_open = false;
    *owned_device = false;
}

fn audio_thread(rx: mpsc::Receiver<AudioCmd>, active_gen: Arc<AtomicU64>, failed: Arc<AtomicBool>) {
    let mut current: Option<(u64, ffi::Sound)> = None;
    let mut device_open = false;
    let mut owned_device = false;
    let mut last_active = Instant::now();
    let mut retry_at: Option<Instant> = None;

    loop {
        let cmd = if current.is_some() {
            match rx.recv_timeout(POLL_STEP) {
                Ok(cmd) => Some(cmd),
                Err(RecvTimeoutError::Timeout) => {
                    if let Some((_, sound)) = current {
                        if !unsafe { ffi::IsSoundPlaying(sound) } {
                            unload_current(&mut current, &active_gen);
                            last_active = Instant::now();
                        }
                    }
                    None
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else if device_open {
            let elapsed = last_active.elapsed();
            if elapsed >= IDLE_CLOSE {
                close_device(&mut device_open, &mut owned_device);
                continue;
            }
            match rx.recv_timeout(IDLE_CLOSE - elapsed) {
                Ok(cmd) => Some(cmd),
                Err(RecvTimeoutError::Timeout) => {
                    close_device(&mut device_open, &mut owned_device);
                    None
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match rx.recv() {
                Ok(cmd) => Some(cmd),
                Err(_) => break,
            }
        };

        let Some(cmd) = cmd else { continue };
        match cmd {
            AudioCmd::Shutdown => break,
            AudioCmd::Stop { gen } => {
                if current.as_ref().is_some_and(|(g, _)| *g <= gen) {
                    unload_current(&mut current, &active_gen);
                    last_active = Instant::now();
                }
                clear_gen(&active_gen, gen);
            }
            AudioCmd::SetVolume(vol) => {
                if let Some((_, sound)) = current {
                    unsafe { ffi::SetSoundVolume(sound, vol.clamp(0.0, 1.0)) };
                }
            }
            AudioCmd::Play { gen, path, volume } => {
                unload_current(&mut current, &active_gen);
                // Skip superseded requests already replaced while queued.
                if active_gen.load(Ordering::Acquire) != gen {
                    continue;
                }
                let Some(ext) = file_ext(&path) else {
                    clear_gen(&active_gen, gen);
                    continue;
                };
                let bytes = match std::fs::read(&path) {
                    Ok(b) if !b.is_empty() && b.len() <= i32::MAX as usize => b,
                    Ok(_) => {
                        eprintln!("wordbook: {}: empty or oversized audio file", path.display());
                        clear_gen(&active_gen, gen);
                        continue;
                    }
                    Err(e) => {
                        eprintln!("wordbook: {}: {e}", path.display());
                        clear_gen(&active_gen, gen);
                        continue;
                    }
                };
                if !device_open {
                    if retry_at.is_some_and(|at| Instant::now() < at) {
                        clear_gen(&active_gen, gen);
                        continue;
                    }
                    let already = unsafe { ffi::IsAudioDeviceReady() };
                    if !already {
                        unsafe { ffi::InitAudioDevice() };
                    }
                    if !unsafe { ffi::IsAudioDeviceReady() } {
                        failed.store(true, Ordering::Relaxed);
                        retry_at = Some(Instant::now() + RETRY_AFTER);
                        clear_gen(&active_gen, gen);
                        continue;
                    }
                    device_open = true;
                    owned_device = !already;
                    failed.store(false, Ordering::Relaxed);
                    retry_at = None;
                }
                let Ok(ext_c) = CString::new(ext) else {
                    clear_gen(&active_gen, gen);
                    continue;
                };
                unsafe {
                    let wave = ffi::LoadWaveFromMemory(ext_c.as_ptr(), bytes.as_ptr(), bytes.len() as i32);
                    if !ffi::IsWaveValid(wave) {
                        eprintln!("wordbook: {}: failed to decode audio", path.display());
                        clear_gen(&active_gen, gen);
                        last_active = Instant::now();
                        continue;
                    }
                    let sound = ffi::LoadSoundFromWave(wave);
                    ffi::UnloadWave(wave);
                    if !ffi::IsSoundValid(sound) {
                        eprintln!("wordbook: {}: failed to load sound buffer", path.display());
                        clear_gen(&active_gen, gen);
                        last_active = Instant::now();
                        continue;
                    }
                    if active_gen.load(Ordering::Acquire) != gen {
                        ffi::UnloadSound(sound);
                        last_active = Instant::now();
                        continue;
                    }
                    ffi::SetSoundVolume(sound, volume.clamp(0.0, 1.0));
                    ffi::PlaySound(sound);
                    current = Some((gen, sound));
                }
            }
        }
    }
    unload_current(&mut current, &active_gen);
    close_device(&mut device_open, &mut owned_device);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_supported_audio_extensions() {
        assert!(supports(Path::new("ruler.mp3")));
        assert!(supports(Path::new("dir/WORD.MP3")));
        assert!(supports(Path::new("clip.wav")));
        assert!(supports(Path::new("clip.ogg")));
        assert!(supports(Path::new("clip.qoa")));
        assert!(!supports(Path::new("clip.m4a")));
        assert!(!supports(Path::new("clip.flac")));
        assert!(!supports(Path::new("no_ext")));
    }

    #[test]
    fn decodes_minimal_wav_in_memory() {
        // Minimal 16-bit mono PCM WAV header (44 bytes + 4 samples = 52 bytes).
        let mut wav = Vec::new();
        let data_bytes: u32 = 8;
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&1u16.to_le_bytes()); // mono
        wav.extend_from_slice(&22050u32.to_le_bytes());
        wav.extend_from_slice(&(22050u32 * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        wav.extend_from_slice(&[0u8; 8]);
        let ext = CString::new(".wav").unwrap();
        let wave = unsafe { ffi::LoadWaveFromMemory(ext.as_ptr(), wav.as_ptr(), wav.len() as i32) };
        let valid = unsafe { ffi::IsWaveValid(wave) };
        assert!(valid);
        assert_eq!(wave.frameCount, 4);
        assert_eq!(wave.sampleRate, 22050);
        unsafe { ffi::UnloadWave(wave) };
    }
}
