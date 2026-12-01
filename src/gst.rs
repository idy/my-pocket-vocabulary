//! Recordings through GStreamer, loaded when first needed rather than
//! linked, so the app builds without GStreamer's development files and a
//! computer without GStreamer still runs it, silently. Gizlet runtime 1
//! carries GStreamer with FFmpeg's decoders, and `gizlet-run` points it at
//! the runtime's plugins. Playback goes through `playbin`, sound only.
//!
//! Adapted from Shelf (https://github.com/idy/shelf), MIT License.

use libloading::Library;
use std::ffi::{c_char, c_int, c_uint, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

type GBool = c_int;
type Ptr = *mut c_void;

#[repr(C)]
struct GError {
    domain: u32,
    code: c_int,
    message: *mut c_char,
}

const STATE_NULL: c_int = 1;
const STATE_PLAYING: c_int = 4;
const MESSAGE_EOS: c_uint = 1;
const MESSAGE_ERROR: c_uint = 2;
const FLAG_VIDEO: c_uint = 0x1;
const FLAG_TEXT: c_uint = 0x4;

struct Api {
    _libs: Vec<Library>,
    init_check: unsafe extern "C" fn(*mut c_int, *mut c_void, *mut *mut GError) -> GBool,
    factory_make: unsafe extern "C" fn(*const c_char, *const c_char) -> Ptr,
    object_set: unsafe extern "C" fn(Ptr, *const c_char, ...),
    object_get: unsafe extern "C" fn(Ptr, *const c_char, ...),
    set_state: unsafe extern "C" fn(Ptr, c_int) -> c_int,
    get_bus: unsafe extern "C" fn(Ptr) -> Ptr,
    bus_pop_filtered: unsafe extern "C" fn(Ptr, c_uint) -> Ptr,
    mini_object_unref: unsafe extern "C" fn(Ptr),
    object_unref: unsafe extern "C" fn(Ptr),
    error_free: unsafe extern "C" fn(*mut GError),
    g_free: unsafe extern "C" fn(Ptr),
    filename_to_uri: unsafe extern "C" fn(*const c_char, *mut *mut GError) -> *mut c_char,
}

// The API's function pointers are only called from the UI thread;
// GStreamer itself is thread-safe.
unsafe impl Send for Api {}
unsafe impl Sync for Api {}

fn library_names() -> &'static [&'static str] {
    if cfg!(target_os = "macos") {
        &["libgstreamer-1.0.0.dylib", "libgobject-2.0.0.dylib", "libglib-2.0.0.dylib"]
    } else if cfg!(windows) {
        &["gstreamer-1.0-0.dll", "gobject-2.0-0.dll", "glib-2.0-0.dll"]
    } else {
        &["libgstreamer-1.0.so.0", "libgobject-2.0.so.0", "libglib-2.0.so.0"]
    }
}

fn search_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("WORDBOOK_GST_LIB").map(|d| vec![d.into()]).unwrap_or_default();
    if cfg!(target_os = "macos") {
        dirs.extend(
            ["/opt/homebrew/lib", "/usr/local/lib", "/Library/Frameworks/GStreamer.framework/Libraries"]
                .map(PathBuf::from),
        );
    }
    dirs
}

fn open_library(name: &str) -> Option<Library> {
    for dir in search_dirs() {
        let path = dir.join(name);
        if path.exists() {
            if let Ok(lib) = unsafe { Library::new(&path) } {
                return Some(lib);
            }
        }
    }
    unsafe { Library::new(name) }.ok()
}

