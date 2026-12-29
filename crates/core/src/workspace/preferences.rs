// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::domain::Language;
use crate::fsutil::write_atomic;

const FILE_NAME: &str = "preferences.json";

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

/// How a list of tasks is shown. The next views (week, board) are one more variant each.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskView {
    #[default]
    List,
    Week,
    Kanban,
    Eisenhower,
}

impl TaskView {
    pub const ALL: [TaskView; 4] = [
        TaskView::List,
        TaskView::Week,
        TaskView::Kanban,
        TaskView::Eisenhower,
    ];

    /// Whether the list can be shown this way. Today has a single day: no week.
    pub fn fits_today(self) -> bool {
        self != TaskView::Week
    }
}

/// How many workspaces the list of recent ones keeps.
pub const MAX_RECENT_WORKSPACES: usize = 5;

/// A workspace that was opened before, as the welcome screen lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentWorkspace {
    pub name: String,
    pub path: PathBuf,
}

/// Per-machine preferences stored in `preferences.json`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Preferences {
    pub last_workspace: Option<PathBuf>,
    /// The most recent first, without repeated paths, at most `MAX_RECENT_WORKSPACES`.
    recent_workspaces: Vec<RecentWorkspace>,
    /// `None` means use the system language.
    pub language: Option<Language>,
    pub theme: ThemePreference,
    pub sidebar_collapsed: bool,
    pub motion: MotionPreference,
    /// The ids of the groups whose subgroups are shown. They are unique, so those of every
    /// workspace share the list.
    pub expanded_groups: Vec<String>,
    /// The view each list remembers, by its key: `today`, `inbox`, `scheduled`, `all` or the id
    /// of a group. A list that is not here is shown as a list.
    task_views: BTreeMap<String, TaskView>,
    // Keys written by a newer version are kept so saving does not erase them.
    unknown: Map<String, Value>,
}

/// The entries of the list that can be read, the first of each path, up to the maximum. One
/// that is damaged is dropped without touching the others.
fn read_recent(value: Option<Value>) -> Vec<RecentWorkspace> {
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    let mut list: Vec<RecentWorkspace> = Vec::new();
    for item in items {
        let Ok(entry) = serde_json::from_value::<RecentWorkspace>(item) else {
            continue;
        };
        if !list.iter().any(|known| known.path == entry.path) {
            list.push(entry);
        }
    }
    list.truncate(MAX_RECENT_WORKSPACES);
    list
}

/// The ids that can be read, without repeating them.
fn read_expanded(value: Option<Value>) -> Vec<String> {
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    let mut list: Vec<String> = Vec::new();
    for item in items {
        if let Value::String(id) = item
            && uuid::Uuid::parse_str(&id).is_ok()
            && !list.contains(&id)
        {
            list.push(id);
        }
    }
    list
}

/// The views that can be read, by list. One that is not recognized (a newer version's) is
/// dropped, and its list is a list again, without touching the others.
fn read_views(value: Option<Value>) -> BTreeMap<String, TaskView> {
    let Some(Value::Object(items)) = value else {
        return BTreeMap::new();
    };
    items
        .into_iter()
        .filter_map(|(key, value)| Some((key, serde_json::from_value(value).ok()?)))
        .filter(|(_, view)| *view != TaskView::List)
        .collect()
}

impl Preferences {
    /// The view of the list `key`, as a list if none was chosen.
    pub fn task_view(&self, key: &str) -> TaskView {
        self.task_views.get(key).copied().unwrap_or_default()
    }

    /// `true` if it changed. Choosing the list view forgets the entry.
    pub fn set_task_view(&mut self, key: &str, view: TaskView) -> bool {
        if view == self.task_view(key) {
            return false;
        }
        if view == TaskView::List {
            self.task_views.remove(key);
        } else {
            self.task_views.insert(key.to_owned(), view);
        }
        true
    }

    /// Forgets the views of the groups that `keep` does not know any more.
    pub fn retain_task_views(&mut self, keep: impl Fn(&str) -> bool) -> bool {
        let before = self.task_views.len();
        self.task_views.retain(|key, _| keep(key));
        self.task_views.len() != before
    }

