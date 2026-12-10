//! The profile's settings, in `settings.ini` in the save folder: the unit
//! being learned, how Listen reads, and worksheet defaults.

use std::path::Path;

/// Worksheet layout template saved in `settings.ini`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintTemplate {
    Dictation,
    Trace,
}

impl PrintTemplate {
    pub fn as_str(self) -> &'static str {
        match self {
            PrintTemplate::Dictation => "dictation",
            PrintTemplate::Trace => "trace",
        }
    }

    pub fn from_str_or_default(s: &str) -> PrintTemplate {
        match s {
            "trace" => PrintTemplate::Trace,
            _ => PrintTemplate::Dictation,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// The unit Continue opens: `<book path>/<unit>` under the textbooks.
    pub unit: Option<String>,
    /// How many times Listen reads each word.
    pub reps: u32,
    /// Whether Listen reads the example after the word.
    pub example: bool,
    /// Minutes after which Listen stops; 0 for never.
    pub timer: u32,
    /// Whether Learn shows English phonics breakdown by default.
    pub phonics: bool,
    /// Default worksheet template (`dictation` or `trace`).
    pub print_template: PrintTemplate,
    /// Whether unit worksheets shuffle word order by default.
    pub print_shuffle: bool,
    /// Whether worksheets include the tear-off answer key at the footer.
    pub print_answer_key: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            unit: None,
            reps: 3,
            example: true,
            timer: 0,
            phonics: true,
            print_template: PrintTemplate::Dictation,
            print_shuffle: true,
            print_answer_key: true,
        }
    }
}

pub const REPS: [u32; 4] = [1, 2, 3, 5];
pub const TIMERS: [u32; 4] = [0, 10, 20, 30];

impl Settings {
    pub fn load(save: &Path) -> Settings {
        let text = std::fs::read_to_string(save.join("settings.ini")).unwrap_or_default();
        let mut s = Settings::default();
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            let value = value.strip_suffix('\r').unwrap_or(value).trim();
            let number = |choices: &[u32], or: u32| value.parse().ok().filter(|v| choices.contains(v)).unwrap_or(or);
            match key.trim() {
                // Legacy `folder=` lines from older versions are silently ignored.
                "unit" if crate::catalog::inside(value).is_some() => s.unit = Some(value.to_string()),
                "reps" => s.reps = number(&REPS, 3),
                "example" => s.example = value != "0",
                "timer" => s.timer = number(&TIMERS, 0),
                "phonics" => {
                    s.phonics = match value {
                        "0" => false,
                        "1" => true,
                        _ => true,
                    }
                }
                "print_template" => s.print_template = PrintTemplate::from_str_or_default(value),
                "print_shuffle" => {
                    s.print_shuffle = match value {
                        "0" => false,
                        "1" => true,
                        _ => true,
                    }
                }
                "print_answer_key" => {
                    s.print_answer_key = match value {
                        "0" => false,
                        "1" => true,
                        _ => true,
                    }
                }
                _ => {}
            }
        }
        s
    }

    pub fn store(&self, save: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(save)?;
        let text = format!(
            "unit={}\nreps={}\nexample={}\ntimer={}\nphonics={}\nprint_template={}\nprint_shuffle={}\nprint_answer_key={}\n",
            self.unit.as_deref().unwrap_or(""),
            self.reps,
            u8::from(self.example),
            self.timer,
            u8::from(self.phonics),
            self.print_template.as_str(),
            u8::from(self.print_shuffle),
            u8::from(self.print_answer_key),
        );
        let tmp = save.join("settings.ini.new");
        std::fs::write(&tmp, text)?;
        crate::replace_file(&tmp, &save.join("settings.ini"))
    }
}

/// The value `step` places after `current` in `choices`, without wrapping.
pub fn step_in(choices: &[u32], current: u32, step: i32) -> u32 {
    let i = choices.iter().position(|&c| c == current).unwrap_or(0) as i32;
    choices[(i + step).clamp(0, choices.len() as i32 - 1) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_chosen_settings_and_ignores_legacy_folder() {
        let save = std::env::temp_dir().join(format!("wordbook-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&save);
        assert_eq!(Settings::load(&save), Settings::default());
        let chosen = Settings {
            unit: Some("en/cambridge/super-minds/1/u01".into()),
            reps: 5,
            example: false,
            timer: 20,
            phonics: false,
            print_template: PrintTemplate::Trace,
            print_shuffle: false,
            print_answer_key: false,
        };
        chosen.store(&save).unwrap();
        let written = std::fs::read_to_string(save.join("settings.ini")).unwrap();
        assert!(!written.contains("folder="), "store() must not write legacy folder=");
        assert_eq!(Settings::load(&save), chosen);

        // Legacy settings.ini with `folder=tf2` or `folder=/media/...` preserves all other settings.
        std::fs::write(
            save.join("settings.ini"),
            "folder=/media/emmc/p3\nunit=en/cambridge/super-minds/1/u01\nreps=5\nexample=0\ntimer=20\nphonics=0\nprint_template=trace\nprint_shuffle=0\nprint_answer_key=0\n",
        )
        .unwrap();
        assert_eq!(Settings::load(&save), chosen);

        // Unknown values fall back to defaults.
        std::fs::write(
            save.join("settings.ini"),
            "folder=tf2\nlesson=pep/u04\ncurve=sm2\nunit=../x\nreps=4\nphonics=maybe\nprint_template=unknown\nprint_shuffle=9\nprint_answer_key=x\n",
        )
        .unwrap();
        assert_eq!(Settings::load(&save), Settings::default());
        std::fs::remove_dir_all(save).unwrap();
        assert_eq!(step_in(&REPS, 3, 1), 5);
        assert_eq!(step_in(&REPS, 5, 1), 5);
        assert_eq!(step_in(&TIMERS, 0, -1), 0);
    }
}
