//! My Pocket Vocabulary: learn the words of a textbook unit through small games, for
//! children on Gizlet handhelds.

mod ui;

use raylib_sys as ffi;

fn main() {
    let title = std::ffi::CString::new("My Pocket Vocabulary").unwrap();
    let window = std::env::var("WORDBOOK_WINDOW").ok().and_then(|s| {
        let (w, h) = s.split_once('x')?;
        Some((w.parse().ok()?, h.parse().ok()?))
    });
    let (w, h): (i32, i32) = window.unwrap_or((640, 480));
    unsafe {
        ffi::SetTraceLogLevel(ffi::TraceLogLevel::LOG_WARNING as i32);
        // A scripted run, for screenshots, opens without taking the keyboard.
        let unfocused = if std::env::var_os("WORDBOOK_SCRIPT").is_some() {
            ffi::ConfigFlags::FLAG_WINDOW_UNFOCUSED as u32
        } else {
            0
        };
        ffi::SetConfigFlags(
            ffi::ConfigFlags::FLAG_WINDOW_RESIZABLE as u32
                | ffi::ConfigFlags::FLAG_VSYNC_HINT as u32
                | ffi::ConfigFlags::FLAG_MSAA_4X_HINT as u32
                | unfocused,
        );
        ffi::InitWindow(w, h, title.as_ptr());
        ffi::SetExitKey(0);
        ffi::SetTargetFPS(60);
    }
    let mut app = ui::app::App::new();
    while !unsafe { ffi::WindowShouldClose() } && app.frame() {}
    app.close();
    unsafe { ffi::CloseWindow() };
}
