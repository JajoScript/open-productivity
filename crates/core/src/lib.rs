// SPDX-License-Identifier: GPL-3.0-or-later

//! Rules and data for Open Productivity. No UI dependencies: every path is a parameter.

mod domain;
mod fsutil;
mod storage;
mod workspace;

pub use domain::week::{Weekday, first_weekday, set_first_weekday};
pub use domain::{dates, quick_add, recurrence, task_lists};
pub use recurrence::{Every, Recurrence};
pub use rusqlite::Connection;
pub use storage::export::TasksExport;
pub use storage::group::{Group, GroupError, GroupId};
pub use storage::subtask::Subtask;
pub use storage::task::{Due, Task, TaskChange, TaskError, TaskId};
pub use storage::undo::{Undo, Undone};
pub use storage::{
    Arrival, ArrivalStatus, CopyProblem, CopyProblemKind, Database, DatabaseError, Version, publish,
};
pub use workspace::{
    Device, Language, MotionPreference, Preferences, RecentWorkspace, ThemePreference, Workspace,
    WorkspaceError, this_device,
};
