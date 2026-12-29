// SPDX-License-Identifier: GPL-3.0-or-later

//! Application state and its transitions. No window code, so it is tested directly.

pub(crate) mod clock;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use open_productivity_core::{
    ArrivalStatus, CopyProblem, CopyProblemKind, Database, DatabaseError, Device, Group,
    GroupError, GroupId, Language, MotionPreference, Preferences, RecentWorkspace, Recurrence,
    Task, TaskChange, TaskError, TaskId, ThemePreference, Version, Weekday, Workspace,
    WorkspaceError, first_weekday, set_first_weekday, this_device,
};

use open_productivity_core::Due;
use open_productivity_core::dates::Date;
use open_productivity_core::quick_add::QuickTask;

use crate::app::work::{
    Conflict, OpenRequest, Opened, PublishJob, Ready, ResolveRequest, Resolved,
};
use crate::state::clock::{Moment, Stamp};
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
    /// This computer's identity could not be prepared: no workspace can be opened.
    DeviceUnavailable(String),
    /// The database kept on this computer under this workspace's name is another's.
    DatabaseOtherWorkspace,
    /// The folder of the workspace is gone, or is another workspace now.
    WorkspaceUnavailable,
    /// The data changed while the copies were being checked.
    StaleArrival,
    /// A version that cannot be chosen.
    InvalidChoice,
    /// The copy to load changed or broke while it was being loaded.
    DamagedCopy,
    /// The data was loaded but the database is not in the mode it needs.
    NotInWal,
    LastWorkspaceFailed {
        path: PathBuf,
        reason: Box<Cause>,
    },
    LastWorkspaceNotSaved(String),
    SettingNotSaved(String),
    FirstWeekdayNotSaved(String),
    TaskNotSaved(String),
    GroupNotSaved(String),
    /// A group was not moved: where it was going there is another with its name.
    GroupNameTaken,
    TasksNotRead(String),
    /// Another computer's changes were loaded when the workspace was opened.
    Loaded {
        device: String,
        when: Option<Stamp>,
    },
    /// A copy in the folder `data/` was ignored.
    CopyProblem {
        kind: ProblemKind,
        file: String,
    },
    /// Several copies were ignored.
    CopyProblems {
        count: usize,
    },
    PublishFailed,
    /// A task was created from a line: where it is and, if it has them, when and how often.
    Created {
        title: String,
        /// `None`: the inbox.
        place: Option<String>,
        due: Option<Due>,
        /// The day it was created, which says "today" and "tomorrow".
        today: Date,
        recurrence: Option<Recurrence>,
        first: Weekday,
    },
    /// A task that repeats was completed: `title` comes back on `next`.
    Repeats {
        title: String,
        next: Date,
    },
}

/// Why a copy of another computer could not be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProblemKind {
    Damaged,
    NewerVersion,
    Unreadable,
    OtherWorkspace,
}

/// What a notice is about. A new notice replaces the ones of its own kind and no other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    General,
    /// What the check of the copies found when the workspace was opened.
    Arrival,
    /// The last publication failed.
    Publish,
    /// What completing a task that repeats said, or creating one; any change to a task or
    /// going elsewhere makes it obsolete.
    Completion,
}

impl Cause {
    fn slot(&self) -> Slot {
        match self {
            Cause::Loaded { .. } | Cause::CopyProblem { .. } | Cause::CopyProblems { .. } => {
                Slot::Arrival
            }
            Cause::PublishFailed => Slot::Publish,
            Cause::Repeats { .. } | Cause::Created { .. } => Slot::Completion,
            _ => Slot::General,
        }
    }

    /// Notices that a later successful save makes obsolete.
    fn is_save_failure(&self) -> bool {
        matches!(
            self,
            Cause::LastWorkspaceNotSaved(_)
                | Cause::SettingNotSaved(_)
                | Cause::FirstWeekdayNotSaved(_)
                | Cause::TaskNotSaved(_)
                | Cause::GroupNotSaved(_)
                | Cause::GroupNameTaken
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
            DatabaseError::OtherWorkspace => Cause::DatabaseOtherWorkspace,
            DatabaseError::WorkspaceUnavailable => Cause::WorkspaceUnavailable,
            DatabaseError::StaleArrival => Cause::StaleArrival,
            DatabaseError::InvalidChoice => Cause::InvalidChoice,
            DatabaseError::DamagedCopy(_) => Cause::DamagedCopy,
            DatabaseError::NotInWal => Cause::NotInWal,
            DatabaseError::Sqlite(e) => Cause::DatabaseOpen(e.to_string()),
            DatabaseError::Io(e) => Cause::DatabaseIo(e.to_string()),
        }
    }
}

impl From<&CopyProblem> for Cause {
    fn from(problem: &CopyProblem) -> Self {
        let kind = match &problem.kind {
            CopyProblemKind::Damaged(_) => ProblemKind::Damaged,
            CopyProblemKind::NewerSchema { .. } => ProblemKind::NewerVersion,
            CopyProblemKind::Unreadable(_) => ProblemKind::Unreadable,
            CopyProblemKind::OtherWorkspace => ProblemKind::OtherWorkspace,
        };
        Cause::CopyProblem {
            kind,
            file: format!("data/{}.db", problem.device_id),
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
    /// Something that happened and needs no action.
    Info,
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

    fn info(cause: Cause) -> Self {
        Notice {
            kind: NoticeKind::Info,
            cause,
        }
    }

    pub fn text(&self, language: Language) -> String {
        text::cause(language, &self.cause)
    }
}

/// How a workspace came to be opened. Decides what is kept and how a failure is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenKind {
    Create,
    Open,
    /// The last one, when the application starts.
    Last,
}

/// A workspace being opened in the background.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening {
    token: u64,
    kind: OpenKind,
    root: PathBuf,
    /// Whether the wait has gone on long enough to say so.
    pub visible: bool,
}

impl Opening {
    /// The name of the folder, which is what the person knows it by.
    pub fn folder_name(&self) -> String {
        self.root.file_name().map_or_else(
            || self.root.display().to_string(),
            |n| n.to_string_lossy().into(),
        )
    }
}

/// The work to start for an opening, and the token its result comes back with.
pub struct Started {
    pub token: u64,
    pub request: OpenRequest,
}

