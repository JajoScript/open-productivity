// SPDX-License-Identifier: GPL-3.0-or-later

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::fsutil::write_atomic;

const FILE_NAME: &str = "preferences.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Es,
    En,
}

impl Language {
    pub const ALL: [Language; 2] = [Language::Es, Language::En];
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemePreference {
    pub const ALL: [ThemePreference; 3] = [
        ThemePreference::System,
        ThemePreference::Light,
        ThemePreference::Dark,
    ];
}

/// Whether the interface may animate. `System` follows the operating system.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MotionPreference {
    #[default]
    System,
    Still,
}

impl MotionPreference {
    pub const ALL: [MotionPreference; 2] = [MotionPreference::System, MotionPreference::Still];
}

/// Per-machine preferences stored in `preferences.json`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Preferences {
    pub last_workspace: Option<PathBuf>,
    /// `None` means use the system language.
    pub language: Option<Language>,
    pub theme: ThemePreference,
    pub sidebar_collapsed: bool,
    pub motion: MotionPreference,
    // Keys written by a newer version are kept so saving does not erase them.
    unknown: Map<String, Value>,
}

impl Preferences {
    /// A missing or unreadable file yields defaults. A value that is not recognized falls back
    /// to the default of its own key only. The file is not touched until `save`.
    pub fn load(config_dir: &Path) -> Preferences {
        let mut map: Map<String, Value> = fs::read(config_dir.join(FILE_NAME))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        fn take<T: serde::de::DeserializeOwned>(
            map: &mut Map<String, Value>,
            key: &str,
        ) -> Option<T> {
            map.remove(key).and_then(|v| serde_json::from_value(v).ok())
        }
        Preferences {
            last_workspace: take(&mut map, "last_workspace"),
            language: take(&mut map, "language"),
            theme: take(&mut map, "theme").unwrap_or_default(),
            sidebar_collapsed: take(&mut map, "sidebar_collapsed").unwrap_or_default(),
            motion: take(&mut map, "motion").unwrap_or_default(),
            unknown: map,
        }
    }

    pub fn save(&self, config_dir: &Path) -> io::Result<()> {
        fs::create_dir_all(config_dir)?;
        let mut map = self.unknown.clone();
        let mut put = |key: &str, value: Value| map.insert(key.to_owned(), value);
        put(
            "last_workspace",
            serde_json::to_value(&self.last_workspace)?,
        );
        if let Some(language) = self.language {
            put("language", serde_json::to_value(language)?);
        }
        put("theme", serde_json::to_value(self.theme)?);
        put("sidebar_collapsed", Value::Bool(self.sidebar_collapsed));
        put("motion", serde_json::to_value(self.motion)?);
        let json = serde_json::to_vec_pretty(&map)?;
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
            r#"{"last_workspace": "/a", "future": "dark", "nested": {"x": [1, 2]}}"#,
        )
        .unwrap();
        let mut prefs = Preferences::load(dir.path());
        prefs.last_workspace = Some(PathBuf::from("/b"));
        prefs.save(dir.path()).unwrap();

        let saved: Value =
            serde_json::from_slice(&fs::read(dir.path().join(FILE_NAME)).unwrap()).unwrap();
        assert_eq!(saved["last_workspace"], "/b");
        assert_eq!(saved["future"], "dark");
        assert_eq!(saved["nested"]["x"][1], 2);
    }

    fn load_str(json: &str) -> Preferences {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(FILE_NAME), json).unwrap();
        Preferences::load(dir.path())
    }

    #[test]
    fn every_preference_round_trips() {
        for language in Language::ALL {
            for theme in ThemePreference::ALL {
                for motion in MotionPreference::ALL {
                    let dir = tempfile::tempdir().unwrap();
                    let prefs = Preferences {
                        last_workspace: Some(PathBuf::from("/w")),
                        language: Some(language),
                        theme,
                        sidebar_collapsed: true,
                        motion,
                        ..Default::default()
                    };
                    prefs.save(dir.path()).unwrap();
                    assert_eq!(Preferences::load(dir.path()), prefs);
                }
            }
        }
    }

    #[test]
    fn defaults() {
        let prefs = Preferences::default();
        assert_eq!(prefs.language, None);
        assert_eq!(prefs.theme, ThemePreference::System);
        assert!(!prefs.sidebar_collapsed);
        assert_eq!(prefs.motion, MotionPreference::System);
    }

    #[test]
    fn motion_is_saved_with_its_contract_names() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = Preferences {
            motion: MotionPreference::Still,
            ..Default::default()
        };
        prefs.save(dir.path()).unwrap();
        let saved: Value =
            serde_json::from_slice(&fs::read(dir.path().join(FILE_NAME)).unwrap()).unwrap();
        assert_eq!(saved["motion"], "still");
        assert_eq!(
            load_str(r#"{"motion": "system"}"#).motion,
            MotionPreference::System
        );
    }

    #[test]
    fn unknown_motion_uses_the_default_and_keeps_the_rest() {
        let prefs = load_str(
            r#"{"last_workspace": "/a", "language": "en", "theme": "dark", "sidebar_collapsed": true, "motion": "wild"}"#,
        );
        assert_eq!(prefs.motion, MotionPreference::System);
        assert_eq!(prefs.last_workspace, Some(PathBuf::from("/a")));
        assert_eq!(prefs.language, Some(Language::En));
        assert_eq!(prefs.theme, ThemePreference::Dark);
        assert!(prefs.sidebar_collapsed);
        assert_eq!(
            load_str(r#"{"motion": 4}"#).motion,
            MotionPreference::System
        );
    }

    #[test]
    fn a_file_with_still_motion_keeps_it_when_another_key_is_bad() {
        let prefs = load_str(r#"{"motion": "still", "theme": 3}"#);
        assert_eq!(prefs.motion, MotionPreference::Still);
        assert_eq!(prefs.theme, ThemePreference::System);
    }

    #[test]
    fn file_from_previous_version_still_loads() {
        let prefs = load_str(r#"{"last_workspace": "/a"}"#);
        assert_eq!(prefs.last_workspace, Some(PathBuf::from("/a")));
        assert_eq!(prefs.language, None);
        assert_eq!(prefs.theme, ThemePreference::System);
        assert!(!prefs.sidebar_collapsed);
    }

    #[test]
    fn unrecognized_value_only_resets_its_own_key() {
        let all = r#""last_workspace": "/a", "language": "en", "theme": "dark", "sidebar_collapsed": true"#;
        for (bad, check) in [
            (r#""language": "fr""#, 0),
            (r#""theme": 3"#, 1),
            (r#""sidebar_collapsed": "x""#, 2),
        ] {
            let key = bad.split(':').next().unwrap();
            let kept: Vec<_> = all.split(", ").filter(|p| !p.starts_with(key)).collect();
            let prefs = load_str(&format!("{{{}, {bad}}}", kept.join(", ")));
            assert_eq!(prefs.last_workspace, Some(PathBuf::from("/a")), "{bad}");
            assert_eq!(
                prefs.language,
                if check == 0 { None } else { Some(Language::En) }
            );
            assert_eq!(
                prefs.theme,
                if check == 1 {
                    ThemePreference::System
                } else {
                    ThemePreference::Dark
                }
            );
            assert_eq!(prefs.sidebar_collapsed, check != 2);
        }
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
