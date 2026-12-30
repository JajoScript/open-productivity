// SPDX-License-Identifier: GPL-3.0-or-later

//! Why a notice exists, as data, and what a person types that cannot be a path.

use std::path::{Path, PathBuf};

use open_productivity_core::{
    Column, CopyProblem, CopyProblemKind, DatabaseError, Recurrence, Weekday, WorkspaceError,
};

use open_productivity_core::Due;
use open_productivity_core::dates::Date;

use super::notices::Slot;
use super::undo::Undoable;
use crate::state::clock::Stamp;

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
    /// The copy made before upgrading the database failed: it was not upgraded.
    UpgradeBackup(String),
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
    /// The tasks file: nothing was typed, or what was typed is not a full path.
    ExportPathEmpty,
    ExportPathNotAbsolute(String),
    /// The typed path is a folder, not a file.
    ExportIsFolder(PathBuf),
    /// The tasks could not be read or the file could not be written.
    ExportFailed(String),
    /// The file is where `path` says and has `count` tasks.
    Exported {
        count: usize,
        path: PathBuf,
    },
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
    Completed {
        title: String,
    },
    /// A completed task was marked pending again.
    Reopened {
        title: String,
    },
    Deleted {
        title: String,
    },
    StepDeleted {
        title: String,
    },
    /// The overdue tasks were moved to `date`.
    Rescheduled {
        count: usize,
        date: Date,
    },
    /// A task was left with no date.
    Unscheduled {
        title: String,
    },
    /// A task that repeats cannot be left with no date.
    KeepsItsDate {
        title: String,
    },
    /// A task was moved to another quadrant: these are its marks now.
    Marked {
        title: String,
        urgent: bool,
        important: bool,
    },
    /// A task was put in a column of the board that is not Done.
    Progressed {
        title: String,
        column: Column,
    },
    /// What undoing brought back.
    Undone(Undoable),
    /// The thing to undo was changed afterwards.
    TooLate,
}

/// Why a copy of another computer could not be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProblemKind {
    Damaged,
    NewerVersion,
    Unreadable,
    OtherWorkspace,
}

impl Cause {
    pub(super) fn slot(&self) -> Slot {
        match self {
            Cause::Loaded { .. } | Cause::CopyProblem { .. } | Cause::CopyProblems { .. } => {
                Slot::Arrival
            }
            Cause::PublishFailed => Slot::Publish,
            _ => Slot::General,
        }
    }

    /// What the person just did or undid: it floats at the bottom and goes by itself. The
    /// rest are problems and news from other computers, which stay where they are.
    pub(super) fn is_event(&self) -> bool {
        matches!(
            self,
            Cause::Created { .. }
                | Cause::Repeats { .. }
                | Cause::Completed { .. }
                | Cause::Reopened { .. }
                | Cause::Deleted { .. }
                | Cause::StepDeleted { .. }
                | Cause::Rescheduled { .. }
                | Cause::Marked { .. }
                | Cause::Unscheduled { .. }
                | Cause::KeepsItsDate { .. }
                | Cause::Progressed { .. }
                | Cause::Undone(_)
                | Cause::TooLate
        )
    }

    /// Notices that a later successful export makes obsolete.
    pub(super) fn is_export_failure(&self) -> bool {
        matches!(
            self,
            Cause::ExportPathEmpty
                | Cause::ExportPathNotAbsolute(_)
                | Cause::ExportIsFolder(_)
                | Cause::ExportFailed(_)
        )
    }

    /// Notices that a later successful save makes obsolete.
    pub(super) fn is_save_failure(&self) -> bool {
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
            DatabaseError::UpgradeBackup(detail) => Cause::UpgradeBackup(detail.clone()),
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