/// The versions of a workspace that changed on more than one computer, waiting for a choice.
pub struct ConflictScreen {
    pub versions: Vec<Version>,
    /// The chosen version is being loaded; nothing can be pressed.
    pub resolving: bool,
    /// Away while resolving, in the background.
    data: Option<Conflict>,
    origin: Opening,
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
        if section != self.section {
            self.clear(Slot::Completion);
        }
        self.section = section;
        if let Section::Tasks(list) = section {
            self.last_list = list;
            self.read_tasks();
        }
    }

    /// Pending first, then completed, each in the order they were written.
    pub fn tasks(&self) -> &[Task] {
        &self.tasks
    }

    /// The groups that are not deleted, the top level first and each level in its order.
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    pub fn group(&self, id: GroupId) -> Option<&Group> {
        self.groups.iter().find(|group| group.id == id)
    }

    /// Whether the subgroups of the group are shown. Kept on this computer.
    pub fn is_expanded(&self, id: GroupId) -> bool {
        let id = id.to_string();
        self.prefs.expanded_groups.contains(&id)
    }

    pub fn set_expanded(&mut self, id: GroupId, expanded: bool) {
        if self.is_expanded(id) == expanded {
            return;
        }
        let id = id.to_string();
        if expanded {
            self.prefs.expanded_groups.push(id);
        } else {
            self.prefs.expanded_groups.retain(|other| *other != id);
        }
        self.save_prefs();
    }

    /// A refused name is for whoever asked to tell; a failure to save is told here.
    pub fn add_group(
        &mut self,
        name: &str,
        parent: Option<GroupId>,
    ) -> Result<GroupId, GroupError> {
        let db = self.database.as_mut().ok_or(GroupError::NotFound)?;
        let added = db.add_group(name, parent).map(|group| group.id);
        self.group_changed(added)
    }

    pub fn rename_group(&mut self, id: GroupId, name: &str) -> Result<(), GroupError> {
        let before = self.group(id).map(|group| group.name.clone());
        let db = self.database.as_mut().ok_or(GroupError::NotFound)?;
        match db.rename_group(id, name) {
            Ok(after) if Some(&after.name) == before.as_ref() => Ok(()),
            result => self.group_changed(result.map(|_| ())),
        }
    }

    /// `true` if the group is gone; its tasks are in the inbox then.
    pub fn delete_group(&mut self, id: GroupId) -> bool {
        let gone: Vec<GroupId> = self
            .groups
            .iter()
            .filter(|group| group.id == id || group.parent == Some(id))
            .map(|group| group.id)
            .collect();
        let Some(db) = &mut self.database else {
            return false;
        };
        let deleted = db.delete_group(id);
        let deleted = self.group_changed(deleted).is_ok();
        if deleted {
            // Only these: the others may be of another workspace.
            for id in gone {
                self.set_expanded(id, false);
            }
        }
        deleted
    }

    fn group_changed<T>(&mut self, result: Result<T, GroupError>) -> Result<T, GroupError> {
        match &result {
            Ok(_) => self.task_saved(),
            Err(GroupError::EmptyName | GroupError::DuplicateName) => {}
            Err(e) => {
                self.show(Notice::warning(Cause::GroupNotSaved(e.to_string())));
                self.read_tasks();
            }
        }
        result
    }

    /// The tasks could not be read and there is nothing from before to show: unknown, which
    /// is not the same as none.
    pub fn tasks_unknown(&self) -> bool {
        self.tasks_unread && self.tasks.is_empty()
    }

    /// `true` if the task, with no date, was added.
    #[cfg(test)]
    pub fn add_task(&mut self, title: &str) -> bool {
        self.add_task_on(title, None).is_some()
    }

    #[cfg(test)]
    pub fn add_task_on(&mut self, title: &str, date: Option<Date>) -> Option<TaskId> {
        self.add_task_in(title, None, date)
    }

    /// The new task, in `group` or the inbox, due on `date` if given. A title with nothing
    /// but spaces is not one, and is not an error.
    pub fn add_task_in(
        &mut self,
        title: &str,
        group: Option<GroupId>,
        date: Option<Date>,
    ) -> Option<TaskId> {
        let db = self.database.as_mut()?;
        let due = date.map(|date| Due { date, time: None });
        let added = match db.add_task_in(title, group, due) {
            Ok(task) => task.id,
            Err(TaskError::EmptyTitle) => return None,
            Err(e) => {
                self.task_failed(&e);
                return None;
            }
        };
        self.task_saved();
        Some(added)
    }

    /// Creates the task of a line with all its data in one change. `None` if there is no title
    /// (nothing is told) or it could not be saved (a warning says so). The notice of what was
    /// created is shown only with `announce`; the cause is given either way.
    pub fn create_task(
        &mut self,
        quick: &QuickTask,
        today: Date,
        announce: bool,
    ) -> Option<(TaskId, Cause)> {
        let first = self.first_weekday();
        let db = self.database.as_mut()?;
        let due = quick.due(today);
        let recurrence = quick.recurrence.as_ref().map(|found| found.value.clone());
        let group = quick.group.as_ref().map(|found| found.value);
        let created = match db.create_task(&quick.title, group, due, recurrence.clone(), today) {
            Ok(task) => task,
            Err(TaskError::EmptyTitle) => return None,
            Err(e) => {
                self.task_failed(&e);
                return None;
            }
        };
        self.task_saved();
        let cause = Cause::Created {
            title: created.title.clone(),
            place: group.map(|id| self.group_path(id)),
            due,
            today,
            recurrence,
            first,
        };
        if announce {
            self.show(Notice::info(cause.clone()));
        }
        Some((created.id, cause))
    }

    /// "Hogar › Cocina" for a subgroup, the name for a group.
    fn group_path(&self, id: GroupId) -> String {
        let Some(group) = self.group(id) else {
            return String::new();
        };
        match group.parent.and_then(|parent| self.group(parent)) {
            Some(parent) => text::group_path(&parent.name, &group.name),
            None => group.name.clone(),
        }
    }

    /// Moves these tasks to `date`, keeping their times. Where they already are is not a
    /// change.
    pub fn reschedule(&mut self, ids: &[TaskId], date: Date) {
        if ids.is_empty() {
            return;
        }
        let before = self.tasks.clone();
        let Some(db) = &mut self.database else { return };
        match db.reschedule(ids, date) {
            Ok((after, _)) if after.iter().all(|task| before.contains(task)) => {}
            Ok(_) => self.task_saved(),
            Err(e) => self.task_failed(&e),
        }
    }

    /// Completing one that repeats adds the next one to the list; reopening it takes that one
    /// out if nobody touched it.
    /// The next one, if completing created it; the notice says when it comes back.
    pub fn set_task_completed(
        &mut self,
        id: &TaskId,
        completed: bool,
        now: &jiff::ZonedDateTime,
    ) -> Option<Task> {
        let title = self
            .tasks
            .iter()
            .find(|task| task.id == *id)
            .map(|task| task.title.clone());
        let db = self.database.as_mut()?;
        match db.set_task_completed(id, completed, now) {
            Ok((next, _)) => {
                self.task_saved();
                let next = next.filter(|_| completed)?;
                let date = next.due?.date;
                self.show(Notice::info(Cause::Repeats {
                    title: title.unwrap_or_default(),
                    next: date,
                }));
                Some(next)
            }
            Err(e) => {
                self.task_failed(&e);
                None
            }
        }
    }

    /// Makes the task repeat, or stop. One without a date gets the first of the series from
    /// `today`. `true` if something changed.
    pub fn set_task_recurrence(
        &mut self,
        id: &TaskId,
        recurrence: Option<Recurrence>,
        today: Date,
    ) -> bool {
        let before = self.tasks.iter().find(|task| task.id == *id).cloned();
        let Some(db) = &mut self.database else {
            return false;
        };
        match db.set_task_recurrence(id, recurrence, today) {
            Ok(after) if Some(&after) == before.as_ref() => false,
            Ok(_) => {
                self.task_saved();
                true
            }
            Err(e) => {
                self.task_failed(&e);
                false
            }
        }
    }

    /// Saving what is already there is not a change, and an empty title is not saved nor
    /// told: whoever shows the task takes back what is stored.
    pub fn update_task(&mut self, id: &TaskId, change: TaskChange) {
        let before = self.tasks.iter().find(|task| task.id == *id).cloned();
        let Some(db) = &mut self.database else { return };
        match db.update_task(id, change) {
            Ok(after) if Some(&after) == before.as_ref() => {}
            Ok(_) => self.task_saved(),
            Err(TaskError::EmptyTitle) => {}
            Err(e) => self.task_failed(&e),
        }
    }

    /// Moves the task to `group` (`None`: the inbox) at `index` among its pending ones, or
    /// to the end. `true` if it moved.
    pub fn move_task(&mut self, id: &TaskId, group: Option<GroupId>, index: Option<usize>) -> bool {
        let before = self.tasks.iter().find(|task| task.id == *id).cloned();
        let Some(db) = &mut self.database else {
            return false;
        };
        match db.move_task(id, group, index) {
            Ok(after) if Some(&after) == before.as_ref() => false,
            Ok(_) => {
                self.task_saved();
                true
            }
            Err(e) => {
                self.task_failed(&e);
                false
            }
        }
    }

    /// Moves the group under `parent` at `index` among its new siblings. `true` if it was
    /// saved.
    pub fn move_group(&mut self, id: GroupId, parent: Option<GroupId>, index: usize) -> bool {
        let Some(db) = &mut self.database else {
            return false;
        };
        let moved = db.move_group(id, parent, index);
        // There is no field to say it beside: it is a notice.
        if matches!(moved, Err(GroupError::DuplicateName)) {
            self.show(Notice::warning(Cause::GroupNameTaken));
        }
        self.group_changed(moved).is_ok()
    }

    /// `true` if the task is gone from the list.
    pub fn delete_task(&mut self, id: &TaskId) -> bool {
        let Some(db) = &mut self.database else {
            return false;
        };
        match db.delete_task(id) {
            Ok(_) => {
                self.task_saved();
                true
            }
            Err(e) => {
                self.task_failed(&e);
                false
            }
        }
    }

    /// The new step, at the end of those of `parent`. A title with nothing but spaces is not
    /// one, and is not an error.
    pub fn add_subtask(&mut self, parent: &TaskId, title: &str) -> Option<TaskId> {
        let db = self.database.as_mut()?;
        match db.add_subtask(parent, title) {
            Ok(step) => {
                self.task_saved();
                Some(step.id)
            }
            Err(TaskError::EmptyTitle) => None,
            Err(e) => {
                self.task_failed(&e);
                None
            }
        }
    }

    /// As with a task: the same title is not a change, and an empty one is not saved.
    /// `false` only if it could not be saved.
    pub fn rename_subtask(&mut self, id: &TaskId, title: &str) -> bool {
        let same = self
            .tasks
            .iter()
            .flat_map(|task| &task.subtasks)
            .any(|step| step.id == *id && step.title == title.trim());
        if same {
            return true;
        }
        let Some(db) = &mut self.database else {
            return false;
        };
        match db.rename_subtask(id, title) {
            Ok(()) => self.task_saved(),
            Err(TaskError::EmptyTitle) => {}
            Err(e) => {
                self.task_failed(&e);
                return false;
            }
        }
        true
    }

    pub fn set_subtask_completed(&mut self, id: &TaskId, completed: bool) {
        let Some(db) = &mut self.database else { return };
        match db.set_subtask_completed(id, completed) {
            Ok(()) => self.task_saved(),
            Err(e) => self.task_failed(&e),
        }
    }

    /// Moves the step to `index` among its siblings. `true` if it was saved.
    pub fn move_subtask(&mut self, id: &TaskId, index: usize) -> bool {
        let Some(db) = &mut self.database else {
            return false;
        };
        match db.move_subtask(id, index) {
            Ok(()) => {
                self.task_saved();
                true
            }
            Err(e) => {
                self.task_failed(&e);
                false
            }
        }
    }

    /// `true` if the step is gone.
    pub fn delete_subtask(&mut self, id: &TaskId) -> bool {
        let Some(db) = &mut self.database else {
            return false;
        };
        match db.delete_subtask(id) {
            Ok(_) => {
                self.task_saved();
                true
            }
            Err(e) => {
                self.task_failed(&e);
                false
            }
        }
    }

    fn task_saved(&mut self) {
        self.clear_save_failure();
        self.clear(Slot::Completion);
        self.dirty = true;
        self.read_tasks();
    }

    fn task_failed(&mut self, error: &TaskError) {
        self.show(Notice::warning(Cause::TaskNotSaved(error.to_string())));
        self.read_tasks();
    }

    fn read_tasks(&mut self) {
        let Some(db) = &self.database else { return };
        let read = db
            .groups()
            .and_then(|groups| db.tasks().map(|tasks| (groups, tasks)))
            .map(|(groups, tasks)| {
                self.groups = groups;
                tasks
            })
            .map_err(|e| e.to_string());
        self.finish_task_read(read);
    }

    pub(crate) fn finish_task_read(&mut self, read: Result<Vec<Task>, String>) {
        self.tasks_unread = read.is_err();
        match read {
            Ok(tasks) => {
                self.tasks = tasks;
                self.notices
                    .retain(|n| !matches!(n.cause, Cause::TasksNotRead(_)));
            }
            Err(e) => {
                self.show(Notice::warning(Cause::TasksNotRead(e)));
            }
        }
    }

    pub fn notices(&self) -> &[Notice] {
        &self.notices
    }

    /// The first notice, for tests that expect only one.
    #[cfg(test)]
    pub fn notice(&self) -> Option<&Notice> {
        self.notices.first()
    }

    pub fn opening(&self) -> Option<&Opening> {
        self.opening.as_ref()
    }

    /// Replaces the notices of the same kind as this one.
    fn show(&mut self, notice: Notice) {
        let slot = notice.cause.slot();
        self.notices.retain(|n| n.cause.slot() != slot);
        self.notices.push(notice);
    }

    fn clear(&mut self, slot: Slot) {
        self.notices.retain(|n| n.cause.slot() != slot);
    }

    /// Drops a failed-save notice, and only that kind.
    fn clear_save_failure(&mut self) {
        self.notices.retain(|n| !n.cause.is_save_failure());
    }

    /// What the check of the copies found. A copy that was ignored is told whatever else
    /// happened; several are one sentence with their number.
    fn show_arrival(&mut self, loaded: Option<Notice>, problems: &[CopyProblem]) {
        self.clear(Slot::Arrival);
        self.notices.extend(loaded);
        for problem in problems {
            eprintln!(
                "{}: copy data/{}.db ignored: {:?}",
                text::APP_TITLE,
                problem.device_id,
                problem.kind
            );
        }
        match problems {
            [] => {}
            [one] => self.notices.push(Notice::warning(Cause::from(one))),
            many => self
                .notices
                .push(Notice::warning(Cause::CopyProblems { count: many.len() })),
        }
    }
}

