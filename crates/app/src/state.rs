// SPDX-License-Identifier: GPL-3.0-or-later

//! Application state and its transitions. No window code, so it is tested directly.
//!
//! `Session` is one type, and its `impl`s are in the files of this folder: the opening of
//! a workspace and its conflicts, the tasks, the groups, and the notices with their causes.

pub(crate) mod cause;
pub(crate) mod clock;
pub(crate) mod export;
pub(crate) mod groups;
pub(crate) mod notices;
pub(crate) mod opening;
pub(crate) mod tasks;
#[cfg(test)]
mod tests;
pub(crate) mod undo;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use open_productivity_core::{
    Database, Device, Group, GroupId, Language, MotionPreference, Preferences, RecentWorkspace,
    Task, ThemePreference, Weekday, Workspace, first_weekday, set_first_weekday,
};

use self::cause::Cause;
use self::notices::Notice;
use self::opening::{ConflictScreen, Opening};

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

pub enum Screen {
    Welcome,
    Workspace(Workspace),
    Conflict(Box<ConflictScreen>),
}

/// The part of an open workspace being shown. Not saved: a workspace always opens on Home.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Section {
    #[default]
    Home,
    Tasks(TaskList),
    Settings,
}

/// What the tasks show: one of the fixed lists, in the order of the panel and of their
/// shortcuts, or a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskList {
    Today,
    Inbox,
    Scheduled,
    All,
    /// The tasks of a group of the person's, with those of its subgroups. Not a fixed list.
    Group(GroupId),
}

impl TaskList {
    pub const ALL: [TaskList; 4] = [Self::Today, Self::Inbox, Self::Scheduled, Self::All];
}

pub struct Session {
    dirs: Dirs,
    prefs: Preferences,
    system_locale: Option<String>,
    /// This computer, once, when the application starts.
    device: Result<Device, String>,
    pub screen: Screen,
    notices: Vec<Notice>,
    /// What the person just did, floating at the bottom, and what can be undone.
    toast: Option<undo::Toast>,
    toast_count: u64,
    undo_stack: Vec<undo::Entry>,
    pub section: Section,
    /// The list of tasks seen last in this session, where "Tasks" goes back to.
    pub last_list: TaskList,
    // Open while the workspace is; holds its per-workspace settings.
    database: Option<Database>,
    /// The tasks of the open workspace, as read when they were last shown or changed.
    tasks: Vec<Task>,
    /// The groups, as read with the tasks.
    groups: Vec<Group>,
    /// The last read of the tasks failed: `tasks` is what was read before, if anything.
    tasks_unread: bool,
    /// Goes up every time the tasks are read, so what is computed from them can tell.
    tasks_revision: u64,
    opening: Option<Opening>,
    next_token: u64,
    last_tried: bool,
    /// The workspace has changes that are not in the folder yet and nobody is publishing.
    dirty: bool,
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
        let before = first_weekday(db).ok();
        match set_first_weekday(db, day) {
            Ok(()) => {
                self.clear_save_failure();
                if before != Some(day) {
                    self.dirty = true;
                }
            }
            Err(e) => {
                self.show(Notice::warning(Cause::FirstWeekdayNotSaved(e.to_string())));
            }
        }
    }

    /// The workspaces opened before, the latest first. Nobody checks that the folders are
    /// still there: a network or cloud drive may take long to answer.
    pub fn recent_workspaces(&self) -> &[RecentWorkspace] {
        self.prefs.recent_workspaces()
    }

    /// Takes the workspace off the list. Its folder is not touched.
    pub fn forget_recent(&mut self, path: &Path) {
        if self.prefs.forget_recent(path) {
            self.save_prefs();
        }
    }

    pub fn go_to(&mut self, section: Section) {
        self.section = section;
        if let Section::Tasks(list) = section {
            self.last_list = list;
            self.read_tasks();
        }
    }
}

impl Session {
    fn save_prefs(&mut self) {
        match self.prefs.save(&self.dirs.config) {
            Ok(()) => self.clear_save_failure(),
            Err(e) => {
                self.show(Notice::warning(Cause::SettingNotSaved(e.to_string())));
            }
        }
    }
}
