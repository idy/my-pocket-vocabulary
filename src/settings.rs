//! The profile's settings, in `settings.ini` in the save folder: where the
//! library is, the unit being learned, and how Listen reads.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub enum Folder {
    /// The TF2 card when it is mounted, else a folder in the save folder.
    Tf2,
    Path(PathBuf),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub folder: Folder,
    /// The unit Continue opens: `<book path>/<unit>` under the textbooks.
    pub unit: Option<String>,
    /// How many times Listen reads each word.
    pub reps: u32,
    /// Whether Listen reads the example after the word.
    pub example: bool,
    /// Minutes after which Listen stops; 0 for never.
    pub timer: u32,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { folder: Folder::Tf2, unit: None, reps: 3, example: true, timer: 0 }
    }
}

pub const REPS: [u32; 4] = [1, 2, 3, 5];
pub const TIMERS: [u32; 4] = [0, 10, 20, 30];

impl Settings {
    pub fn load(save: &Path) -> Settings {
        let text = std::fs::read_to_string(save.join("settings.ini")).unwrap_or_default();
        let mut s = Settings::default();
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            // A folder's name may end in a space, so only it is kept as written.
            let raw = value.strip_suffix('\r').unwrap_or(value);
            let value = raw.trim();
            let number = |choices: &[u32], or: u32| value.parse().ok().filter(|v| choices.contains(v)).unwrap_or(or);
            match key.trim() {
                "folder" if value == "tf2" => s.folder = Folder::Tf2,
                "folder" if Path::new(raw).is_absolute() => s.folder = Folder::Path(raw.into()),
                "unit" if crate::catalog::inside(value).is_some() => s.unit = Some(value.to_string()),
                "reps" => s.reps = number(&REPS, 3),
                "example" => s.example = value != "0",
                "timer" => s.timer = number(&TIMERS, 0),
                _ => {}
            }
        }
        s
    }

    pub fn store(&self, save: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(save)?;
        let folder = match &self.folder {
            Folder::Tf2 => "tf2".to_string(),
            Folder::Path(p) => p.display().to_string(),
        };
        let text = format!(
            "folder={folder}\nunit={}\nreps={}\nexample={}\ntimer={}\n",
            self.unit.as_deref().unwrap_or(""),
            self.reps,
            u8::from(self.example),
            self.timer,
        );
        let tmp = save.join("settings.ini.new");
        std::fs::write(&tmp, text)?;
        std::fs::rename(tmp, save.join("settings.ini"))
    }

    /// The library folder: the chosen folder, or the TF2 card when it is
    /// mounted, or `library` in the save folder.
    pub fn root(&self, tf2: Option<&Path>, save: &Path) -> PathBuf {
        match &self.folder {
            Folder::Tf2 => tf2.map(Path::to_path_buf).unwrap_or_else(|| save.join("library")),
            Folder::Path(p) => p.clone(),
        }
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
    fn keeps_the_chosen_settings() {
        let save = std::env::temp_dir().join(format!("wordbook-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&save);
        assert_eq!(Settings::load(&save), Settings::default());
        let chosen = Settings {
            folder: Folder::Path("/media/tf2/Words ".into()),
            unit: Some("en/cambridge/super-minds/1/u01".into()),
            reps: 5,
            example: false,
            timer: 20,
        };
        chosen.store(&save).unwrap();
        assert_eq!(Settings::load(&save), chosen);
        assert_eq!(chosen.root(None, &save), PathBuf::from("/media/tf2/Words "));
        assert_eq!(Settings::default().root(None, &save), save.join("library"));
        // An earlier version's settings: their unknown keys are ignored.
        std::fs::write(save.join("settings.ini"), "folder=tf2\nlesson=pep/u04\ncurve=sm2\nunit=../x\nreps=4\n")
            .unwrap();
        assert_eq!(Settings::load(&save), Settings::default());
        std::fs::remove_dir_all(save).unwrap();
        assert_eq!(step_in(&REPS, 3, 1), 5);
        assert_eq!(step_in(&REPS, 5, 1), 5);
        assert_eq!(step_in(&TIMERS, 0, -1), 0);
    }
}
