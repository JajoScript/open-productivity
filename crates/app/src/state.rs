// SPDX-License-Identifier: GPL-3.0-or-later

//! Application state and its transitions. No window code, so it is tested directly.

use std::any::Any;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use open_productivity_core::{Preferences, Workspace, WorkspaceError, open_database};

use crate::text;

const APP_DIR: &str = "open-productivity";

/// Where this machine keeps the active database and the preferences.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dirs {
    pub data: PathBuf,
    pub config: PathBuf,
}

impl Dirs {
    /// A non-empty `home` wins. Otherwise the system folders are used: the *local* data
    /// folder, because on Windows Roaming would sync an in-use database between machines.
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
            dirs::config_dir(),
        )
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
    pub text: String,
}

impl Notice {
    fn error(text: String) -> Self {
        Notice {
            kind: NoticeKind::Error,
            text,
        }
    }

    fn warning(text: String) -> Self {
        Notice {
            kind: NoticeKind::Warning,
            text,
        }
    }
}

pub enum Screen {
    Welcome,
    Workspace(Workspace),
}

pub struct Session {
    dirs: Dirs,
    prefs: Preferences,
    pub screen: Screen,
    pub notice: Option<Notice>,
    // The core does not re-export the connection type, so it is held opaquely.
    // Kept only so the active database stays open while the workspace is.
    _database: Option<Box<dyn Any>>,
}

impl Session {
    /// Loads the preferences and reopens the last workspace if there is one.
    pub fn start(dirs: Dirs) -> Session {
        let prefs = Preferences::load(&dirs.config);
        let last = prefs.last_workspace.clone();
        let mut session = Session {
            dirs,
            prefs,
            screen: Screen::Welcome,
            notice: None,
            _database: None,
        };
        if let Some(path) = last {
            // The preference is kept on failure: the folder may be on a disconnected drive.
            if let Err(reason) = session.try_open(&path, Workspace::open) {
                session.notice = Some(Notice::warning(text::last_workspace_failed(&path, &reason)));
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
        self._database = None;
        self.notice = None;
    }

    pub fn picker_failed(&mut self, detail: &str) {
        self.notice = Some(Notice::error(text::picker_failed(detail)));
    }

    fn open_chosen(&mut self, root: &Path, load: fn(&Path) -> Result<Workspace, WorkspaceError>) {
        match self.try_open(root, load) {
            Ok(()) => {
                self.prefs.last_workspace = Some(root.to_path_buf());
                self.notice = match self.prefs.save(&self.dirs.config) {
                    Ok(()) => None,
                    Err(e) => Some(Notice::warning(text::preferences_not_saved(&e))),
                };
            }
            Err(message) => self.notice = Some(Notice::error(message)),
        }
    }

    /// Opens the workspace and its active database; the current screen only changes on success.
    fn try_open(
        &mut self,
        root: &Path,
        load: fn(&Path) -> Result<Workspace, WorkspaceError>,
    ) -> Result<(), String> {
        let workspace = load(root).map_err(|e| text::workspace_error(&e))?;
        let database =
            open_database(&self.dirs.data, &workspace).map_err(|e| text::database_error(&e))?;
        self._database = Some(Box::new(database));
        self.screen = Screen::Workspace(workspace);
        self.notice = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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

    fn error_text(session: &Session) -> &str {
        let notice = session.notice.as_ref().expect("a notice");
        assert_eq!(notice.kind, NoticeKind::Error);
        &notice.text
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
        let session = Session::start(env.dirs.clone());
        assert!(matches!(session.screen, Screen::Welcome));
        assert!(session.notice.is_none());
    }

    #[test]
    fn create_opens_the_workspace_and_remembers_it() {
        let env = env();
        let root = env.ws_parent.join("My Notes");
        let mut session = Session::start(env.dirs.clone());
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
        Session::start(env.dirs.clone()).create(&root);

        let session = Session::start(env.dirs.clone());
        assert_eq!(open_name(&session), Some("w"));
        assert!(session.notice.is_none());
    }

    #[test]
    fn create_on_an_existing_workspace_opens_it_unchanged() {
        let env = env();
        let root = env.ws_parent.join("w");
        Session::start(env.dirs.clone()).create(&root);
        let before = fs::read(root.join("workspace.json")).unwrap();

        let mut session = Session::start(env.dirs.clone());
        session.leave();
        session.create(&root);
        assert_eq!(open_name(&session), Some("w"));
        assert_eq!(fs::read(root.join("workspace.json")).unwrap(), before);
    }

    #[test]
    fn open_works_on_an_existing_workspace() {
        let env = env();
        let root = env.ws_parent.join("w");
        Session::start(env.dirs.clone()).create(&root);
        fs::remove_dir_all(&env.dirs.config).unwrap();

        let mut session = Session::start(env.dirs.clone());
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

        let mut session = Session::start(env.dirs.clone());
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

        let mut session = Session::start(env.dirs.clone());
        session.open(&root);
        assert!(matches!(session.screen, Screen::Welcome));
        assert!(error_text(&session).contains("no es un workspace"));
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
        assert!(!env.dirs.config.exists());
    }

    #[test]
    fn open_a_missing_folder_shows_an_error() {
        let env = env();
        let mut session = Session::start(env.dirs.clone());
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

        let mut session = Session::start(env.dirs.clone());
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

        let mut session = Session::start(env.dirs.clone());
        session.open(&root);
        assert!(error_text(&session).contains("no se puede leer"));
    }

    #[test]
    fn disk_error_shows_its_detail() {
        let env = env();
        let root = env.ws_parent.join("file");
        fs::write(&root, "not a folder").unwrap();

        let mut session = Session::start(env.dirs.clone());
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

        let mut session = Session::start(env.dirs.clone());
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

        let mut session = Session::start(env.dirs.clone());
        session.create(&root);
        assert_eq!(open_name(&session), Some("w"));
        let notice = session.notice.as_ref().unwrap();
        assert_eq!(notice.kind, NoticeKind::Warning);
        assert!(notice.text.contains("no se pudo guardar"));
    }

    #[test]
    fn missing_last_workspace_warns_with_the_path_and_keeps_the_preference() {
        let env = env();
        let root = env.ws_parent.join("gone");
        Session::start(env.dirs.clone()).create(&root);
        fs::remove_dir_all(&root).unwrap();

        let session = Session::start(env.dirs.clone());
        assert!(matches!(session.screen, Screen::Welcome));
        let notice = session.notice.as_ref().unwrap();
        assert_eq!(notice.kind, NoticeKind::Warning);
        assert!(notice.text.contains(&root.display().to_string()));
        assert_eq!(
            Preferences::load(&env.dirs.config).last_workspace,
            Some(root)
        );
    }

    #[test]
    fn leaving_keeps_the_last_workspace() {
        let env = env();
        let root = env.ws_parent.join("w");
        let mut session = Session::start(env.dirs.clone());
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
        let mut session = Session::start(env.dirs.clone());
        session.create(&root);
        session.open(&env.ws_parent.join("nope"));
        assert_eq!(open_name(&session), Some("w"));
        assert!(session.notice.is_some());
    }

    #[test]
    fn picker_failure_is_shown() {
        let env = env();
        let mut session = Session::start(env.dirs.clone());
        session.picker_failed("portal missing");
        assert!(error_text(&session).contains("portal missing"));
    }
}