    pub fn recent_workspaces(&self) -> &[RecentWorkspace] {
        &self.recent_workspaces
    }

    /// Puts the workspace first, with the name it has now. `true` if the list changed.
    pub fn remember_recent(&mut self, name: &str, path: &Path) -> bool {
        let entry = RecentWorkspace {
            name: name.to_owned(),
            path: path.to_path_buf(),
        };
        if self.recent_workspaces.first() == Some(&entry) {
            return false;
        }
        self.recent_workspaces
            .retain(|known| known.path != entry.path);
        self.recent_workspaces.insert(0, entry);
        self.recent_workspaces.truncate(MAX_RECENT_WORKSPACES);
        true
    }

    /// Takes the path off the list. The folder is not touched. `true` if it was there.
    pub fn forget_recent(&mut self, path: &Path) -> bool {
        let before = self.recent_workspaces.len();
        self.recent_workspaces.retain(|known| known.path != path);
        self.recent_workspaces.len() != before
    }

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
            recent_workspaces: read_recent(map.remove("recent_workspaces")),
            language: take(&mut map, "language"),
            theme: take(&mut map, "theme").unwrap_or_default(),
            sidebar_collapsed: take(&mut map, "sidebar_collapsed").unwrap_or_default(),
            motion: take(&mut map, "motion").unwrap_or_default(),
            expanded_groups: read_expanded(map.remove("expanded_groups")),
            task_views: read_views(map.remove("task_views")),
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
        put(
            "recent_workspaces",
            serde_json::to_value(&self.recent_workspaces)?,
        );
        put("theme", serde_json::to_value(self.theme)?);
        put("sidebar_collapsed", Value::Bool(self.sidebar_collapsed));
        put("motion", serde_json::to_value(self.motion)?);
        put(
            "expanded_groups",
            serde_json::to_value(&self.expanded_groups)?,
        );
        put("task_views", serde_json::to_value(&self.task_views)?);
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
    fn views_round_trip_and_the_list_view_is_not_saved() {
        let dir = tempfile::tempdir().unwrap();
        let mut prefs = Preferences::default();
        assert!(prefs.set_task_view("all", TaskView::Eisenhower));
        assert!(!prefs.set_task_view("all", TaskView::Eisenhower));
        assert!(prefs.set_task_view("today", TaskView::Eisenhower));
        assert!(prefs.set_task_view("today", TaskView::List));
        assert!(prefs.set_task_view("inbox", TaskView::Kanban));
        prefs.save(dir.path()).unwrap();
        let loaded = Preferences::load(dir.path());
        assert_eq!(loaded, prefs);
        assert_eq!(loaded.task_view("all"), TaskView::Eisenhower);
        assert_eq!(loaded.task_view("today"), TaskView::List);
        assert_eq!(loaded.task_view("inbox"), TaskView::Kanban);
        assert_eq!(loaded.task_view("never"), TaskView::List);
    }

