// SPDX-License-Identifier: GPL-3.0-or-later

//! Rules and data for Open Productivity. No UI dependencies: every path is a parameter.

#[cfg(test)]
mod dependency_rules;
mod domain;
mod fsutil;
mod storage;
mod workspace;

pub use domain::export::TasksExport;
pub use domain::group::{Group, GroupError, GroupId};
pub use domain::quadrant::{Quadrant, quadrants};
pub use domain::subtask::Subtask;
pub use domain::task::{Column, Due, Progress, Task, TaskChange, TaskError, TaskId};
pub use domain::undo::{Undo, Undone};
pub use domain::week::Weekday;
pub use domain::{
    Language, board, dates, days, empty_list, quadrant, quick_add, recurrence, search, task_lists,
};
pub use recurrence::{Every, Recurrence};
pub use rusqlite::Connection;
pub use storage::{
    Arrival, ArrivalStatus, CopyProblem, CopyProblemKind, Database, DatabaseError, Version,
    first_weekday, publish, set_first_weekday,
};
pub use workspace::{
    Device, MotionPreference, Preferences, RecentWorkspace, TaskView, ThemePreference, Workspace,
    WorkspaceError, this_device,
};