impl Session {
    /// Loads the preferences and this computer's identity. Nothing else is read: opening a
    /// workspace is slow and is started apart, with `begin_last_workspace`.
    /// `system_locale` is the system's locale (e.g. `es-CL`), used while no language is saved.
    pub fn new(dirs: Dirs, system_locale: Option<String>) -> Session {
        let device = this_device(&dirs.data).map_err(|e| e.to_string());
        Session::with_device(dirs, system_locale, device)
    }

    pub(crate) fn with_device(
        dirs: Dirs,
        system_locale: Option<String>,
        device: Result<Device, String>,
    ) -> Session {
        let prefs = Preferences::load(&dirs.config);
        let mut session = Session {
            dirs,
            prefs,
            system_locale,
            device,
            screen: Screen::Welcome,
            notices: Vec::new(),
            section: Section::Home,
            last_list: TaskList::Today,
            database: None,
            tasks: Vec::new(),
            groups: Vec::new(),
            tasks_unread: false,
            opening: None,
            next_token: 0,
            last_tried: false,
            dirty: false,
        };
        if let Err(detail) = &session.device {
            let cause = Cause::DeviceUnavailable(detail.clone());
            session.show(Notice::error(cause));
        }
        session
    }

    /// Starts reopening the last workspace, once. The preference is kept if it fails: the
    /// folder may be on a disconnected drive.
    pub fn begin_last_workspace(&mut self) -> Option<Started> {
        if self.last_tried {
            return None;
        }
        self.last_tried = true;
        let path = self.prefs.last_workspace.clone()?;
        self.begin(OpenKind::Last, &path)
    }

    pub fn begin_create(&mut self, root: &Path) -> Option<Started> {
        self.begin(OpenKind::Create, root)
    }

    pub fn begin_open(&mut self, root: &Path) -> Option<Started> {
        self.begin(OpenKind::Open, root)
    }