    #[test]
    fn an_unknown_view_is_a_list_and_the_rest_of_the_file_stays() {
        let prefs = load_str(
            r#"{"last_workspace": "/a", "theme": "dark", "task_views": {"all": "gantt", "inbox": "eisenhower", "today": 3}}"#,
        );
        assert_eq!(prefs.task_view("all"), TaskView::List);
        assert_eq!(prefs.task_view("today"), TaskView::List);
        assert_eq!(prefs.task_view("inbox"), TaskView::Eisenhower);
        assert_eq!(prefs.last_workspace, Some(PathBuf::from("/a")));
        assert_eq!(prefs.theme, ThemePreference::Dark);
        assert_eq!(
            load_str(r#"{"task_views": "oops", "theme": "dark"}"#).theme,
            ThemePreference::Dark
        );
    }

    #[test]
    fn views_of_groups_that_are_gone_can_be_forgotten() {
        let mut prefs = Preferences::default();
        prefs.set_task_view("all", TaskView::Eisenhower);
        prefs.set_task_view("gone", TaskView::Eisenhower);
        assert!(prefs.retain_task_views(|key| key != "gone"));
        assert_eq!(prefs.task_view("gone"), TaskView::List);
        assert_eq!(prefs.task_view("all"), TaskView::Eisenhower);
        assert!(!prefs.retain_task_views(|_| true));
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

    fn recent(prefs: &Preferences) -> Vec<(&str, &str)> {
        prefs
            .recent_workspaces()
            .iter()
            .map(|r| (r.name.as_str(), r.path.to_str().unwrap()))
            .collect()
    }

    #[test]
    fn a_file_without_the_list_has_none_and_keeps_the_last_workspace() {
        let prefs = load_str(r#"{"last_workspace": "/a"}"#);
        assert!(prefs.recent_workspaces().is_empty());
        assert_eq!(prefs.last_workspace, Some(PathBuf::from("/a")));
    }

    #[test]
    fn the_most_recent_is_first_and_a_repeated_path_moves_up_with_its_new_name() {
        let mut prefs = Preferences::default();
        assert!(prefs.remember_recent("A", Path::new("/a")));
        assert!(prefs.remember_recent("B", Path::new("/b")));
        assert!(prefs.remember_recent("C", Path::new("/c")));
        assert_eq!(recent(&prefs), [("C", "/c"), ("B", "/b"), ("A", "/a")]);
        assert!(prefs.remember_recent("A2", Path::new("/a")));
        assert_eq!(recent(&prefs), [("A2", "/a"), ("C", "/c"), ("B", "/b")]);
    }

    #[test]
    fn remembering_what_is_already_first_changes_nothing() {
        let mut prefs = Preferences::default();
        prefs.remember_recent("A", Path::new("/a"));
        assert!(!prefs.remember_recent("A", Path::new("/a")));
        assert_eq!(recent(&prefs), [("A", "/a")]);
    }

    #[test]
    fn only_five_are_kept_and_the_oldest_goes() {
        let mut prefs = Preferences::default();
        for n in 0..8 {
            prefs.remember_recent(&format!("W{n}"), Path::new(&format!("/w{n}")));
        }
        let names: Vec<_> = prefs.recent_workspaces().iter().map(|r| &r.name).collect();
        assert_eq!(names, ["W7", "W6", "W5", "W4", "W3"]);
    }

    #[test]
    fn forgetting_takes_only_that_entry_off() {
        let mut prefs = Preferences::default();
        prefs.remember_recent("A", Path::new("/a"));
        prefs.remember_recent("B", Path::new("/b"));
        assert!(prefs.forget_recent(Path::new("/a")));
        assert!(!prefs.forget_recent(Path::new("/a")));
        assert_eq!(recent(&prefs), [("B", "/b")]);
    }

    #[test]
    fn the_list_survives_a_save_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let mut prefs = Preferences::default();
        prefs.remember_recent("A", Path::new("/a"));
        prefs.remember_recent("B", Path::new("/b"));
        prefs.save(dir.path()).unwrap();
        let saved: Value =
            serde_json::from_slice(&fs::read(dir.path().join(FILE_NAME)).unwrap()).unwrap();
        assert_eq!(saved["recent_workspaces"][0]["name"], "B");
        assert_eq!(saved["recent_workspaces"][1]["path"], "/a");
        assert_eq!(Preferences::load(dir.path()), prefs);
    }

    #[test]
    fn a_file_with_repeated_paths_or_too_many_entries_is_read_in_its_own_order() {
        let prefs = load_str(
            r#"{"recent_workspaces": [
                {"name": "A", "path": "/a"}, {"name": "B", "path": "/b"},
                {"name": "A again", "path": "/a"}, {"name": "C", "path": "/c"},
                {"name": "D", "path": "/d"}, {"name": "E", "path": "/e"},
                {"name": "F", "path": "/f"}, {"name": "G", "path": "/g"}]}"#,
        );
        assert_eq!(
            recent(&prefs),
            [
                ("A", "/a"),
                ("B", "/b"),
                ("C", "/c"),
                ("D", "/d"),
                ("E", "/e")
            ]
        );
    }

