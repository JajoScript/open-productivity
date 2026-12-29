// SPDX-License-Identifier: GPL-3.0-or-later

//! The steps of a task.

use super::Database;
use crate::domain::subtask::Subtask;
use crate::domain::task::{TaskError, TaskId};
use crate::domain::undo::Undo;
use crate::storage::{subtask, task, undo};

impl Database {
    /// Adds a step at the end of those of `parent`, which has to be a task and not a step.
    /// Trims the title; an empty one is `Err(TaskError::EmptyTitle)`.
    pub fn add_subtask(&mut self, parent: &TaskId, title: &str) -> Result<Subtask, TaskError> {
        let title = title.trim();
        if title.is_empty() {
            return Err(TaskError::EmptyTitle);
        }
        self.try_apply(|tx| {
            task::is_completed(tx, parent)?.ok_or(TaskError::NotFound)?;
            Ok((subtask::insert(tx, parent, title)?, true))
        })
    }

    /// Trims the title; an empty one is refused. Saving the title it has is not a change.
    pub fn rename_subtask(&mut self, id: &TaskId, title: &str) -> Result<(), TaskError> {
        let title = title.trim();
        if title.is_empty() {
            return Err(TaskError::EmptyTitle);
        }
        self.try_apply(|tx| {
            let (_, current) = subtask::find(tx, id)?.ok_or(TaskError::NotFound)?;
            if current.title == title {
                return Ok(((), false));
            }
            subtask::write_title(tx, id, title)?;
            Ok(((), true))
        })
    }

    /// It stays in its place. Setting the state it already has is not a change.
    pub fn set_subtask_completed(&mut self, id: &TaskId, completed: bool) -> Result<(), TaskError> {
        self.try_apply(|tx| {
            let (_, current) = subtask::find(tx, id)?.ok_or(TaskError::NotFound)?;
            if current.completed_at.is_some() == completed {
                return Ok(((), false));
            }
            subtask::write_completed(tx, id, completed)?;
            Ok(((), true))
        })
    }

    /// Moves a step to `index` among those of its task, completed ones included and itself
    /// not counted; past the last one puts it at the end. Leaving it where it is is not a
    /// change.
    pub fn move_subtask(&mut self, id: &TaskId, index: usize) -> Result<(), TaskError> {
        self.try_apply(|tx| {
            let (parent, _) = subtask::find(tx, id)?.ok_or(TaskError::NotFound)?;
            let mut ids: Vec<TaskId> = subtask::of(tx, &parent)?.iter().map(|s| s.id).collect();
            let before = ids.iter().position(|other| other == id);
            ids.retain(|other| other != id);
            let index = index.min(ids.len());
            if before == Some(index) {
                return Ok(((), false));
            }
            ids.insert(index, *id);
            subtask::place(tx, &ids)?;
            Ok(((), true))
        })
    }

    /// Sets `deleted_at`; the step keeps pointing at its task. Gives how to take it back.
    pub fn delete_subtask(&mut self, id: &TaskId) -> Result<Undo, TaskError> {
        self.try_apply(|tx| {
            let gone = undo::delete_step_recorded(tx, id)?.ok_or(TaskError::NotFound)?;
            Ok((Undo::step_deleted(gone), true))
        })
    }
}
