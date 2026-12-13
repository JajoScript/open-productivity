// SPDX-License-Identifier: GPL-3.0-or-later

//! Application state and its transitions. No window code, so it is tested directly.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use open_productivity_core::{
    Database, DatabaseError, Language, MotionPreference, Preferences, ThemePreference, Weekday,
    Workspace, WorkspaceError, first_weekday, set_first_weekday, this_device,
};

use crate::text;

const APP_DIR: &str = "open-productivity";

/// Where this machine keeps the active database and the preferences.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dirs {
    pub data: PathBuf,
    pub config: PathBuf,
}

impl Dirs {
    /// A non-empty `home` wins. Otherwise the system folders are used: the *local*
    /// ones, because on Windows Roaming would copy an in-use database and paths of this
    /// machine to other machines.
    pub fn resolve(
        home: Option<OsString>,
        system_data: Option<PathBuf>,
        system_config: Option<PathBuf>,
    ) -> Result<Dirs, String> {
        if let Some(home) = home.filter(|h| !h.is_empty()) {
            let home = PathBuf::from(home);
            return Ok(Dirs {
                data: home.join("data"),
                config: home.join("config"),
            });
        }
        match (system_data, system_config) {
            (Some(data), Some(config)) => Ok(Dirs {
                data: data.join(APP_DIR),
                config: config.join(APP_DIR),
            }),
            _ => Err("could not determine the data and configuration folders".into()),
        }
    }

    pub fn from_env() -> Result<Dirs, String> {
        Dirs::resolve(
            std::env::var_os("OPEN_PRODUCTIVITY_HOME"),
            dirs::data_local_dir(),
            dirs::config_local_dir(),
        )
    }
}

/// The language to draw with: the saved one, else the system's (`es*` is Spanish,
/// anything else English).
pub fn effective_language(saved: Option<Language>, system_locale: Option<&str>) -> Language {
    saved.unwrap_or_else(|| {
        let is_spanish = system_locale.is_some_and(|l| {
            let lang = l.split(['-', '_']).next().unwrap_or("");
            lang.eq_ignore_ascii_case("es")
        });
        if is_spanish {
            Language::Es
        } else {
            Language::En
        }
    })
}

/// Why a notice exists. Kept as data, not text, so it follows the interface language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cause {
    PickerFailed,
    PathEmpty,
    PathNoHome,
    PathNotAbsolute(String),
    NotFound(PathBuf),
    NotEmpty(PathBuf),
    NotAWorkspace(PathBuf),
    NewerFormat,
    InvalidManifest(String),
    WorkspaceIo(String),
    NewerSchema,
    DatabaseOpen(String),
    DatabaseIo(String),
    LastWorkspaceFailed { path: PathBuf, reason: Box<Cause> },
    LastWorkspaceNotSaved(String),
    SettingNotSaved(String),
    FirstWeekdayNotSaved(String),
}

impl Cause {
    /// Notices that a later successful save makes obsolete.
    fn is_save_failure(&self) -> bool {
        matches!(
            self,
            Cause::LastWorkspaceNotSaved(_)
                | Cause::SettingNotSaved(_)
                | Cause::FirstWeekdayNotSaved(_)
        )
    }
}

impl From<&WorkspaceError> for Cause {
    fn from(err: &WorkspaceError) -> Self {
        match err {
            WorkspaceError::NotFound(p) => Cause::NotFound(p.clone()),
            WorkspaceError::NotEmpty(p) => Cause::NotEmpty(p.clone()),
            WorkspaceError::NotAWorkspace(p) => Cause::NotAWorkspace(p.clone()),
            WorkspaceError::NewerFormat { .. } => Cause::NewerFormat,
            WorkspaceError::Invalid(detail) => Cause::InvalidManifest(detail.to_string()),
            WorkspaceError::Io(e) => Cause::WorkspaceIo(e.to_string()),
        }
    }
}

