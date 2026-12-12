// SPDX-License-Identifier: GPL-3.0-or-later

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::fsutil::write_atomic;

const FILE_NAME: &str = "preferences.json";

/// Per-machine preferences stored in `preferences.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Preferences {
    pub last_workspace: Option<PathBuf>,
    // Keys written by a newer version are kept so saving does not erase them.
    #[serde(flatten)]
    unknown: Map<String, Value>,
}

impl Preferences {
    /// A missing or unreadable file yields defaults. The file is not touched until `save`.
    pub fn load(config_dir: &Path) -> Preferences {
        fs::read(config_dir.join(FILE_NAME))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, config_dir: &Path) -> io::Result<()> {
        fs::create_dir_all(config_dir)?;
        let json = serde_json::to_vec_pretty(self)?;
        write_atomic(&config_dir.join(FILE_NAME), &json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_gives_defaults_and_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = Preferences::load(dir.path());
        assert_eq!(prefs, Preferences::default());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn damaged_file_gives_defaults_and_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        fs::write(&path, "{ not json").unwrap();
        assert_eq!(Preferences::load(dir.path()), Preferences::default());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ not json");
    }

    #[test]
    fn round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("nested/config");
        let prefs = Preferences {
            last_workspace: Some(PathBuf::from("/some/workspace")),
            ..Default::default()
        };
        prefs.save(&config).unwrap();
        assert_eq!(Preferences::load(&config), prefs);
    }

    #[test]
    fn unknown_keys_survive_a_save() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join(FILE_NAME),
            r#"{"last_workspace": "/a", "theme": "dark", "nested": {"x": [1, 2]}}"#,
        )
        .unwrap();
        let mut prefs = Preferences::load(dir.path());
        prefs.last_workspace = Some(PathBuf::from("/b"));
        prefs.save(dir.path()).unwrap();

        let saved: Value =
            serde_json::from_slice(&fs::read(dir.path().join(FILE_NAME)).unwrap()).unwrap();
        assert_eq!(saved["last_workspace"], "/b");
        assert_eq!(saved["theme"], "dark");
        assert_eq!(saved["nested"]["x"][1], 2);
    }

    #[test]
    fn save_leaves_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        Preferences::default().save(dir.path()).unwrap();
        let names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, [FILE_NAME]);
    }
}
