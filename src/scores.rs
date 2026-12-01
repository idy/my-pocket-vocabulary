//! Best scores and stars, per word set and mode, in `scores.json` in the
//! save folder.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const FILE: &str = "scores.json";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Best {
    pub score: u32,
    pub stars: u8,
}

#[derive(Default)]
pub struct Scores {
    path: PathBuf,
    map: BTreeMap<String, Best>,
}

impl Scores {
    pub fn load(save: &Path) -> Scores {
        let path = save.join(FILE);
        let map = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Scores { path, map }
    }

    pub fn get(&self, key: &str) -> Best {
        self.map.get(key).copied().unwrap_or_default()
    }

    /// Keeps a level's score and stars. True when the score is a new best.
    pub fn submit(&mut self, key: &str, score: u32, stars: u8) -> std::io::Result<bool> {
        let best = self.map.entry(key.to_string()).or_default();
        let new = score > best.score;
        best.score = best.score.max(score);
        best.stars = best.stars.max(stars);
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("json.new");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&self.map).map_err(std::io::Error::other)?)?;
        std::fs::rename(tmp, &self.path)?;
        Ok(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_best() {
        let save = std::env::temp_dir().join(format!("wordbook-scores-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&save);
        let mut s = Scores::load(&save);
        assert_eq!(s.get("u04|mixed"), Best::default());
        assert!(s.submit("u04|mixed", 900, 2).unwrap());
        assert!(!s.submit("u04|mixed", 500, 3).unwrap());
        assert_eq!(Scores::load(&save).get("u04|mixed"), Best { score: 900, stars: 3 });
        std::fs::remove_dir_all(save).unwrap();
    }
}