impl From<&DatabaseError> for Cause {
    fn from(err: &DatabaseError) -> Self {
        match err {
            DatabaseError::NewerSchema { .. } => Cause::NewerSchema,
            DatabaseError::Sqlite(e) => Cause::DatabaseOpen(e.to_string()),
            DatabaseError::Io(e) => Cause::DatabaseIo(e.to_string()),
            other => Cause::DatabaseOpen(other.to_string()),
        }
    }
}

/// Turns text typed by the user into a folder path. Pure, so it is tested without a window.
/// Surrounding spaces are trimmed; a leading `~` (alone or before `/`) is the home folder.
pub fn parse_typed_path(input: &str, home: Option<&Path>) -> Result<PathBuf, Cause> {
    let typed = input.trim();
    if typed.is_empty() {
        return Err(Cause::PathEmpty);
    }
    let path = if typed == "~" || typed.starts_with("~/") {
        let home = home.ok_or(Cause::PathNoHome)?;
        match typed[1..].trim_start_matches('/') {
            "" => home.to_path_buf(),
            rest => home.join(rest),
        }
    } else {
        PathBuf::from(typed)
    };
    if path.is_absolute() {
        Ok(path)
    } else {
        Err(Cause::PathNotAbsolute(typed.to_string()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub kind: NoticeKind,
    pub cause: Cause,
}

impl Notice {
    fn error(cause: Cause) -> Self {
        Notice {
            kind: NoticeKind::Error,
            cause,
        }
    }

    fn warning(cause: Cause) -> Self {
        Notice {
            kind: NoticeKind::Warning,
            cause,
        }
    }

    pub fn text(&self, language: Language) -> String {
        text::cause(language, &self.cause)
    }
}

pub enum Screen {
    Welcome,
    Workspace(Workspace),
}

/// The part of an open workspace being shown. Not saved: a workspace always opens on Home.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Section {
    #[default]
    Home,
    Settings,
}

pub struct Session {
    dirs: Dirs,
    prefs: Preferences,
    system_locale: Option<String>,
    pub screen: Screen,
    pub notice: Option<Notice>,
    pub section: Section,
    // Open while the workspace is; holds its per-workspace settings.
    database: Option<Database>,
}

impl Session {
    pub fn language(&self) -> Language {
        effective_language(self.prefs.language, self.system_locale.as_deref())
    }

    pub fn saved_language(&self) -> Option<Language> {
        self.prefs.language
    }

    pub fn theme(&self) -> ThemePreference {
        self.prefs.theme
    }

    pub fn sidebar_collapsed(&self) -> bool {
        self.prefs.sidebar_collapsed
    }

    pub fn motion(&self) -> MotionPreference {
        self.prefs.motion
    }

    pub fn set_language(&mut self, language: Option<Language>) {
        self.prefs.language = language;
        self.save_prefs();
    }

    pub fn set_theme(&mut self, theme: ThemePreference) {
        self.prefs.theme = theme;
        self.save_prefs();
    }

    pub fn set_motion(&mut self, motion: MotionPreference) {
        self.prefs.motion = motion;
        self.save_prefs();
    }

    pub fn set_sidebar_collapsed(&mut self, collapsed: bool) {
        self.prefs.sidebar_collapsed = collapsed;
        self.save_prefs();
    }

    /// Monday when no workspace is open or it cannot be read.
    pub fn first_weekday(&self) -> Weekday {
        self.database
            .as_ref()
            .and_then(|db| first_weekday(db).ok())
            .unwrap_or(Weekday::Monday)
    }

    /// Does nothing without an open workspace. The value is read back from the database,
    /// so if saving fails the change is not applied.
    pub fn set_first_weekday(&mut self, day: Weekday) {
        let Some(db) = &mut self.database else { return };
        match set_first_weekday(db, day) {
            Ok(()) => self.clear_save_failure(),
            Err(e) => {
                self.notice = Some(Notice::warning(Cause::FirstWeekdayNotSaved(e.to_string())));
            }
        }
    }

    pub fn go_to(&mut self, section: Section) {
        self.section = section;
    }

    /// Drops a failed-save notice, and only that kind.
    fn clear_save_failure(&mut self) {
        if self
            .notice
            .as_ref()
            .is_some_and(|n| n.cause.is_save_failure())
        {
            self.notice = None;
        }
    }
}

impl Session {
    /// Loads the preferences and reopens the last workspace if there is one.
    /// `system_locale` is the system's locale (e.g. `es-CL`), used while no language is saved.
    pub fn start(dirs: Dirs, system_locale: Option<String>) -> Session {
        let prefs = Preferences::load(&dirs.config);
        let last = prefs.last_workspace.clone();
        let mut session = Session {
            dirs,
            prefs,
            system_locale,
            screen: Screen::Welcome,
            notice: None,
            section: Section::Home,
            database: None,
        };
        if let Some(path) = last {
            // The preference is kept on failure: the folder may be on a disconnected drive.
            if let Err(reason) = session.try_open(&path, Workspace::open) {
                session.notice = Some(Notice::warning(Cause::LastWorkspaceFailed {
                    path,
                    reason: Box::new(reason),
                }));
            }
        }
        session
    }

    pub fn create(&mut self, root: &Path) {
        self.open_chosen(root, Workspace::create);
    }

    pub fn open(&mut self, root: &Path) {
        self.open_chosen(root, Workspace::open);
    }

    /// Goes back to the welcome screen. `last_workspace` is kept.
    pub fn leave(&mut self) {
        self.screen = Screen::Welcome;
        self.section = Section::Home;
        self.database = None;
        self.notice = None;
    }

    /// The native picker could not start (not the user cancelling). The technical detail
    /// is the caller's to log; the screen only asks for a typed path.
    pub fn picker_failed(&mut self) {
        self.notice = Some(Notice::warning(Cause::PickerFailed));
    }

    /// Shows a problem with the typed path, as the picker flow would show it.
    pub fn path_error(&mut self, cause: Cause) {
        self.notice = Some(Notice::error(cause));
    }

    fn save_prefs(&mut self) {
        match self.prefs.save(&self.dirs.config) {
            Ok(()) => self.clear_save_failure(),
            Err(e) => {
                self.notice = Some(Notice::warning(Cause::SettingNotSaved(e.to_string())));
            }
        }
    }

    fn open_chosen(&mut self, root: &Path, load: fn(&Path) -> Result<Workspace, WorkspaceError>) {
        match self.try_open(root, load) {
            Ok(()) => {
                self.prefs.last_workspace = Some(root.to_path_buf());
                self.notice = match self.prefs.save(&self.dirs.config) {
                    Ok(()) => None,
                    Err(e) => Some(Notice::warning(Cause::LastWorkspaceNotSaved(e.to_string()))),
                };
            }
            Err(cause) => self.notice = Some(Notice::error(cause)),
        }
    }

    /// Opens the workspace and its active database; the current screen only changes on success.
    fn try_open(
        &mut self,
        root: &Path,
        load: fn(&Path) -> Result<Workspace, WorkspaceError>,
    ) -> Result<(), Cause> {
        let workspace = load(root).map_err(|e| Cause::from(&e))?;
        let device = this_device(&self.dirs.data).map_err(|e| Cause::DatabaseIo(e.to_string()))?;
        let database =
            Database::open(&self.dirs.data, &workspace, &device).map_err(|e| Cause::from(&e))?;
        self.database = Some(database);
        self.screen = Screen::Workspace(workspace);
        self.section = Section::Home;
        self.notice = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use open_productivity_core::Connection;
    use std::fs;

    struct Env {
        _tmp: tempfile::TempDir,
        dirs: Dirs,
        ws_parent: PathBuf,
    }

    fn env() -> Env {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = Dirs {
            data: tmp.path().join("data"),
            config: tmp.path().join("config"),
        };
        let ws_parent = tmp.path().join("ws");
        fs::create_dir_all(&ws_parent).unwrap();
        Env {
            _tmp: tmp,
            dirs,
            ws_parent,
        }
    }

    fn open_name(session: &Session) -> Option<&str> {
        match &session.screen {
            Screen::Workspace(ws) => Some(&ws.name),
            Screen::Welcome => None,
        }
    }

    fn error_text(session: &Session) -> String {
        let notice = session.notice.as_ref().expect("a notice");
        assert_eq!(notice.kind, NoticeKind::Error);
        notice.text(Language::Es)
    }

    #[test]
    fn resolve_uses_home_when_set() {
        let dirs = Dirs::resolve(Some("/h".into()), Some("/d".into()), Some("/c".into())).unwrap();
        assert_eq!(dirs.data, PathBuf::from("/h/data"));
        assert_eq!(dirs.config, PathBuf::from("/h/config"));
    }

    #[test]
    fn resolve_uses_system_folders_without_home_or_with_empty_home() {
        for home in [None, Some(OsString::new())] {
            let dirs = Dirs::resolve(home, Some("/d".into()), Some("/c".into())).unwrap();
            assert_eq!(dirs.data, PathBuf::from("/d/open-productivity"));
            assert_eq!(dirs.config, PathBuf::from("/c/open-productivity"));
        }
    }

    #[test]
    fn resolve_fails_without_any_folder() {
        assert!(Dirs::resolve(None, None, Some("/c".into())).is_err());
        assert!(Dirs::resolve(None, Some("/d".into()), None).is_err());
    }

    #[test]
    fn starts_on_welcome_without_a_previous_workspace() {
        let env = env();
        let session = Session::start(env.dirs.clone(), None);
        assert!(matches!(session.screen, Screen::Welcome));
        assert!(session.notice.is_none());
    }

    #[test]
    fn create_opens_the_workspace_and_remembers_it() {
        let env = env();
        let root = env.ws_parent.join("My Notes");
        let mut session = Session::start(env.dirs.clone(), None);
        session.create(&root);

        assert_eq!(open_name(&session), Some("My Notes"));
        assert!(session.notice.is_none());
        for entry in ["workspace.json", "notes", "attachments", "data"] {
            assert!(root.join(entry).exists(), "{entry}");
        }
        assert_eq!(
            Preferences::load(&env.dirs.config).last_workspace,
            Some(root)
        );
        // The active database lives in the app data folder, not in the workspace.
        assert!(env.dirs.data.join("workspaces").exists());
    }

    #[test]
    fn reopening_the_app_enters_the_last_workspace() {
        let env = env();
        let root = env.ws_parent.join("w");
        Session::start(env.dirs.clone(), None).create(&root);

        let session = Session::start(env.dirs.clone(), None);
        assert_eq!(open_name(&session), Some("w"));
        assert!(session.notice.is_none());
    }

    #[test]
    fn create_on_an_existing_workspace_opens_it_unchanged() {
        let env = env();
        let root = env.ws_parent.join("w");
        Session::start(env.dirs.clone(), None).create(&root);
        let before = fs::read(root.join("workspace.json")).unwrap();

        let mut session = Session::start(env.dirs.clone(), None);
        session.leave();
        session.create(&root);
        assert_eq!(open_name(&session), Some("w"));
        assert_eq!(fs::read(root.join("workspace.json")).unwrap(), before);
    }

    #[test]
    fn open_works_on_an_existing_workspace() {
        let env = env();
        let root = env.ws_parent.join("w");
        Session::start(env.dirs.clone(), None).create(&root);
        fs::remove_dir_all(&env.dirs.config).unwrap();

        let mut session = Session::start(env.dirs.clone(), None);
        session.open(&root);
        assert_eq!(open_name(&session), Some("w"));
        assert_eq!(
            Preferences::load(&env.dirs.config).last_workspace,
            Some(root)
        );
    }

    #[test]
    fn create_over_other_files_shows_an_error_and_writes_nothing() {
        let env = env();
        let root = env.ws_parent.join("busy");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.txt"), "x").unwrap();

        let mut session = Session::start(env.dirs.clone(), None);
        session.create(&root);
        assert!(matches!(session.screen, Screen::Welcome));
        assert!(error_text(&session).contains("ya tiene otros archivos"));
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        assert!(!env.dirs.config.exists());
    }

    #[test]
    fn open_a_plain_folder_shows_an_error_and_writes_nothing() {
        let env = env();
        let root = env.ws_parent.join("plain");
        fs::create_dir_all(&root).unwrap();

        let mut session = Session::start(env.dirs.clone(), None);
        session.open(&root);
        assert!(matches!(session.screen, Screen::Welcome));
        assert!(error_text(&session).contains("no es un workspace"));
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
        assert!(!env.dirs.config.exists());
    }

    #[test]
    fn open_a_missing_folder_shows_an_error() {
        let env = env();
        let mut session = Session::start(env.dirs.clone(), None);
        session.open(&env.ws_parent.join("nope"));
        assert!(error_text(&session).contains("No se encontró la carpeta"));
    }

    #[test]
    fn open_a_newer_format_shows_an_error() {
        let env = env();
        let root = env.ws_parent.join("future");
        fs::create_dir_all(&root).unwrap();
        let manifest =
            r#"{"format": 99, "id": "0190a0a0-0000-7000-8000-000000000000", "name": "f"}"#;
        fs::write(root.join("workspace.json"), manifest).unwrap();

        let mut session = Session::start(env.dirs.clone(), None);
        session.open(&root);
        assert!(matches!(session.screen, Screen::Welcome));
        assert!(error_text(&session).contains("versión más nueva"));
        assert_eq!(
            fs::read_to_string(root.join("workspace.json")).unwrap(),
            manifest
        );
    }

    #[test]
    fn open_an_unreadable_manifest_shows_an_error() {
        let env = env();
        let root = env.ws_parent.join("broken");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("workspace.json"), "{ nope").unwrap();

        let mut session = Session::start(env.dirs.clone(), None);
        session.open(&root);
        assert!(error_text(&session).contains("no se puede leer"));
    }

    #[test]
    fn disk_error_shows_its_detail() {
        let env = env();
        let root = env.ws_parent.join("file");
        fs::write(&root, "not a folder").unwrap();

        let mut session = Session::start(env.dirs.clone(), None);
        session.create(&root);
        assert!(matches!(session.screen, Screen::Welcome));
        assert!(session.notice.is_some());
    }

    #[test]
    fn database_failure_stays_on_welcome_and_keeps_the_old_preference() {
        let env = env();
        let root = env.ws_parent.join("w");
        // A file where the data folder should be makes the database fail to open.
        fs::write(&env.dirs.data, "in the way").unwrap();

        let mut session = Session::start(env.dirs.clone(), None);
        session.create(&root);
        assert!(matches!(session.screen, Screen::Welcome));
        assert!(error_text(&session).contains("base de datos"));
        assert_eq!(Preferences::load(&env.dirs.config).last_workspace, None);
    }

    #[test]
    fn preference_failure_keeps_the_workspace_open_with_a_warning() {
        let env = env();
        let root = env.ws_parent.join("w");
        fs::write(&env.dirs.config, "in the way").unwrap();

        let mut session = Session::start(env.dirs.clone(), None);
        session.create(&root);
        assert_eq!(open_name(&session), Some("w"));
        let notice = session.notice.as_ref().unwrap();
        assert_eq!(notice.kind, NoticeKind::Warning);
        assert!(notice.text(Language::Es).contains("no se pudo guardar"));
    }

    #[test]
    fn missing_last_workspace_warns_with_the_path_and_keeps_the_preference() {
        let env = env();
        let root = env.ws_parent.join("gone");
        Session::start(env.dirs.clone(), None).create(&root);
        fs::remove_dir_all(&root).unwrap();

        let session = Session::start(env.dirs.clone(), None);
        assert!(matches!(session.screen, Screen::Welcome));
        let notice = session.notice.as_ref().unwrap();
        assert_eq!(notice.kind, NoticeKind::Warning);
        assert!(
            notice
                .text(Language::Es)
                .contains(&root.display().to_string())
        );
        assert_eq!(
            Preferences::load(&env.dirs.config).last_workspace,
            Some(root)
        );
    }

    #[test]
    fn leaving_keeps_the_last_workspace() {
        let env = env();
        let root = env.ws_parent.join("w");
        let mut session = Session::start(env.dirs.clone(), None);
        session.create(&root);
        session.leave();
        assert!(matches!(session.screen, Screen::Welcome));
        assert!(session.notice.is_none());
        assert_eq!(
            Preferences::load(&env.dirs.config).last_workspace,
            Some(root)
        );
    }

    #[test]
    fn a_failed_open_keeps_the_current_workspace() {
        let env = env();
        let root = env.ws_parent.join("w");
        let mut session = Session::start(env.dirs.clone(), None);
        session.create(&root);
        session.open(&env.ws_parent.join("nope"));
        assert_eq!(open_name(&session), Some("w"));
        assert!(session.notice.is_some());
    }

    #[test]
    fn picker_failure_is_shown() {
        let env = env();
        let mut session = Session::start(env.dirs.clone(), None);
        session.picker_failed();
        let notice = session.notice.as_ref().unwrap();
        assert_eq!(notice.kind, NoticeKind::Warning);
        assert_eq!(notice.cause, Cause::PickerFailed);
    }

    fn abs(rest: &str) -> PathBuf {
        // A root that is absolute on both Linux and Windows.
        std::env::temp_dir().join(rest)
    }

    #[test]
    fn typed_path_is_trimmed() {
        let p = abs("w");
        let typed = format!("  {}\t ", p.display());
        assert_eq!(parse_typed_path(&typed, None), Ok(p));
    }

    #[test]
    fn typed_tilde_is_the_home_folder() {
        let home = abs("home");
        assert_eq!(parse_typed_path("~", Some(&home)), Ok(home.clone()));
        assert_eq!(parse_typed_path(" ~/ ", Some(&home)), Ok(home.clone()));
        assert_eq!(parse_typed_path("~/x/y", Some(&home)), Ok(home.join("x/y")));
    }

    #[test]
    fn typed_tilde_without_home_is_an_error() {
        assert_eq!(parse_typed_path("~/x", None), Err(Cause::PathNoHome));
    }

    #[test]
    fn typed_empty_or_relative_paths_are_errors() {
        let home = abs("home");
        assert_eq!(parse_typed_path("", Some(&home)), Err(Cause::PathEmpty));
        assert_eq!(parse_typed_path("  ", Some(&home)), Err(Cause::PathEmpty));
        for rel in ["notes", "./notes", "../notes", "~user/x", "a/b"] {
            assert_eq!(
                parse_typed_path(rel, Some(&home)),
                Err(Cause::PathNotAbsolute(rel.to_string())),
                "{rel}"
            );
        }
    }

    #[test]
    fn typed_absolute_path_is_kept() {
        let p = abs("some/dir");
        assert_eq!(parse_typed_path(p.to_str().unwrap(), None), Ok(p));
    }

    #[test]
    fn effective_language_prefers_the_saved_one() {
        assert_eq!(
            effective_language(Some(Language::En), Some("es-CL")),
            Language::En
        );
        assert_eq!(
            effective_language(Some(Language::Es), Some("en-US")),
            Language::Es
        );
        assert_eq!(effective_language(Some(Language::Es), None), Language::Es);
    }

    #[test]
    fn effective_language_falls_back_to_the_system() {
        for es in ["es", "es-CL", "es_ES", "ES-mx", "es_ES.UTF-8"] {
            assert_eq!(effective_language(None, Some(es)), Language::Es, "{es}");
        }
        for en in ["en", "en-US", "fr-FR", "de", "esperanto", "", "C"] {
            assert_eq!(effective_language(None, Some(en)), Language::En, "{en}");
        }
        assert_eq!(effective_language(None, None), Language::En);
    }

    #[test]
    fn session_language_uses_the_given_system_locale() {
        let env = env();
        let es = Session::start(env.dirs.clone(), Some("es-CL".into()));
        let en = Session::start(env.dirs.clone(), Some("ja-JP".into()));
        assert_eq!(es.language(), Language::Es);
        assert_eq!(en.language(), Language::En);
        assert_eq!(es.saved_language(), None);
    }

    #[test]
    fn preferences_are_saved_at_once_and_read_back() {
        let env = env();
        let mut session = Session::start(env.dirs.clone(), None);
        session.set_language(Some(Language::Es));
        session.set_theme(ThemePreference::Dark);
        session.set_sidebar_collapsed(true);
        session.set_motion(MotionPreference::Still);
        assert!(session.notice.is_none());

        let loaded = Preferences::load(&env.dirs.config);
        assert_eq!(loaded.motion, MotionPreference::Still);
        assert_eq!(loaded.language, Some(Language::Es));
        assert_eq!(loaded.theme, ThemePreference::Dark);
        assert!(loaded.sidebar_collapsed);

        let again = Session::start(env.dirs.clone(), Some("en".into()));
        assert_eq!(again.language(), Language::Es);
        assert_eq!(again.theme(), ThemePreference::Dark);
        assert!(again.sidebar_collapsed());
        assert_eq!(again.motion(), MotionPreference::Still);

        let mut session = again;
        session.set_language(None);
        assert_eq!(session.language(), Language::En);
        assert_eq!(Preferences::load(&env.dirs.config).language, None);
    }

    #[test]
    fn a_failed_save_applies_the_change_and_warns() {
        let env = env();
        fs::write(&env.dirs.config, "in the way").unwrap();
        let mut session = Session::start(env.dirs.clone(), None);
        session.set_theme(ThemePreference::Light);
        session.set_language(Some(Language::Es));
        session.set_sidebar_collapsed(true);
        session.set_motion(MotionPreference::Still);
        assert_eq!(session.motion(), MotionPreference::Still);
        assert_eq!(session.theme(), ThemePreference::Light);
        assert_eq!(session.language(), Language::Es);
        assert!(session.sidebar_collapsed());
        let notice = session.notice.as_ref().unwrap();
        assert_eq!(notice.kind, NoticeKind::Warning);
        assert!(matches!(notice.cause, Cause::SettingNotSaved(_)));
    }

    #[test]
    fn a_notice_follows_the_language_it_is_drawn_in() {
        let env = env();
        let mut session = Session::start(env.dirs.clone(), None);
        session.open(&env.ws_parent.join("nope"));
        let notice = session.notice.clone().unwrap();
        assert!(
            notice
                .text(Language::Es)
                .contains("No se encontró la carpeta")
        );
        assert!(notice.text(Language::En).contains("was not found"));
    }

    #[test]
    fn the_first_weekday_belongs_to_the_workspace() {
        let env = env();
        let (a, b) = (env.ws_parent.join("a"), env.ws_parent.join("b"));
        let mut session = Session::start(env.dirs.clone(), None);
        // Nothing open: the default, and setting does nothing.
        assert_eq!(session.first_weekday(), Weekday::Monday);
        session.set_first_weekday(Weekday::Friday);
        assert_eq!(session.first_weekday(), Weekday::Monday);

        session.create(&a);
        assert_eq!(session.first_weekday(), Weekday::Monday);
        session.set_first_weekday(Weekday::Sunday);
        assert_eq!(session.first_weekday(), Weekday::Sunday);
        assert!(session.notice.is_none());

        session.leave();
        session.create(&b);
        assert_eq!(session.first_weekday(), Weekday::Monday);
        session.set_first_weekday(Weekday::Wednesday);

        session.open(&a);
        assert_eq!(session.first_weekday(), Weekday::Sunday);
        // Kept after restarting.
        let session = Session::start(env.dirs.clone(), None);
        assert_eq!(session.first_weekday(), Weekday::Sunday);
    }

    /// Makes writes to the workspace settings fail (or work again).
    fn break_settings(session: &Session, broken: bool) {
        let (from, to) = if broken {
            ("setting", "setting_away")
        } else {
            ("setting_away", "setting")
        };
        let Screen::Workspace(ws) = &session.screen else {
            panic!("no workspace is open");
        };
        let file = session
            .dirs
            .data
            .join("workspaces")
            .join(ws.id.to_string())
            .join("open-productivity.db");
        Connection::open(file)
            .unwrap()
            .execute_batch(&format!("ALTER TABLE {from} RENAME TO {to}"))
            .unwrap();
    }

    #[test]
    fn a_failed_first_weekday_save_is_not_applied_and_says_so() {
        let env = env();
        let mut session = Session::start(env.dirs.clone(), None);
        session.create(&env.ws_parent.join("w"));
        break_settings(&session, true);
        session.set_first_weekday(Weekday::Friday);
        assert_eq!(session.first_weekday(), Weekday::Monday);
        let notice = session.notice.as_ref().unwrap();
        assert_eq!(notice.kind, NoticeKind::Warning);
        assert!(matches!(notice.cause, Cause::FirstWeekdayNotSaved(_)));
        assert!(
            notice
                .text(Language::En)
                .starts_with("Could not save the first day")
        );
    }

    #[test]
    fn a_later_successful_save_clears_failed_save_notices() {
        let env = env();
        let mut session = Session::start(env.dirs.clone(), None);
        session.create(&env.ws_parent.join("w"));

        break_settings(&session, true);
        session.set_first_weekday(Weekday::Friday);
        assert!(session.notice.is_some());
        break_settings(&session, false);
        session.set_first_weekday(Weekday::Friday);
        assert!(session.notice.is_none());
        assert_eq!(session.first_weekday(), Weekday::Friday);

        // A failed preferences save is cleared by a preferences save that works.
        let config = env.dirs.config.clone();
        fs::remove_dir_all(&config).unwrap();
        fs::write(&config, "in the way").unwrap();
        session.set_theme(ThemePreference::Dark);
        assert!(matches!(
            session.notice.as_ref().unwrap().cause,
            Cause::SettingNotSaved(_)
        ));
        fs::remove_file(&config).unwrap();
        session.set_theme(ThemePreference::Light);
        assert!(session.notice.is_none());
    }

    #[test]
    fn a_successful_save_keeps_notices_of_other_kinds() {
        let env = env();
        let mut session = Session::start(env.dirs.clone(), None);
        session.picker_failed();
        session.set_theme(ThemePreference::Dark);
        session.set_sidebar_collapsed(true);
        assert_eq!(session.notice.as_ref().unwrap().cause, Cause::PickerFailed);

        session.path_error(Cause::PathEmpty);
        session.set_language(Some(Language::En));
        assert_eq!(session.notice.as_ref().unwrap().cause, Cause::PathEmpty);
    }

    #[test]
    fn a_workspace_always_opens_on_home() {
        let env = env();
        let (a, b) = (env.ws_parent.join("a"), env.ws_parent.join("b"));
        let mut session = Session::start(env.dirs.clone(), None);
        assert_eq!(session.section, Section::Home);
        session.create(&a);
        session.go_to(Section::Settings);
        assert_eq!(session.section, Section::Settings);
        session.leave();
        assert_eq!(session.section, Section::Home);
        session.create(&b);
        session.go_to(Section::Settings);
        // A failed open keeps what is shown.
        session.open(&env.ws_parent.join("nope"));
        assert_eq!(session.section, Section::Settings);
        session.open(&a);
        assert_eq!(session.section, Section::Home);
    }
}