    /// `None` if it cannot even start; the notice says why.
    fn begin(&mut self, kind: OpenKind, root: &Path) -> Option<Started> {
        let device = match &self.device {
            Ok(device) => device.clone(),
            Err(detail) => {
                let cause = Cause::DeviceUnavailable(detail.clone());
                self.fail(kind, root, cause);
                return None;
            }
        };
        self.next_token += 1;
        let token = self.next_token;
        self.opening = Some(Opening {
            token,
            kind,
            root: root.to_path_buf(),
            visible: false,
        });
        Some(Started {
            token,
            request: OpenRequest {
                data: self.dirs.data.clone(),
                device,
                root: root.to_path_buf(),
                create: kind == OpenKind::Create,
            },
        })
    }

    /// The wait has been long: the window says what it is waiting for. Late news of an
    /// opening that is no longer the current one is ignored.
    pub fn reveal_opening(&mut self, token: u64) {
        if let Some(opening) = self.opening.as_mut().filter(|o| o.token == token) {
            opening.visible = true;
        }
    }

    /// Gives up waiting: whatever comes of it is dropped.
    pub fn cancel_opening(&mut self) {
        self.opening = None;
    }

    /// The result of an opening. `false` if it was not the current one (it was cancelled or
    /// another was started), in which case nothing changes.
    pub fn finish_open(&mut self, token: u64, opened: Opened, now: &Moment) -> bool {
        let Some(opening) = self.opening.take_if(|o| o.token == token) else {
            return false;
        };
        self.settle(opening, opened, now);
        true
    }

    fn settle(&mut self, opening: Opening, opened: Opened, now: &Moment) {
        match opened {
            Opened::Failed(cause) => {
                self.screen_after_failed_resolution();
                self.fail(opening.kind, &opening.root, cause);
            }
            Opened::Ready(ready) => self.enter(ready, &opening, now),
            Opened::Conflict(conflict) => self.ask(conflict, opening),
        }
    }

    /// A failure after the conflict screen was up goes back to the start; a failure of a
    /// plain opening keeps what was shown.
    fn screen_after_failed_resolution(&mut self) {
        if matches!(self.screen, Screen::Conflict(_)) {
            self.screen = Screen::Welcome;
            self.section = Section::Home;
        }
    }

    fn fail(&mut self, kind: OpenKind, root: &Path, cause: Cause) {
        self.opening = None;
        let notice = match kind {
            OpenKind::Last => Notice::warning(Cause::LastWorkspaceFailed {
                path: root.to_path_buf(),
                reason: Box::new(cause),
            }),
            OpenKind::Create | OpenKind::Open => Notice::error(cause),
        };
        self.show(notice);
    }

    fn enter(&mut self, ready: Ready, opening: &Opening, now: &Moment) {
        let Ready {
            workspace,
            database,
            loaded,
            problems,
            publish,
        } = ready;
        let remembered = self.prefs.remember_recent(&workspace.name, &opening.root);
        self.database = Some(database);
        // Those of the workspace before are not to be kept if these cannot be read.
        self.tasks.clear();
        self.groups.clear();
        self.tasks_unread = false;
        self.screen = Screen::Workspace(workspace);
        self.section = Section::Home;
        self.last_list = TaskList::Today;
        // The sidebar counts them from any section.
        self.read_tasks();
        self.dirty = publish;
        self.clear(Slot::General);
        let loaded = loaded.map(|version| {
            Notice::info(Cause::Loaded {
                device: version.device.name,
                when: Stamp::new(version.changed_at, now),
            })
        });
        self.show_arrival(loaded, &problems);
        if opening.kind != OpenKind::Last {
            self.prefs.last_workspace = Some(opening.root.clone());
            if let Err(e) = self.prefs.save(&self.dirs.config) {
                self.show(Notice::warning(Cause::LastWorkspaceNotSaved(e.to_string())));
            }
        } else if remembered {
            // Reopening the last one only writes when the list had to change.
            self.save_prefs();
        }
    }

    /// Shows the versions to choose from. Nothing of the workspace is entered or saved.
    fn ask(&mut self, conflict: Conflict, origin: Opening) {
        let ArrivalStatus::Conflict(versions) = &conflict.arrival.status else {
            return;
        };
        let versions = versions.clone();
        let problems = conflict.arrival.problems.clone();
        self.database = None;
        self.dirty = false;
        self.clear(Slot::General);
        self.show_arrival(None, &problems);
        self.screen = Screen::Conflict(Box::new(ConflictScreen {
            versions,
            resolving: false,
            data: Some(conflict),
            origin,
        }));
        self.section = Section::Home;
    }

    /// Starts loading the version at `index` of the conflict on screen. `None` if there is
    /// none, it is already being resolved, or the index is not one of its versions.
    pub fn choose_version(&mut self, index: usize) -> Option<ResolveRequest> {
        let Screen::Conflict(screen) = &mut self.screen else {
            return None;
        };
        if screen.resolving || index >= screen.versions.len() {
            return None;
        }
        let conflict = screen.data.take()?;
        screen.resolving = true;
        Some(ResolveRequest { conflict, index })
    }

    /// The result of `choose_version`.
    pub fn finish_resolve(&mut self, resolved: Resolved, now: &Moment) {
        let Screen::Conflict(screen) = &mut self.screen else {
            return;
        };
        if !screen.resolving {
            return;
        }
        match resolved {
            Resolved::Failed { conflict, cause } => {
                screen.data = Some(conflict);
                screen.resolving = false;
                self.show(Notice::error(cause));
            }
            Resolved::Opened(opened) => {
                let origin = screen.origin.clone();
                self.settle(origin, opened, now);
            }
        }
    }

    /// Leaves the conflict without choosing: nothing was changed.
    pub fn cancel_conflict(&mut self) {
        let Screen::Conflict(screen) = &self.screen else {
            return;
        };
        if screen.resolving {
            return;
        }
        self.leave();
    }

    /// Goes back to the welcome screen. `last_workspace` is kept.
    pub fn leave(&mut self) {
        self.screen = Screen::Welcome;
        self.section = Section::Home;
        self.database = None;
        self.dirty = false;
        self.clear(Slot::General);
        self.clear(Slot::Arrival);
    }

    /// The publication of what changed, if something did, and only once: whoever takes it
    /// is the one to publish.
    pub fn take_publish_job(&mut self) -> Option<PublishJob> {
        if !self.dirty {
            return None;
        }
        let (Screen::Workspace(workspace), Ok(device)) = (&self.screen, &self.device) else {
            return None;
        };
        let job = PublishJob {
            data: self.dirs.data.clone(),
            workspace: workspace.clone(),
            device: device.clone(),
        };
        self.dirty = false;
        Some(job)
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn publish_succeeded(&mut self) {
        self.clear(Slot::Publish);
    }

    pub fn publish_failed(&mut self) {
        self.show(Notice::warning(Cause::PublishFailed));
    }

    /// The native picker could not start (not the user cancelling). The technical detail
    /// is the caller's to log; the screen only asks for a typed path.
    pub fn picker_failed(&mut self) {
        self.show(Notice::warning(Cause::PickerFailed));
    }

    /// Shows a problem with the typed path, as the picker flow would show it.
    pub fn path_error(&mut self, cause: Cause) {
        self.show(Notice::error(cause));
    }

    fn save_prefs(&mut self) {
        match self.prefs.save(&self.dirs.config) {
            Ok(()) => self.clear_save_failure(),
            Err(e) => {
                self.show(Notice::warning(Cause::SettingNotSaved(e.to_string())));
            }
        }
    }
}

/// The same steps as the application takes, but waiting for each: what the tests of the state
/// use, so they need no window.
#[cfg(test)]
impl Session {
    pub fn start(dirs: Dirs, system_locale: Option<String>) -> Session {
        let mut session = Session::new(dirs, system_locale);
        let started = session.begin_last_workspace();
        session.run(started);
        session
    }

