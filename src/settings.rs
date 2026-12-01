//! The profile's settings, in `settings.ini` in the save folder: the library
//! folder, the unit being learned, the memory curve, the difficulty, how
//! many words a level asks and new words a day, and the last mode and word
//! set played.

use crate::curve::Curve;
use crate::game::{Difficulty, Mode, Scope};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub enum Folder {
    /// The TF2 card, wherever it is mounted.
    Tf2,
    Path(PathBuf),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub folder: Folder,
    /// The unit This unit means.
    pub lesson: Option<String>,
    pub curve: Curve,
    pub difficulty: Difficulty,
    pub level_size: u32,
    pub new_per_day: u32,
    pub mode: Mode,
    pub scope: Scope,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            folder: Folder::Tf2,
            lesson: None,
            curve: Curve::Ebbinghaus,
            difficulty: Difficulty::Normal,
            level_size: 6,
            new_per_day: 6,
            mode: Mode::Mixed,
            scope: Scope::Unit,
        }
    }
}

pub const LEVEL_CHOICES: [u32; 4] = [6, 10, 15, 20];
pub const NEW_CHOICES: [u32; 4] = [3, 6, 10, 15];

impl Settings {
    pub fn load(save: &Path) -> Settings {
        let text = std::fs::read_to_string(save.join("settings.ini")).unwrap_or_default();
        let mut s = Settings::default();
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            let value = value.strip_suffix('\r').unwrap_or(value);
            let number = |choices: &[u32], or: u32| value.trim().parse().ok().filter(|v| choices.contains(v)).unwrap_or(or);
            match key.trim() {
                "folder" if value == "tf2" => s.folder = Folder::Tf2,
                "folder" if Path::new(value).is_absolute() => s.folder = Folder::Path(value.into()),
                "lesson" if !value.trim().is_empty() => s.lesson = Some(value.trim().to_string()),
                "curve" => s.curve = Curve::parse(value).unwrap_or_default(),
                "difficulty" => s.difficulty = Difficulty::parse(value).unwrap_or(Difficulty::Normal),
                "level" => s.level_size = number(&LEVEL_CHOICES, 6),
                "new_per_day" => s.new_per_day = number(&NEW_CHOICES, 6),
                "mode" => s.mode = Mode::parse(value).unwrap_or(Mode::Mixed),
                "scope" => s.scope = Scope::parse(value).unwrap_or(Scope::Unit),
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
            "folder={folder}\nlesson={}\ncurve={}\ndifficulty={}\nlevel={}\nnew_per_day={}\nmode={}\nscope={}\n",
            self.lesson.as_deref().unwrap_or(""),
            self.curve.name(),
            self.difficulty.name(),
            self.level_size,
            self.new_per_day,
            self.mode.name(),
            self.scope.name(),
        );
        let tmp = save.join("settings.ini.new");
        std::fs::write(&tmp, text)?;
        std::fs::rename(tmp, save.join("settings.ini"))
    }

    /// The library folder: the chosen folder, or the TF2 card when it is
    /// mounted. Nothing when the TF2 card is chosen and absent.
    pub fn root(&self, tf2: Option<&Path>) -> Option<PathBuf> {
        match &self.folder {
            Folder::Tf2 => tf2.map(Path::to_path_buf),
            Folder::Path(p) => Some(p.clone()),
        }
    }
}

/// The value `step` places after `current` in `choices`, wrapping around.
pub fn next_in<T: Copy + PartialEq>(choices: &[T], current: T, step: i32) -> T {
    let i = choices.iter().position(|&c| c == current).unwrap_or(0) as i32;
    choices[(i + step).rem_euclid(choices.len() as i32) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_chosen_settings() {
        let save = std::env::temp_dir().join(format!("wordbook-settings-{}", std::process::id()));
        assert_eq!(Settings::load(&save), Settings::default());
        let chosen = Settings {
            folder: Folder::Path("/media/tf2/Words ".into()),
            lesson: Some("cn-pep-english-3a-2012/u04".into()),
            curve: Curve::Sm2,
            difficulty: Difficulty::Hard,
            level_size: 15,
            new_per_day: 15,
            mode: Mode::Typo,
            scope: Scope::Mistakes,
        };
        chosen.store(&save).unwrap();
        assert_eq!(Settings::load(&save), chosen);
        assert_eq!(chosen.root(None), Some(PathBuf::from("/media/tf2/Words ")));
        std::fs::write(save.join("settings.ini"), "folder=relative\nlevel=4\ncurve=x\nmode=\n").unwrap();
        assert_eq!(Settings::load(&save), Settings::default());
        std::fs::remove_dir_all(save).unwrap();
        assert_eq!(next_in(&LEVEL_CHOICES, 20, 1), 6);
        assert_eq!(next_in(&Curve::ALL, Curve::Ebbinghaus, -1), Curve::Cram);
    }
}
