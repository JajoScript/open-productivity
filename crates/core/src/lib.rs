// SPDX-License-Identifier: GPL-3.0-or-later

//! Rules and data for Open Productivity. No UI dependencies: every path is a parameter.

mod database;
pub mod dates;
mod device;
mod export;
mod fsutil;
mod group;
mod preferences;
pub mod quick_add;
pub mod recurrence;
mod subtask;
mod task;
pub mod task_lists;
mod undo;
mod week;
mod workspace;

pub use database::{
    Arrival, ArrivalStatus, CopyProblem, CopyProblemKind, Database, DatabaseError, Version, publish,
};
pub use device::{Device, this_device};
pub use export::TasksExport;
pub use group::{Group, GroupError, GroupId};
pub use preferences::{Language, MotionPreference, Preferences, RecentWorkspace, ThemePreference};
pub use recurrence::{Every, Recurrence};
pub use rusqlite::Connection;
pub use subtask::Subtask;
pub use task::{Due, Task, TaskChange, TaskError, TaskId};
pub use undo::{Undo, Undone};
pub use week::{Weekday, first_weekday, set_first_weekday};
pub use workspace::{Workspace, WorkspaceError};