    fn run(&mut self, started: Option<Started>) {
        if let Some(Started { token, request }) = started {
            let opened = crate::app::work::open_job(request);
            self.finish_open(token, opened, &Moment::now());
        }
    }

    pub fn create(&mut self, root: &Path) {
        let started = self.begin_create(root);
        self.run(started);
    }

    pub fn open(&mut self, root: &Path) {
        let started = self.begin_open(root);
        self.run(started);
    }

    pub fn choose(&mut self, index: usize) {
        if let Some(request) = self.choose_version(index) {
            let resolved = crate::app::work::resolve_job(request);
            self.finish_resolve(resolved, &Moment::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{diverged, machine, open_on, publish, session_on};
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

    impl Env {
        fn base(&self) -> &Path {
            self._tmp.path()
        }
    }

    fn open_name(session: &Session) -> Option<&str> {
        match &session.screen {
            Screen::Workspace(ws) => Some(&ws.name),
            Screen::Welcome | Screen::Conflict(_) => None,
        }
    }

    fn error_text(session: &Session) -> String {
        let notice = session.notice().expect("a notice");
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
        assert!(session.notice().is_none());
    }

    #[test]
    fn create_opens_the_workspace_and_remembers_it() {
        let env = env();
        let root = env.ws_parent.join("My Notes");
        let mut session = Session::start(env.dirs.clone(), None);
        session.create(&root);

        assert_eq!(open_name(&session), Some("My Notes"));
        assert!(session.notice().is_none());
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
        assert!(session.notice().is_none());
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
        assert!(session.notice().is_some());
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
        let notice = session.notice().unwrap();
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
        let notice = session.notice().unwrap();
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

    fn recent(session: &Session) -> Vec<(String, PathBuf)> {
        session
            .recent_workspaces()
            .iter()
            .map(|r| (r.name.clone(), r.path.clone()))
            .collect()
    }

    fn saved_recent(env: &Env) -> Vec<(String, PathBuf)> {
        Preferences::load(&env.dirs.config)
            .recent_workspaces()
            .iter()
            .map(|r| (r.name.clone(), r.path.clone()))
            .collect()
    }

    #[test]
    fn what_is_created_or_opened_goes_first_in_the_list_with_its_name_and_path() {
        let env = env();
        let (a, b) = (env.ws_parent.join("A"), env.ws_parent.join("B"));
        let mut session = Session::start(env.dirs.clone(), None);
        assert!(recent(&session).is_empty());
        session.create(&a);
        session.create(&b);
        let expected = vec![("B".to_string(), b.clone()), ("A".to_string(), a.clone())];
        assert_eq!(recent(&session), expected);
        assert_eq!(saved_recent(&env), expected);
        session.open(&a);
        assert_eq!(
            recent(&session),
            vec![("A".to_string(), a), ("B".to_string(), b)]
        );
    }

    #[test]
    fn only_the_five_latest_are_kept() {
        let env = env();
        let mut session = Session::start(env.dirs.clone(), None);
        for n in 0..7 {
            session.create(&env.ws_parent.join(format!("W{n}")));
        }
        let names: Vec<_> = recent(&session).into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["W6", "W5", "W4", "W3", "W2"]);
        assert_eq!(saved_recent(&env).len(), 5);
    }

    #[test]
    fn a_workspace_that_failed_to_open_or_create_is_not_listed() {
        let env = env();
        let mut session = Session::start(env.dirs.clone(), None);
        session.open(&env.ws_parent.join("missing"));
        let plain = env.ws_parent.join("plain");
        fs::create_dir_all(&plain).unwrap();
        session.open(&plain);
        assert!(recent(&session).is_empty());
        assert!(saved_recent(&env).is_empty());
    }

    #[test]
    fn a_failed_open_leaves_the_list_as_it_was_and_the_row_stays_when_the_folder_is_gone() {
        let env = env();
        let (a, b) = (env.ws_parent.join("A"), env.ws_parent.join("B"));
        let mut session = Session::start(env.dirs.clone(), None);
        session.create(&a);
        session.create(&b);
        session.leave();
        fs::remove_dir_all(&a).unwrap();
        // The list is not checked against the disk when it is shown.
        assert_eq!(recent(&session).len(), 2);
        session.open(&a);
        assert!(matches!(session.screen, Screen::Welcome));
        assert!(error_text(&session).contains(&a.display().to_string()));
        assert_eq!(recent(&session).len(), 2);
        assert_eq!(saved_recent(&env).len(), 2);
    }

    #[test]
    fn taking_one_off_the_list_saves_it_and_leaves_the_folder_alone() {
        let env = env();
        let (a, b) = (env.ws_parent.join("A"), env.ws_parent.join("B"));
        let mut session = Session::start(env.dirs.clone(), None);
        session.create(&a);
        session.create(&b);
        session.leave();
        session.forget_recent(&a);
        assert_eq!(recent(&session), vec![("B".to_string(), b)]);
        assert_eq!(saved_recent(&env).len(), 1);
        assert!(a.join("workspace.json").exists());
        // What is not there changes nothing.
        session.forget_recent(&a);
        assert_eq!(recent(&session).len(), 1);
        assert!(session.notice().is_none());
        // It can be opened and listed again.
        session.open(&a);
        assert_eq!(recent(&session).len(), 2);
    }

    #[test]
    fn a_file_from_before_the_list_shows_the_last_workspace_once_it_is_open() {
        let env = env();
        let root = env.ws_parent.join("Old");
        Session::start(env.dirs.clone(), None).create(&root);
        // The file as an earlier version wrote it: no list.
        fs::write(
            env.dirs.config.join("preferences.json"),
            format!(r#"{{"last_workspace": {:?}}}"#, root.display().to_string()),
        )
        .unwrap();
        let session = Session::new(env.dirs.clone(), None);
        assert!(recent(&session).is_empty());
        let mut session = Session::start(env.dirs.clone(), None);
        assert_eq!(open_name(&session), Some("Old"));
        assert_eq!(recent(&session), vec![("Old".to_string(), root.clone())]);
        assert_eq!(saved_recent(&env), vec![("Old".to_string(), root)]);
        session.leave();
        assert_eq!(recent(&session).len(), 1);
    }

    #[test]
    fn a_damaged_entry_in_the_file_does_not_cost_the_rest() {
        let env = env();
        let root = env.ws_parent.join("Good");
        Session::start(env.dirs.clone(), None).create(&root);
        let file = env.dirs.config.join("preferences.json");
        let path = root.display().to_string();
        fs::write(
            &file,
            format!(
                r#"{{"future": true, "recent_workspaces": [{{"name": 5}}, {{"name": "Good", "path": {path:?}}}]}}"#
            ),
        )
        .unwrap();

        let mut session = Session::new(env.dirs.clone(), None);
        assert_eq!(recent(&session), vec![("Good".to_string(), root)]);
        session.set_theme(ThemePreference::Dark);
        let after = fs::read_to_string(&file).unwrap();
        assert!(after.contains(r#""future": true"#), "{after}");
        assert!(
            after.contains("Good") && !after.contains(r#""name": 5"#),
            "{after}"
        );
    }

    #[test]
    fn a_workspace_waiting_for_a_choice_is_listed_only_once_a_version_is_chosen() {
        let env = env();
        let (_a, _b, root) = diverged(env.base());
        // A computer that never had it is asked about both versions.
        let mut at_a = session_on(&machine(env.base(), "c"));
        at_a.open(&root);
        assert!(matches!(at_a.screen, Screen::Conflict(_)));
        assert!(recent(&at_a).is_empty());
        at_a.cancel_conflict();
        assert!(recent(&at_a).is_empty());
        at_a.open(&root);
        at_a.choose(0);
        assert_eq!(recent(&at_a).len(), 1);
        assert_eq!(recent(&at_a)[0].1, root);
    }

    #[test]
    fn a_failure_saving_the_list_applies_the_change_and_warns() {
        let env = env();
        let a = env.ws_parent.join("A");
        let mut session = Session::start(env.dirs.clone(), None);
        session.create(&a);
        session.leave();
        fs::remove_dir_all(&env.dirs.config).unwrap();
        fs::write(&env.dirs.config, "in the way").unwrap();
        session.forget_recent(&a);
        assert!(recent(&session).is_empty());
        let notice = session.notice().expect("a warning");
        assert_eq!(notice.kind, NoticeKind::Warning);
        assert!(notice.text(Language::Es).contains("no se pudo guardar"));
    }

    #[test]
    fn leaving_keeps_the_last_workspace() {
        let env = env();
        let root = env.ws_parent.join("w");
        let mut session = Session::start(env.dirs.clone(), None);
        session.create(&root);
        session.leave();
        assert!(matches!(session.screen, Screen::Welcome));
        assert!(session.notice().is_none());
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
        assert!(session.notice().is_some());
    }

    #[test]
    fn the_tasks_of_a_workspace_are_not_kept_for_the_next_one() {
        let env = env();
        let mut session = Session::start(env.dirs.clone(), None);
        session.create(&env.ws_parent.join("A"));
        assert!(session.add_task("one"));
        session.create(&env.ws_parent.join("B"));
        assert!(session.tasks().is_empty());
    }

    #[test]
    fn completing_a_task_that_repeats_adds_the_next_one_to_the_list_and_reopening_takes_it_out() {
        use open_productivity_core::recurrence::{self, Every, Recurrence};

        let env = env();
        let mut session = Session::start(env.dirs.clone(), None);
        session.create(&env.ws_parent.join("A"));
        let today = jiff::ZonedDateTime::now().date();
        let id = session.add_task_on("one", Some(today)).unwrap();
        let rule = Recurrence {
            interval: 1,
            every: Every::Days,
            from: recurrence::From::Due,
        };
        let db = session.database.as_mut().unwrap();
        db.set_task_recurrence(&id, Some(rule), today).unwrap();
        // Not a change, but it reads the list again, where the rule is now.
        session.set_task_completed(&id, false, &jiff::ZonedDateTime::now());
        assert_eq!(session.tasks().len(), 1);

        session.set_task_completed(&id, true, &jiff::ZonedDateTime::now());
        let tasks = session.tasks();
        assert_eq!(tasks.len(), 2);
        let next = tasks.iter().find(|t| t.completed_at.is_none()).unwrap();
        assert_ne!(next.id, id);
        assert!(next.due.unwrap().date > today);

        session.set_task_completed(&id, false, &jiff::ZonedDateTime::now());
        assert_eq!(session.tasks().len(), 1);
        assert!(session.tasks()[0].completed_at.is_none());
    }

    #[test]
    fn creating_a_task_from_a_line_keeps_it_whole_and_tells_it_only_if_asked() {
        let env = env();
        let mut session = Session::start(env.dirs.clone(), Some("es".into()));
        session.create(&env.ws_parent.join("Mine"));
        let home = session.add_group("Hogar", None).unwrap();
        let today = Date::constant(2026, 12, 12);
        let read = open_productivity_core::quick_add::parse(
            "Comprar pan mañana 18:00 #hogar",
            &[],
            today,
            Language::Es,
            session.groups(),
        );
        assert!(session.create_task(&read, today, false).is_some());
        assert!(session.notices().is_empty());
        let task = session.tasks().last().unwrap().clone();
        assert_eq!(task.title, "Comprar pan");
        assert_eq!(task.group, Some(home));
        let due = task.due.unwrap();
        assert_eq!(due.date, Date::constant(2026, 12, 13));
        assert!(due.time.is_some());
        let (_, cause) = session.create_task(&read, today, true).unwrap();
        assert!(matches!(cause, Cause::Created { place: Some(ref place), .. } if place == "Hogar"));
        assert_eq!(session.notices().len(), 1);
        // Going to another list makes it obsolete, as with the one of a repeating task.
        session.go_to(Section::Tasks(TaskList::Today));
        assert!(session.notices().is_empty());
        // Nothing but data is no task, and no error.
        let only_data = open_productivity_core::quick_add::parse(
            "mañana #hogar",
            &[],
            today,
            Language::Es,
            session.groups(),
        );
        let count = session.tasks().len();
        assert!(session.create_task(&only_data, today, true).is_none());
        assert_eq!(session.tasks().len(), count);
        assert!(session.notices().is_empty());
    }

    #[test]
    fn picker_failure_is_shown() {
        let env = env();
        let mut session = Session::start(env.dirs.clone(), None);
        session.picker_failed();
        let notice = session.notice().unwrap();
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
        assert!(session.notice().is_none());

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
        let notice = session.notice().unwrap();
        assert_eq!(notice.kind, NoticeKind::Warning);
        assert!(matches!(notice.cause, Cause::SettingNotSaved(_)));
    }

    #[test]
    fn a_notice_follows_the_language_it_is_drawn_in() {
        let env = env();
        let mut session = Session::start(env.dirs.clone(), None);
        session.open(&env.ws_parent.join("nope"));
        let notice = session.notice().cloned().unwrap();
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
        assert!(session.notice().is_none());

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
        let notice = session.notice().unwrap();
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
        assert!(session.notice().is_some());
        break_settings(&session, false);
        session.set_first_weekday(Weekday::Friday);
        assert!(session.notice().is_none());
        assert_eq!(session.first_weekday(), Weekday::Friday);

        // A failed preferences save is cleared by a preferences save that works.
        let config = env.dirs.config.clone();
        fs::remove_dir_all(&config).unwrap();
        fs::write(&config, "in the way").unwrap();
        session.set_theme(ThemePreference::Dark);
        assert!(matches!(
            session.notice().unwrap().cause,
            Cause::SettingNotSaved(_)
        ));
        fs::remove_file(&config).unwrap();
        session.set_theme(ThemePreference::Light);
        assert!(session.notice().is_none());
    }

    #[test]
    fn a_successful_save_keeps_notices_of_other_kinds() {
        let env = env();
        let mut session = Session::start(env.dirs.clone(), None);
        session.picker_failed();
        session.set_theme(ThemePreference::Dark);
        session.set_sidebar_collapsed(true);
        assert_eq!(session.notice().unwrap().cause, Cause::PickerFailed);

        session.path_error(Cause::PathEmpty);
        session.set_language(Some(Language::En));
        assert_eq!(session.notice().unwrap().cause, Cause::PathEmpty);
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

    fn change_day(session: &mut Session, day: Weekday) {
        session.set_first_weekday(day);
        let failed = session
            .notices()
            .iter()
            .any(|n| matches!(n.cause, Cause::FirstWeekdayNotSaved(_)));
        assert!(!failed);
        assert_eq!(session.first_weekday(), day);
    }

    fn loaded_from(session: &Session) -> Option<String> {
        session.notices().iter().find_map(|n| match &n.cause {
            Cause::Loaded { device, .. } => Some(device.clone()),
            _ => None,
        })
    }

    fn versions_of(session: &Session) -> &[Version] {
        match &session.screen {
            Screen::Conflict(screen) => &screen.versions,
            _ => panic!("no conflict on screen"),
        }
    }

    #[test]
    fn a_new_computer_recovers_the_workspace_and_says_where_it_came_from() {
        let env = env();
        let (a, b) = (machine(env.base(), "a"), machine(env.base(), "b"));
        let root = env.ws_parent.join("Shared");
        let mut at_a = session_on(&a);
        at_a.create(&root);
        change_day(&mut at_a, Weekday::Wednesday);
        publish(&mut at_a);

        let at_b = open_on(&b, &root);
        assert_eq!(open_name(&at_b), Some("Shared"));
        assert_eq!(at_b.first_weekday(), Weekday::Wednesday);
        assert_eq!(loaded_from(&at_b).as_deref(), Some("a"));
        let notice = at_b.notice().unwrap();
        assert_eq!(notice.kind, NoticeKind::Info);
        // The date is in the sentence, in the language of the interface.
        assert!(
            notice
                .text(Language::Es)
                .starts_with("Se cargaron los cambios de a, del ")
        );
        assert!(
            notice
                .text(Language::En)
                .starts_with("Loaded the changes from a, made on ")
        );
    }

    #[test]
    fn changes_go_and_come_back_and_a_computer_that_is_up_to_date_hears_nothing() {
        let env = env();
        let (a, b) = (machine(env.base(), "a"), machine(env.base(), "b"));
        let root = env.ws_parent.join("Shared");
        let mut at_a = session_on(&a);
        at_a.create(&root);
        change_day(&mut at_a, Weekday::Wednesday);
        publish(&mut at_a);

        let mut at_b = open_on(&b, &root);
        change_day(&mut at_b, Weekday::Thursday);
        publish(&mut at_b);

        let again = open_on(&a, &root);
        assert_eq!(again.first_weekday(), Weekday::Thursday);
        assert_eq!(loaded_from(&again).as_deref(), Some("b"));
        // Nothing to publish: what A has is what B published.
        assert!(!again.is_dirty());

        let at_b = open_on(&b, &root);
        assert_eq!(at_b.first_weekday(), Weekday::Thursday);
        assert!(at_b.notice().is_none());
    }

    #[test]
    fn what_was_not_published_is_published_when_the_workspace_is_opened_again() {
        let env = env();
        let a = machine(env.base(), "a");
        let root = env.ws_parent.join("w");
        let mut session = session_on(&a);
        session.create(&root);
        change_day(&mut session, Weekday::Friday);
        assert!(session.is_dirty());
        // The application closed before it could.
        let mut again = open_on(&a, &root);
        assert_eq!(again.first_weekday(), Weekday::Friday);
        assert!(again.is_dirty());
        publish(&mut again);
        assert!(!again.is_dirty());
    }

    #[test]
    fn a_change_is_pending_once_and_only_if_it_changed_something() {
        let env = env();
        let mut session = session_on(&machine(env.base(), "a"));
        session.create(&env.ws_parent.join("w"));
        assert!(!session.is_dirty() && session.take_publish_job().is_none());
        session.set_first_weekday(Weekday::Sunday);
        assert!(session.is_dirty());
        assert!(session.take_publish_job().is_some());
        assert!(session.take_publish_job().is_none());
        // Saving what was already there is not a change.
        session.set_first_weekday(Weekday::Sunday);
        assert!(!session.is_dirty());
        session.set_first_weekday(Weekday::Monday);
        session.leave();
        assert!(
            !session.is_dirty(),
            "nothing is pending without a workspace"
        );
    }

    #[test]
    fn two_computers_that_both_changed_are_asked_before_entering() {
        let env = env();
        let (a, _b, root) = diverged(env.base());
        let at_a = open_on(&a, &root);
        assert!(matches!(at_a.screen, Screen::Conflict(_)));
        assert_eq!(versions_of(&at_a).len(), 2);
        assert_eq!(versions_of(&at_a).iter().filter(|v| v.local).count(), 1);
        assert!(at_a.notices().is_empty());
        assert!(!at_a.is_dirty());
    }

    #[test]
    fn the_workspace_is_remembered_only_once_a_version_is_chosen() {
        let env = env();
        let (_a, _b, root) = diverged(env.base());
        // A third computer, which never had it: it sees both versions and none is its own.
        let c = machine(env.base(), "c");
        let mut at_c = open_on(&c, &root);
        assert_eq!(versions_of(&at_c).len(), 2);
        assert!(versions_of(&at_c).iter().all(|v| !v.local));
        assert_eq!(Preferences::load(&c.dirs.config).last_workspace, None);
        at_c.cancel_conflict();
        assert_eq!(Preferences::load(&c.dirs.config).last_workspace, None);
        let mut at_c = open_on(&c, &root);
        at_c.choose(0);
        assert_eq!(open_name(&at_c), Some("Shared"));
        assert_eq!(Preferences::load(&c.dirs.config).last_workspace, Some(root));
    }

    #[test]
    fn each_choice_enters_the_workspace_and_the_other_computer_gets_it_without_asking() {
        for choose_local in [true, false] {
            let env = env();
            let (a, b, root) = diverged(env.base());
            let mut at_a = open_on(&a, &root);
            let index = versions_of(&at_a)
                .iter()
                .position(|v| v.local == choose_local)
                .unwrap();
            at_a.choose(index);
            assert_eq!(open_name(&at_a), Some("Shared"));
            let expected = if choose_local {
                Weekday::Wednesday
            } else {
                Weekday::Thursday
            };
            assert_eq!(at_a.first_weekday(), expected);
            assert_eq!(
                Preferences::load(&a.dirs.config).last_workspace,
                Some(root.clone())
            );
            // The result is in no copy: it goes out at once.
            publish(&mut at_a);

            let at_b = open_on(&b, &root);
            assert_eq!(
                open_name(&at_b),
                Some("Shared"),
                "no question: {choose_local}"
            );
            assert_eq!(at_b.first_weekday(), expected);
            assert_eq!(loaded_from(&at_b).as_deref(), Some("a"));
        }
    }

    #[test]
    fn cancelling_the_conflict_changes_nothing() {
        let env = env();
        let (a, _b, root) = diverged(env.base());
        let mut at_a = open_on(&a, &root);
        let before = versions_of(&at_a).to_vec();
        at_a.cancel_conflict();
        assert!(matches!(at_a.screen, Screen::Welcome));
        assert!(at_a.notices().is_empty());

        // The same question again, with the same versions, and no backup was made.
        let again = open_on(&a, &root);
        assert_eq!(versions_of(&again), before.as_slice());
        let workspaces = a.dirs.data.join("workspaces");
        for entry in fs::read_dir(workspaces).unwrap() {
            assert!(!entry.unwrap().path().join("backups").exists());
        }
    }

    #[test]
    fn a_version_can_be_chosen_once_and_only_among_those_shown() {
        let env = env();
        let (a, _b, root) = diverged(env.base());
        let mut at_a = open_on(&a, &root);
        assert!(at_a.choose_version(2).is_none());
        let request = at_a.choose_version(0).expect("the first version");
        // Pressed again while it is loading: nothing, and it cannot be cancelled either.
        assert!(at_a.choose_version(1).is_none());
        at_a.cancel_conflict();
        assert!(matches!(&at_a.screen, Screen::Conflict(s) if s.resolving));
        let resolved = crate::app::work::resolve_job(request);
        at_a.finish_resolve(resolved, &Moment::now());
        assert_eq!(open_name(&at_a), Some("Shared"));
    }

    #[test]
    fn a_failure_loading_the_version_leaves_the_conflict_to_choose_again() {
        let env = env();
        let (a, _b, root) = diverged(env.base());
        let mut at_a = open_on(&a, &root);
        let request = at_a.choose_version(0).unwrap();
        at_a.finish_resolve(
            Resolved::Failed {
                conflict: request.conflict,
                cause: Cause::DamagedCopy,
            },
            &Moment::now(),
        );
        let Screen::Conflict(screen) = &at_a.screen else {
            panic!("still the conflict");
        };
        assert!(!screen.resolving);
        let notice = at_a.notice().unwrap();
        assert_eq!(
            (notice.kind, &notice.cause),
            (NoticeKind::Error, &Cause::DamagedCopy)
        );
        assert!(at_a.choose_version(1).is_some(), "it can be chosen again");
    }

    fn write_bad_copy(root: &Path, name: &str) -> String {
        let id = this_device(&root.parent().unwrap().join(format!("id-{name}")))
            .unwrap()
            .id;
        fs::write(
            root.join("data").join(format!("{id}.db")),
            b"not a database",
        )
        .unwrap();
        format!("data/{id}.db")
    }

    #[test]
    fn a_damaged_copy_is_told_by_name_and_the_workspace_opens_anyway() {
        let env = env();
        let a = machine(env.base(), "a");
        let root = env.ws_parent.join("w");
        let mut first = session_on(&a);
        first.create(&root);
        let file = write_bad_copy(&root, "x");
        let session = open_on(&a, &root);
        assert_eq!(open_name(&session), Some("w"));
        let notice = session.notice().unwrap();
        assert_eq!(notice.kind, NoticeKind::Warning);
        assert!(notice.text(Language::Es).contains(&file));
        assert!(notice.text(Language::Es).contains("dañada"));
        assert!(notice.text(Language::En).contains("damaged"));
    }

    #[test]
    fn several_copies_with_problems_are_one_sentence_and_show_with_the_loaded_notice() {
        let env = env();
        let (a, b) = (machine(env.base(), "a"), machine(env.base(), "b"));
        let root = env.ws_parent.join("w");
        let mut at_a = session_on(&a);
        at_a.create(&root);
        change_day(&mut at_a, Weekday::Saturday);
        publish(&mut at_a);
        for name in ["x", "y", "z"] {
            write_bad_copy(&root, name);
        }
        let at_b = open_on(&b, &root);
        assert_eq!(at_b.first_weekday(), Weekday::Saturday);
        let kinds: Vec<_> = at_b.notices().iter().map(|n| n.kind).collect();
        assert_eq!(kinds, [NoticeKind::Info, NoticeKind::Warning]);
        assert_eq!(at_b.notices()[1].cause, Cause::CopyProblems { count: 3 });
        assert!(at_b.notices()[1].text(Language::Es).contains("3 copias"));
    }

    #[test]
    fn the_problems_of_the_copies_are_also_shown_with_the_conflict() {
        let env = env();
        let (a, _b, root) = diverged(env.base());
        let file = write_bad_copy(&root, "x");
        let at_a = open_on(&a, &root);
        assert!(matches!(at_a.screen, Screen::Conflict(_)));
        assert!(at_a.notice().unwrap().text(Language::Es).contains(&file));
    }

    #[test]
    fn without_this_computers_identity_nothing_can_be_opened() {
        let env = env();
        let mut session =
            Session::with_device(env.dirs.clone(), None, Err("the disk is full".into()));
        let told = |session: &Session| {
            let notice = session.notice().unwrap();
            assert_eq!(notice.kind, NoticeKind::Error);
            notice.text(Language::En)
        };
        assert!(told(&session).contains("the disk is full"));
        session.create(&env.ws_parent.join("w"));
        assert!(matches!(session.screen, Screen::Welcome));
        assert!(session.opening().is_none());
        assert!(told(&session).contains("no workspace can be opened"));
        assert!(!env.ws_parent.join("w").exists());
    }

    #[test]
    fn the_last_workspace_is_reopened_once_and_in_the_background() {
        let env = env();
        let root = env.ws_parent.join("w");
        Session::start(env.dirs.clone(), None).create(&root);
        let mut session = Session::new(env.dirs.clone(), None);
        // Nothing is read until the opening is started and run.
        assert!(matches!(session.screen, Screen::Welcome));
        let started = session.begin_last_workspace().expect("a last workspace");
        assert!(session.opening().is_some());
        assert!(session.begin_last_workspace().is_none());
        let opened = crate::app::work::open_job(started.request);
        assert!(session.finish_open(started.token, opened, &Moment::now()));
        assert_eq!(open_name(&session), Some("w"));
        assert!(session.opening().is_none());
    }

    #[test]
    fn the_result_of_an_opening_that_was_cancelled_or_replaced_is_dropped() {
        let env = env();
        let (a, b) = (env.ws_parent.join("a"), env.ws_parent.join("b"));
        let mut session = session_on(&machine(env.base(), "m"));
        let first = session.begin_create(&a).unwrap();
        session.reveal_opening(first.token);
        assert!(session.opening().unwrap().visible);
        session.cancel_opening();
        assert!(session.opening().is_none());
        let late = crate::app::work::open_job(first.request);
        assert!(!session.finish_open(first.token, late, &Moment::now()));
        assert!(matches!(session.screen, Screen::Welcome));

        // A second opening while the first is slow: the second wins.
        let slow = session.begin_create(&a).unwrap();
        let fast = session.begin_create(&b).unwrap();
        assert!(!session.opening().unwrap().visible);
        session.reveal_opening(slow.token);
        assert!(!session.opening().unwrap().visible, "only the current one");
        let fast_done = crate::app::work::open_job(fast.request);
        assert!(session.finish_open(fast.token, fast_done, &Moment::now()));
        let slow_done = crate::app::work::open_job(slow.request);
        assert!(!session.finish_open(slow.token, slow_done, &Moment::now()));
        assert_eq!(open_name(&session), Some("b"));
    }

    #[test]
    fn a_failure_while_starting_says_it_was_the_last_workspace() {
        let env = env();
        let root = env.ws_parent.join("gone");
        let a = machine(env.base(), "a");
        let mut first = session_on(&a);
        first.create(&root);
        fs::remove_dir_all(&root).unwrap();
        let mut session = session_on(&a);
        let started = session.begin_last_workspace().unwrap();
        let opened = crate::app::work::open_job(started.request);
        assert!(session.finish_open(started.token, opened, &Moment::now()));
        let notice = session.notice().unwrap();
        assert_eq!(notice.kind, NoticeKind::Warning);
        assert!(matches!(notice.cause, Cause::LastWorkspaceFailed { .. }));
    }

    #[test]
    fn a_failed_publication_is_told_and_a_later_one_that_works_clears_it() {
        let env = env();
        let mut session = session_on(&machine(env.base(), "a"));
        session.picker_failed();
        session.publish_failed();
        session.publish_failed();
        let causes: Vec<_> = session.notices().iter().map(|n| n.cause.clone()).collect();
        assert_eq!(causes, [Cause::PickerFailed, Cause::PublishFailed]);
        assert_eq!(session.notices()[1].kind, NoticeKind::Warning);
        session.publish_succeeded();
        assert_eq!(session.notices().len(), 1);
        // The other notices are still there.
        assert_eq!(session.notice().unwrap().cause, Cause::PickerFailed);
    }

    #[test]
    fn the_errors_of_the_core_have_a_text_a_person_understands() {
        use open_productivity_core::DatabaseError as E;
        let errors = [
            E::NewerSchema {
                found: 9,
                supported: 2,
            },
            E::OtherWorkspace,
            E::WorkspaceUnavailable,
            E::StaleArrival,
            E::InvalidChoice,
            E::DamagedCopy("integrity check".into()),
            E::NotInWal,
            E::Io(std::io::Error::other("disk")),
        ];
        for error in &errors {
            let cause = Cause::from(error);
            for l in Language::ALL {
                let text = text::cause(l, &cause);
                // No Rust: the technical wording stays in stderr.
                assert!(!text.contains("WAL") && !text.contains("arrival"), "{text}");
                assert!(!text.is_empty());
            }
        }
        assert_eq!(
            Cause::from(&E::OtherWorkspace),
            Cause::DatabaseOtherWorkspace
        );
        assert_eq!(Cause::from(&E::DamagedCopy("x".into())), Cause::DamagedCopy);
    }
}
