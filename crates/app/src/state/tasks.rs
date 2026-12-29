// SPDX-License-Identifier: GPL-3.0-or-later

//! The tasks and steps of the open workspace.

use open_productivity_core::{Column, GroupId, Recurrence, Task, TaskChange, TaskError, TaskId};

use open_productivity_core::Due;
use open_productivity_core::dates::Date;
use open_productivity_core::quick_add::QuickTask;

use super::Session;
use super::cause::Cause;
use super::notices::{Notice, NoticeKind};
use super::undo::Undoable;

impl Session {
    /// Pending first, then completed, each in the order they were written.
    pub fn tasks(&self) -> &[Task] {
        &self.tasks
    }

    /// The tasks could not be read and there is nothing from before to show: unknown, which
    /// is not the same as none.
    pub fn tasks_unknown(&self) -> bool {
        self.tasks_unread && self.tasks.is_empty()
    }

    /// Changes whenever the tasks are read again, whether or not they came out different.
    pub fn tasks_revision(&self) -> u64 {
        self.tasks_revision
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

    /// Sets urgent and important together, as moving to a quadrant does. `true` if it
    /// changed; where the task already is, nothing is saved or said. The notice can undo it.
    pub fn mark_task(&mut self, id: &TaskId, urgent: bool, important: bool) -> bool {
        let Some(db) = self.database.as_mut() else {
            return false;
        };
        match db.set_task_marks(id, urgent, important) {
            Ok((task, Some(undo))) => {
                self.task_saved();
                let title = task.title;
                self.remember(
                    undo,
                    Undoable::Marked(title.clone()),
                    Cause::Marked {
                        title,
                        urgent,
                        important,
                    },
                );
                true
            }
            Ok((_, None)) => false,
            Err(e) => {
                self.task_failed(&e);
                false
            }
        }
    }

    /// Takes the task to a day, keeping its time, or to no date. `true` if it moved; where it
    /// already is, nothing is saved or said. One that repeats cannot lose its date: the
    /// notice says so. The notice of a move can undo it.
    pub fn move_task_to_day(&mut self, id: &TaskId, day: Option<Date>) -> bool {
        let Some(db) = self.database.as_mut() else {
            return false;
        };
        match db.move_task_to_day(id, day) {
            Ok((task, Some(undo))) => {
                self.task_saved();
                let cause = match day {
                    Some(date) => Cause::Rescheduled { count: 1, date },
                    None => Cause::Unscheduled { title: task.title },
                };
                self.remember(undo, Undoable::Rescheduled(1), cause);
                true
            }
            Ok((_, None)) => false,
            Err(TaskError::RepeatsNeedADate) => {
                let title = self
                    .tasks
                    .iter()
                    .find(|task| task.id == *id)
                    .map(|task| task.title.clone())
                    .unwrap_or_default();
                self.show_toast(
                    Notice {
                        kind: NoticeKind::Warning,
                        cause: Cause::KeepsItsDate { title },
                    },
                    false,
                );
                false
            }
            Err(e) => {
                self.task_failed(&e);
                false
            }
        }
    }

    /// Puts a task in a column of the board: into Done it completes (and the next of one that
    /// repeats starts in Todo), out of Done it reopens, else only the progress changes.
    /// `true` if it changed; where it already is, nothing is saved or said. The notice can
    /// undo it.
    pub fn move_task_to(&mut self, id: &TaskId, column: Column, now: &jiff::ZonedDateTime) -> bool {
        let Some(title) = self
            .tasks
            .iter()
            .find(|task| task.id == *id)
            .map(|task| task.title.clone())
        else {
            return false;
        };
        let Some(db) = self.database.as_mut() else {
            return false;
        };
        match db.move_task_to(id, column, now) {
            Ok((next, Some(undo))) => {
                self.task_saved();
                let date = next.and_then(|next| next.due).map(|due| due.date);
                let (what, cause) = match (column, date) {
                    (Column::Done, Some(next)) => (
                        Undoable::Completed(title.clone()),
                        Cause::Repeats { title, next },
                    ),
                    (Column::Done, None) => (
                        Undoable::Completed(title.clone()),
                        Cause::Completed { title },
                    ),
                    _ => (
                        Undoable::Progressed(title.clone()),
                        Cause::Progressed { title, column },
                    ),
                };
                self.remember(undo, what, cause);
                true
            }
            Ok((_, None)) => false,
            Err(e) => {
                self.task_failed(&e);
                false
            }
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
            Ok((after, undo)) => {
                let count = after.iter().filter(|task| !before.contains(task)).count();
                if count == 0 {
                    return;
                }
                self.task_saved();
                if let Some(undo) = undo {
                    self.remember(
                        undo,
                        Undoable::Rescheduled(count),
                        Cause::Rescheduled { count, date },
                    );
                }
            }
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
            Ok((next, undo)) => {
                self.task_saved();
                let title = title.unwrap_or_default();
                let next = next.filter(|_| completed);
                let date = next.as_ref().and_then(|next| next.due).map(|due| due.date);
                if let Some(undo) = undo {
                    let (what, cause) = match (completed, date) {
                        (false, _) => {
                            (Undoable::Reopened(title.clone()), Cause::Reopened { title })
                        }
                        (true, Some(next)) => (
                            Undoable::Completed(title.clone()),
                            Cause::Repeats { title, next },
                        ),
                        (true, None) => (
                            Undoable::Completed(title.clone()),
                            Cause::Completed { title },
                        ),
                    };
                    self.remember(undo, what, cause);
                }
                next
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

    /// `true` if the task is gone from the list.
    pub fn delete_task(&mut self, id: &TaskId) -> bool {
        let title = self
            .tasks
            .iter()
            .find(|task| task.id == *id)
            .map(|task| task.title.clone())
            .unwrap_or_default();
        let Some(db) = &mut self.database else {
            return false;
        };
        match db.delete_task(id) {
            Ok(undo) => {
                self.task_saved();
                self.remember(
                    undo,
                    Undoable::Deleted(title.clone()),
                    Cause::Deleted { title },
                );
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
        let title = self
            .tasks
            .iter()
            .flat_map(|task| &task.subtasks)
            .find(|step| step.id == *id)
            .map(|step| step.title.clone())
            .unwrap_or_default();
        let Some(db) = &mut self.database else {
            return false;
        };
        match db.delete_subtask(id) {
            Ok(undo) => {
                self.task_saved();
                self.remember(
                    undo,
                    Undoable::StepDeleted(title.clone()),
                    Cause::StepDeleted { title },
                );
                true
            }
            Err(e) => {
                self.task_failed(&e);
                false
            }
        }
    }

    pub(super) fn task_saved(&mut self) {
        self.clear_save_failure();
        self.dirty = true;
        self.read_tasks();
    }

    pub(super) fn task_failed(&mut self, error: &TaskError) {
        self.show(Notice::warning(Cause::TaskNotSaved(error.to_string())));
        self.read_tasks();
    }

    pub(super) fn read_tasks(&mut self) {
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
        self.tasks_revision += 1;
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
}
