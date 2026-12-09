#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! My Pocket Vocabulary: learn the words of a textbook unit through small games, for
//! children on Gizlet handhelds and desktop Launchers.

mod ui;

use raylib_sys as ffi;

/// On Gizlet OS raylib draws straight to the display through KMS/DRM.
const KMS: bool = cfg!(feature = "gizlet-os");

#[cfg(unix)]
static QUIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(unix)]
extern "C" fn handle_stop(_: libc::c_int) {
    QUIT.store(true, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(unix)]
fn install_signal_handlers() {
    unsafe {
        libc::signal(libc::SIGTERM, handle_stop as *const () as libc::sighandler_t);
        libc::signal(libc::SIGINT, handle_stop as *const () as libc::sighandler_t);
    }
}

#[cfg(not(unix))]
fn install_signal_handlers() {}

fn quit_requested() -> bool {
    #[cfg(unix)]
    {
        QUIT.load(std::sync::atomic::Ordering::Relaxed)
    }
    #[cfg(not(unix))]
    {
        false
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        let version = option_env!("GIZLET_APP_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
        println!("wordbook {version}");
        return;
    }
    install_signal_handlers();

    let title = std::ffi::CString::new("My Pocket Vocabulary").unwrap();
    let capture = std::env::var_os("WORDBOOK_CAPTURE").is_some();
    // On the handheld, 0×0 takes the panel's own mode: 640×480 on the R36S,
    // 1024×768 on the R36MAX2. Asking for 640×480 there would draw into one
    // corner. The UI adapts cleanly to whatever window size it gets.
    let (w, h): (i32, i32) = if KMS {
        (0, 0)
    } else {
        std::env::var("WORDBOOK_WINDOW")
            .ok()
            .and_then(|s| {
                let (w, h) = s.split_once('x')?;
                Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
            })
            .unwrap_or((800, 600))
    };
    let mut flags = ffi::ConfigFlags::FLAG_VSYNC_HINT as u32;
    if !KMS {
        // MSAA costs the handheld's GPU bandwidth and can keep its EGL context
        // from being created; shapes there are smoothed by the ShapeAtlas and
        // `art.rs` instead. Keep HiDPI off during scripted captures so the
        // exported PNG matches `WORDBOOK_WINDOW` pixel-for-pixel.
        flags |= ffi::ConfigFlags::FLAG_WINDOW_RESIZABLE as u32 | ffi::ConfigFlags::FLAG_MSAA_4X_HINT as u32;
        if !capture {
            flags |= ffi::ConfigFlags::FLAG_WINDOW_HIGHDPI as u32;
        }
    }
    // A scripted run, for screenshots and checks, draws in a hidden window
    // and never becomes the frontmost app, so it does not interrupt whoever
    // is using the computer.
    if std::env::var_os("WORDBOOK_SCRIPT").is_some() {
        flags |= ffi::ConfigFlags::FLAG_WINDOW_UNFOCUSED as u32 | ffi::ConfigFlags::FLAG_WINDOW_HIDDEN as u32;
        #[cfg(target_os = "macos")]
        unsafe {
            extern "C" {
                fn glfwInitHint(hint: std::ffi::c_int, value: std::ffi::c_int);
            }
            // GLFW_COCOA_MENUBAR off: GLFW leaves the activation policy alone.
            glfwInitHint(0x0005_1002, 0);
        }
    }
    unsafe {
        ffi::SetTraceLogLevel(ffi::TraceLogLevel::LOG_WARNING as i32);
        ffi::SetConfigFlags(flags);
        ffi::InitWindow(w, h, title.as_ptr());
        if !ffi::IsWindowReady() || ffi::rlGetShaderIdDefault() == 0 {
            eprintln!("wordbook: the display could not be opened");
            std::process::exit(1);
        }
        if !KMS {
            ffi::SetWindowMinSize(320, 240);
        }
        ffi::SetExitKey(0);
        ffi::SetTargetFPS(60);
    }
    let profile = std::env::var("WORDBOOK_PROFILE").ok().filter(|v| !v.is_empty());
    let mut custom_batch = (KMS || profile.is_some()).then(|| {
        let (buffers, elements) = if KMS { (24, 4096) } else { (1, 8192) };
        Box::new(unsafe { ffi::rlLoadRenderBatch(buffers, elements) })
    });
    if let Some(batch) = &mut custom_batch {
        let ptr: *mut ffi::rlRenderBatch = batch.as_mut();
        unsafe { ffi::rlSetRenderBatchActive(ptr) };
        if let Some(label) = &profile {
            ui::canvas::profile_enable(ptr, label.clone());
        }
    }
    let mut app = ui::app::App::new();
    while !quit_requested() && !unsafe { ffi::WindowShouldClose() } && app.frame() {}
    ui::canvas::profile_report();
    app.close();
    drop(app);
    ui::canvas::shutdown();
    unsafe {
        if let Some(batch) = custom_batch {
            ffi::rlSetRenderBatchActive(std::ptr::null_mut());
            ffi::rlUnloadRenderBatch(*batch);
        }
        ffi::CloseWindow();
    }
}
