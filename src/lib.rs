//! My Pocket Vocabulary's logic, kept apart from the UI so it can be tested
//! without a display: the online catalogue and its downloads, the textbook
//! tree on the card, lessons, practice, progress, settings, the TF2 card,
//! the power service, and the audio player it loads at run time.

pub mod art;
pub mod catalog;
pub mod gst;
pub mod i18n;
pub mod images;
pub mod lesson;
pub mod listen;
pub mod memory;
pub mod natural;
pub mod phonics;
pub mod places;
pub mod power;
pub mod practice;
pub mod print;
pub mod progress;
pub mod rng;
pub mod settings;
pub mod tree;
pub mod volume;
pub mod worksheet;

use std::path::{Path, PathBuf};

/// Where My Pocket Vocabulary keeps the profile's files: `GIZLET_SAVE_DIR`, or `./save`.
pub fn save_dir() -> PathBuf {
    std::env::var_os("GIZLET_SAVE_DIR").map(Into::into).unwrap_or_else(|| "save".into())
}

/// Replaces `to` with `from`, handling Windows where `rename` can fail if `to` exists.
pub fn replace_file(from: &Path, to: &Path) -> std::io::Result<()> {
    match std::fs::rename(from, to) {
        Ok(()) => Ok(()),
        #[cfg(windows)]
        Err(_) if to.exists() => {
            let _ = std::fs::remove_file(to);
            std::fs::rename(from, to)
        }
        Err(e) => Err(e),
    }
}

/// Seconds since the Unix epoch.
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// The local calendar day of a Unix time, counted from 1970-01-01.
pub fn local_day(t: i64) -> i64 {
    (t + utc_offset(t)).div_euclid(86_400)
}

/// Today's local day.
pub fn today() -> i64 {
    local_day(now())
}

/// Days since 1970-01-01 for a Gregorian calendar date (Howard Hinnant's algorithm).
#[cfg(any(windows, test))]
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = (y - era * 400) as u64;
    let m = month as u64;
    let d = day as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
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

#[cfg(windows)]
fn utc_offset(t: i64) -> i64 {
    #[repr(C)]
    struct CrtTm {
        tm_sec: std::ffi::c_int,
        tm_min: std::ffi::c_int,
        tm_hour: std::ffi::c_int,
        tm_mday: std::ffi::c_int,
        tm_mon: std::ffi::c_int,
        tm_year: std::ffi::c_int,
        tm_wday: std::ffi::c_int,
        tm_yday: std::ffi::c_int,
        tm_isdst: std::ffi::c_int,
    }
    extern "C" {
        fn _localtime64_s(tm: *mut CrtTm, time: *const i64) -> std::ffi::c_int;
    }
    let mut tm: CrtTm = unsafe { std::mem::zeroed() };
    if unsafe { _localtime64_s(&mut tm, &t) } != 0 {
        return 0;
    }
    let days = days_from_civil(tm.tm_year as i64 + 1900, (tm.tm_mon + 1) as u32, tm.tm_mday as u32);
    let local_secs = days * 86_400 + tm.tm_hour as i64 * 3600 + tm.tm_min as i64 * 60 + tm.tm_sec as i64;
    local_secs - t
}

#[cfg(not(any(unix, windows)))]
fn utc_offset(_t: i64) -> i64 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_days_and_timezone_offset_are_sane() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        assert_eq!(days_from_civil(2024, 2, 29), 19_782);
        let off = utc_offset(now());
        assert!((-14 * 3600..=14 * 3600).contains(&off), "unexpected UTC offset {off}");
    }

    #[test]
    fn replace_file_overwrites_existing_target() {
        let dir = std::env::temp_dir().join(format!("wordbook-replace-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("a.new");
        let dst = dir.join("a");
        std::fs::write(&dst, b"old").unwrap();
        std::fs::write(&src, b"new").unwrap();
        replace_file(&src, &dst).unwrap();
        assert_eq!(std::fs::read(&dst).unwrap(), b"new");
        assert!(!src.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