impl Api {
    fn load() -> Result<Api, String> {
        let mut libs = Vec::new();
        for name in library_names() {
            libs.push(open_library(name).ok_or_else(|| format!("{name} not found"))?);
        }
        unsafe fn find<T: Copy>(libs: &[Library], name: &str) -> Result<T, String> {
            for lib in libs {
                if let Ok(sym) = lib.get::<T>(name.as_bytes()) {
                    return Ok(*sym);
                }
            }
            Err(format!("{name} missing"))
        }
        unsafe {
            Ok(Api {
                init_check: find(&libs, "gst_init_check")?,
                factory_make: find(&libs, "gst_element_factory_make")?,
                object_set: find(&libs, "g_object_set")?,
                object_get: find(&libs, "g_object_get")?,
                set_state: find(&libs, "gst_element_set_state")?,
                get_bus: find(&libs, "gst_element_get_bus")?,
                bus_pop_filtered: find(&libs, "gst_bus_pop_filtered")?,
                mini_object_unref: find(&libs, "gst_mini_object_unref")?,
                object_unref: find(&libs, "gst_object_unref")?,
                error_free: find(&libs, "g_error_free")?,
                g_free: find(&libs, "g_free")?,
                filename_to_uri: find(&libs, "gst_filename_to_uri")?,
                _libs: libs,
            })
        }
    }

    unsafe fn take_error(&self, err: *mut GError) -> String {
        if err.is_null() {
            return "unknown error".into();
        }
        let message = if (*err).message.is_null() {
            "unknown error".into()
        } else {
            CStr::from_ptr((*err).message).to_string_lossy().into_owned()
        };
        (self.error_free)(err);
        message
    }
}

static API: OnceLock<Result<Api, String>> = OnceLock::new();

fn api() -> Result<&'static Api, String> {
    API.get_or_init(|| {
        let api = Api::load()?;
        let mut err: *mut GError = std::ptr::null_mut();
        if unsafe { (api.init_check)(std::ptr::null_mut(), std::ptr::null_mut(), &mut err) } == 0 {
            return Err(unsafe { api.take_error(err) });
        }
        Ok(api)
    })
    .as_ref()
    .map_err(Clone::clone)
}

/// Whether GStreamer could be loaded, and why not.
pub fn available() -> Result<(), String> {
    api().map(|_| ())
}

/// One recording playing once.
pub struct Player {
    api: &'static Api,
    pipeline: Ptr,
    bus: Ptr,
    done: bool,
}

impl Player {
    /// Starts playing `path` at `volume` (0–1).
    pub fn play(path: &Path, volume: f64) -> Result<Player, String> {
        let api = api()?;
        let path = std::fs::canonicalize(path).map_err(|e| e.to_string())?;
        let cpath = CString::new(path.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
        unsafe {
            let mut err: *mut GError = std::ptr::null_mut();
            let uri = (api.filename_to_uri)(cpath.as_ptr(), &mut err);
            if uri.is_null() {
                return Err(api.take_error(err));
            }
            let pipeline = (api.factory_make)(c"playbin".as_ptr(), c"wordbook".as_ptr());
            if pipeline.is_null() {
                (api.g_free)(uri.cast());
                return Err("GStreamer has no playbin".into());
            }
            (api.object_set)(pipeline, c"uri".as_ptr(), uri, std::ptr::null::<c_char>());
            (api.g_free)(uri.cast());
            let mut flags: c_uint = 0;
            (api.object_get)(pipeline, c"flags".as_ptr(), &mut flags as *mut c_uint, std::ptr::null::<c_char>());
            flags &= !(FLAG_TEXT | FLAG_VIDEO);
            (api.object_set)(pipeline, c"flags".as_ptr(), flags, std::ptr::null::<c_char>());
            (api.object_set)(pipeline, c"volume".as_ptr(), volume.clamp(0.0, 1.0), std::ptr::null::<c_char>());
            let bus = (api.get_bus)(pipeline);
            (api.set_state)(pipeline, STATE_PLAYING);
            Ok(Player { api, pipeline, bus, done: false })
        }
    }

    /// Whether it played to its end or failed. Reads the stream's messages.
    pub fn finished(&mut self) -> bool {
        if !self.done {
            let msg = unsafe { (self.api.bus_pop_filtered)(self.bus, MESSAGE_EOS | MESSAGE_ERROR) };
            if !msg.is_null() {
                self.done = true;
                unsafe { (self.api.mini_object_unref)(msg) };
            }
        }
        self.done
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        unsafe {
            (self.api.set_state)(self.pipeline, STATE_NULL);
            if !self.bus.is_null() {
                (self.api.object_unref)(self.bus);
            }
            (self.api.object_unref)(self.pipeline);
        }
    }
}
