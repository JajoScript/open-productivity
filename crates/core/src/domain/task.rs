// SPDX-License-Identifier: GPL-3.0-or-later

//! Tasks: what they are, what can change in them, and how a change reads back.

use std::fmt;

use uuid::Uuid;

use crate::domain::dates::{Date, Time};
use crate::domain::group::GroupId;
use crate::domain::recurrence::Recurrence;
use crate::domain::subtask::Subtask;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TaskId(pub(crate) Uuid);

impl fmt::Display for TaskId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub id: TaskId,
    pub title: String,
    pub created_at: i64,
    pub completed_at: Option<i64>,
    /// How far a pending task is. A completed task keeps the one it had when it was
    /// completed, so that reopening it (or taking the completion back) leaves it where it was.
    pub progress: Progress,
    pub note: String,
    pub due: Option<Due>,
    pub urgent: bool,
    pub important: bool,
    /// `None`: in the inbox.
    pub group: Option<GroupId>,
    /// The manual order within its group or the inbox.
    pub position: i64,
    /// Its steps, in order.
    pub subtasks: Vec<Subtask>,
    /// `None` also when the rule that is saved cannot be read: it stays saved, untouched.
    pub recurrence: Option<Recurrence>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Progress {
    #[default]
    Todo,
    Doing,
}

impl Progress {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Todo => "todo",
            Self::Doing => "doing",
        }
    }

    /// A value that is not known (as another version would write) reads as `Todo`; the
    /// saved text is not touched by reading it.
    pub(crate) fn from_text(text: &str) -> Self {
        match text {
            "doing" => Self::Doing,
            _ => Self::Todo,
        }
    }
}

/// Where a task can be put on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Column {
    Todo,
    Doing,
    Done,
}

/// Local, without a time zone. Times are kept to the minute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Due {
    pub date: Date,
    pub time: Option<Time>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskChange {
    /// Trimmed; an empty one is refused.
    Title(String),
    Note(String),
    /// `None` removes the date and the time.
    Due(Option<Due>),
    Urgent(bool),
    Important(bool),
}

#[derive(Debug)]
pub enum TaskError {
    EmptyTitle,
    /// There is no such task or group, or it was deleted.
    NotFound,
    /// A rule that could not be saved and read back (see `Recurrence::is_valid`).
    InvalidRecurrence,
    /// A task that repeats cannot lose its date.
    RepeatsNeedADate,
    Sqlite(rusqlite::Error),
}

impl fmt::Display for TaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyTitle => write!(f, "the task has no title"),
            Self::NotFound => write!(f, "the task or the group does not exist"),
            Self::InvalidRecurrence => write!(f, "the repetition is not valid"),
            Self::RepeatsNeedADate => write!(f, "a task that repeats needs a date"),
            Self::Sqlite(e) => write!(f, "database error: {e}"),
        }
    }
}

impl std::error::Error for TaskError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Sqlite(e) => Some(e),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for TaskError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Sqlite(e)
    }
}

/// The date and the time of a task as they are saved, readable or not.
pub(crate) type RawDue = (Option<String>, Option<String>);
/// The rule and where it counts from as they are saved, readable or not.
pub(crate) type RawRule = (Option<String>, Option<String>);

/// What an undo compares and puts back of a task, as saved.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Raw {
    pub completed_at: Option<i64>,
    pub progress: String,
    pub due: RawDue,
    pub rule: RawRule,
}

/// `task` with `change` made to it, as it will be read back.
pub(crate) fn changed(task: &Task, change: TaskChange) -> Task {
    let mut task = task.clone();
    match change {
        TaskChange::Title(title) => task.title = title,
        TaskChange::Note(note) => task.note = note,
        TaskChange::Due(due) => {
            if due.is_none() {
                task.recurrence = None;
            }
            task.due = due.map(|due| Due {
                time: due.time.map(|t| Time::constant(t.hour(), t.minute(), 0, 0)),
                ..due
            });
        }
        TaskChange::Urgent(urgent) => task.urgent = urgent,
        TaskChange::Important(important) => task.important = important,
    }
    task
}