    #[test]
    fn a_damaged_entry_is_dropped_and_the_rest_of_the_file_is_kept() {
        let prefs = load_str(
            r#"{"last_workspace": "/a", "theme": "dark", "future": 1,
                "recent_workspaces": [
                {"name": "A", "path": "/a"}, 7, {"name": "no path"},
                {"name": 3, "path": "/x"}, {"path": "/no-name"}, null,
                {"name": "B", "path": "/b"}]}"#,
        );
        assert_eq!(recent(&prefs), [("A", "/a"), ("B", "/b")]);
        assert_eq!(prefs.last_workspace, Some(PathBuf::from("/a")));
        assert_eq!(prefs.theme, ThemePreference::Dark);
        assert_eq!(prefs.unknown["future"], 1);
    }

    #[test]
    fn a_list_that_is_not_a_list_gives_none_and_the_rest_is_kept() {
        for bad in [r#""x""#, "4", "null", r#"{"name": "A", "path": "/a"}"#] {
            let prefs = load_str(&format!(
                r#"{{"theme": "light", "recent_workspaces": {bad}}}"#
            ));
            assert!(prefs.recent_workspaces().is_empty(), "{bad}");
            assert_eq!(prefs.theme, ThemePreference::Light, "{bad}");
        }
    }

    #[test]
    fn unknown_keys_survive_a_save_that_changes_the_list() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join(FILE_NAME),
            r#"{"future": {"x": [1]}, "recent_workspaces": [{"name": "A", "path": "/a"}]}"#,
        )
        .unwrap();
        let mut prefs = Preferences::load(dir.path());
        prefs.remember_recent("B", Path::new("/b"));
        prefs.save(dir.path()).unwrap();
        let saved: Value =
            serde_json::from_slice(&fs::read(dir.path().join(FILE_NAME)).unwrap()).unwrap();
        assert_eq!(saved["future"]["x"][0], 1);
        assert_eq!(saved["recent_workspaces"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn an_entry_with_extra_keys_is_still_read() {
        let prefs =
            load_str(r#"{"recent_workspaces": [{"name": "A", "path": "/a", "pinned": true}]}"#);
        assert_eq!(recent(&prefs), [("A", "/a")]);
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

    const ID: &str = "0193e0a0-0000-7000-8000-000000000001";
    const OTHER_ID: &str = "0193e0a0-0000-7000-8000-000000000002";

    #[test]
    fn the_expanded_groups_go_and_come_back() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = Preferences {
            expanded_groups: vec![ID.into(), OTHER_ID.into()],
            ..Default::default()
        };
        prefs.save(dir.path()).unwrap();
        assert_eq!(Preferences::load(dir.path()), prefs);
    }

    #[test]
    fn a_file_from_before_the_groups_has_none_expanded() {
        let prefs = load_str(r#"{"last_workspace": "/a", "theme": "dark"}"#);
        assert!(prefs.expanded_groups.is_empty());
        assert_eq!(prefs.theme, ThemePreference::Dark);
    }

    #[test]
    fn a_damaged_expanded_group_is_dropped_and_the_rest_is_kept() {
        let prefs = load_str(&format!(
            r#"{{"theme": "dark", "future": 1,
                "expanded_groups": ["{ID}", 7, "nonsense", null, "{ID}", "{OTHER_ID}"]}}"#
        ));
        assert_eq!(prefs.expanded_groups, [ID, OTHER_ID]);
        assert_eq!(prefs.theme, ThemePreference::Dark);
        assert_eq!(prefs.unknown["future"], 1);
        for bad in [r#""x""#, "4", "null", "{}"] {
            let prefs = load_str(&format!(
                r#"{{"theme": "light", "expanded_groups": {bad}}}"#
            ));
            assert!(prefs.expanded_groups.is_empty(), "{bad}");
            assert_eq!(prefs.theme, ThemePreference::Light, "{bad}");
        }
    }
}
