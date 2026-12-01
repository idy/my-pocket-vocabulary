//! My Pocket Vocabulary's logic, kept apart from the UI so it can be tested without a
//! display: the lessons on the card, memory curves, the study history,
//! the rules of the word challenge, best scores, settings, the TF2 card,
//! and the audio player it loads at run time.

pub mod badges;
pub mod curve;
pub mod game;
pub mod gst;
pub mod i18n;
pub mod images;
pub mod lesson;
pub mod natural;
pub mod places;
pub mod progress;
pub mod rng;
pub mod scores;
pub mod settings;
pub mod stats;
pub mod volume;

use std::path::PathBuf;

/// Where My Pocket Vocabulary keeps the profile's files: `GIZLET_SAVE_DIR`, or `./save`.
pub fn save_dir() -> PathBuf {
    std::env::var_os("GIZLET_SAVE_DIR").map(Into::into).unwrap_or_else(|| "save".into())
}

/// Seconds since the Unix epoch.
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// The local calendar day of a Unix time, counted from 1970-01-01.
pub fn local_day(t: i64) -> i64 {
    (t + utc_offset(t)).div_euclid(86_400)
}

/// Today's local day. `WORDBOOK_DAY_OFFSET` moves it, to try the next days' reviews.
pub fn today() -> i64 {
    let shift: i64 = std::env::var("WORDBOOK_DAY_OFFSET").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    local_day(now()) + shift
}

#[cfg(unix)]
fn utc_offset(t: i64) -> i64 {
    let time = t as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&time, &mut tm) }.is_null() {
        return 0;
    }
    tm.tm_gmtoff as i64
}

#[cfg(not(unix))]
fn utc_offset(_t: i64) -> i64 {
    0
}
