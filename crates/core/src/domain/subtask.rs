// SPDX-License-Identifier: GPL-3.0-or-later

//! The steps of a task.

use crate::domain::task::TaskId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subtask {
    pub id: TaskId,
    pub title: String,
    pub completed_at: Option<i64>,
}
