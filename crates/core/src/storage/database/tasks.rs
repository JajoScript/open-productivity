// SPDX-License-Identifier: GPL-3.0-or-later

//! Tasks: adding, changing, completing, moving, deleting and taking an action back.

use jiff::ZonedDateTime as Zoned;

use super::Database;
use crate::domain::dates::Date;
use crate::domain::export::TasksExport;
use crate::domain::group::GroupId;
use crate::domain::recurrence::{self, Recurrence};
use crate::domain::task::{Column, Due, Progress, Task, TaskChange, TaskError, TaskId, changed};
use crate::domain::task_lists::day_of;
use crate::domain::undo::{Gone, Undo, Undone};
use crate::storage::database::DatabaseError;
use crate::storage::{group, subtask, task, undo};
use crate::workspace::Workspace;

impl Database {
    /// Trims the title; an empty one is `Err(TaskError::EmptyTitle)`.
    pub fn add_task(&mut self, title: &str) -> Result<Task, TaskError> {
        self.add_task_in(title, None, None)
    }

    /// Like `add_task`, at the end of `group` and with its due date and time, all in the
    /// same change.
    pub fn add_task_in(
        &mut self,
        title: &str,
        group: Option<GroupId>,
        due: Option<Due>,
    ) -> Result<Task, TaskError> {
        self.create(title, group, due, None)
    }

    /// Like `add_task_in`, and repeating. A repetition without a date gets the first one of
    /// the series from `today`, as `set_task_recurrence` does. A rule that cannot be saved
    /// and read back is `InvalidRecurrence`. All in the same change; if anything fails,
    /// nothing is saved.
    pub fn create_task(
        &mut self,
        title: &str,
        group: Option<GroupId>,
        due: Option<Due>,
        recurrence: Option<Recurrence>,
        today: Date,
    ) -> Result<Task, TaskError> {
        if recurrence.as_ref().is_some_and(|r| !r.is_valid()) {
            return Err(TaskError::InvalidRecurrence);
        }
        let due = due.or_else(|| {
            recurrence.as_ref().map(|r| Due {
                date: r.first(today),
                time: None,
            })
        });
        self.create(title, group, due, recurrence)
    }

    /// `recurrence` has already been checked, and `due` is set if it repeats.
    fn create(
        &mut self,
        title: &str,
        group: Option<GroupId>,
        due: Option<Due>,
        recurrence: Option<Recurrence>,
    ) -> Result<Task, TaskError> {
        let title = title.trim();
        if title.is_empty() {
            return Err(TaskError::EmptyTitle);
        }
        self.try_apply(|tx| {
            if let Some(id) = group
                && !group::list(tx)?.iter().any(|g| g.id == id)
            {
                return Err(TaskError::NotFound);
            }
            let mut new = task::insert(tx, title, group)?;
            if due.is_some() {
                new = changed(&new, TaskChange::Due(due));
                task::write_detail(tx, &new)?;
            }
            if let Some(rule) = recurrence {
                task::write_recurrence(tx, &new.id, Some(&rule))?;
                new.recurrence = Some(rule);
            }
            Ok((new, true))
        })
    }

    /// Moves a task to `group` (`None`: the inbox), where it ends up at `index` among the
    /// pending ones; `None`, or past the last one, puts it at the end. Leaving it where it
    /// is is not a change, and neither is moving a completed task within its group.
    pub fn move_task(
        &mut self,
        id: &TaskId,
        group: Option<GroupId>,
        index: Option<usize>,
    ) -> Result<Task, TaskError> {
        self.try_apply(|tx| {
            let current = task::find(tx, id)?.ok_or(TaskError::NotFound)?;
            if let Some(to) = group
                && !group::list(tx)?.iter().any(|g| g.id == to)
            {
                return Err(TaskError::NotFound);
            }
            let same = current.group == group;
            let pending = current.completed_at.is_none();
            let mut tasks = task::in_group(tx, group)?;
            let mut before = 0;
            if let Some(at) = tasks.iter().position(|t| t.id == *id) {
                before = tasks[..at].iter().filter(|t| t.pending).count();
                tasks.remove(at);
            }
            let others: Vec<usize> = (0..tasks.len()).filter(|&i| tasks[i].pending).collect();
            let index = index.map_or(others.len(), |i| i.min(others.len()));
            if same && (!pending || index == before) {
                return Ok((current, false));
            }
            let at = others.get(index).copied().unwrap_or(tasks.len());
            tasks.insert(at, task::Placed { id: *id, pending });
            task::place(tx, &tasks, group)?;
            if !same {
                task::place(tx, &task::in_group(tx, current.group)?, current.group)?;
            }
            let moved = task::find(tx, id)?.ok_or(TaskError::NotFound)?;
            Ok((moved, true))
        })
    }

    /// Pending first, then completed, each by `created_at`; deleted ones are left out.
    pub fn tasks(&self) -> Result<Vec<Task>, rusqlite::Error> {
        task::list(&self.conn)
    }

    /// Completes or reopens a task. Doing what is already done is not a change and gives
    /// `None`.
    ///
    /// Completing one that repeats also creates the next one, in the same change and in the
    /// place the completed one had in the manual order; that is what is returned. Reopening
    /// it removes the next one if nobody has touched it, and otherwise leaves both and
    /// the reopened one stops repeating. `now` gives the moment of completion and the day
    /// the series counts from.
    ///
    /// Also how to take it back, if anything changed.
    pub fn set_task_completed(
        &mut self,
        id: &TaskId,
        completed: bool,
        now: &Zoned,
    ) -> Result<(Option<Task>, Option<Undo>), TaskError> {
        self.try_apply(|tx| {
            let current = task::find(tx, id)?.ok_or(TaskError::NotFound)?;
            if current.completed_at.is_some() == completed {
                return Ok(((None, None), false));
            }
            if completed {
                let next = complete(tx, &current, now)?;
                let at = now.timestamp().as_millisecond();
                return Ok(((next, Some(Undo::completed(*id, at))), true));
            }
            let before = task::raw(tx, id)?.ok_or(TaskError::NotFound)?;
            let next_id = task::next_of(tx, id)?;
            let next_was_there = undo::next_is_there(tx, id)?;
            let removed = reopen(tx, &current, now)?;
            let after = task::raw(tx, id)?.ok_or(TaskError::NotFound)?;
            let undo = Undo::reopened(*id, &before, &after, next_id, next_was_there, removed);
            Ok(((None, undo), true))
        })
    }

    /// Puts a task in a column of the board, in one change. Into `Todo` or `Doing` it sets
    /// the progress, and a completed task is reopened first, as `set_task_completed` does and
    /// keeping its steps as they are. Into `Done` it completes, as `set_task_completed` does
    /// (so one that repeats gets its next one, which is returned). Putting it where it
    /// already is is not a change. Reopening from the checkbox leaves the progress the task
    /// had when it was completed.
    ///
    /// Also how to take it back, if anything changed.
    pub fn move_task_to(
        &mut self,
        id: &TaskId,
        column: Column,
        now: &Zoned,
    ) -> Result<(Option<Task>, Option<Undo>), TaskError> {
        self.try_apply(|tx| {
            let current = task::find(tx, id)?.ok_or(TaskError::NotFound)?;
            let done = current.completed_at.is_some();
            let wanted = match column {
                Column::Done => None,
                Column::Todo => Some(Progress::Todo),
                Column::Doing => Some(Progress::Doing),
            };
            let Some(wanted) = wanted else {
                if done {
                    return Ok(((None, None), false));
                }
                let next = complete(tx, &current, now)?;
                let at = now.timestamp().as_millisecond();
                return Ok(((next, Some(Undo::completed(*id, at))), true));
            };
            let before = task::raw(tx, id)?.ok_or(TaskError::NotFound)?;
            // An unknown saved value reads as `Todo`, and moving to `Todo` leaves it alone.
            let same = current.progress == wanted;
            if !done && same {
                return Ok(((None, None), false));
            }
            if !done {
                task::write_progress(tx, id, wanted.as_str())?;
                let undo = Undo::progressed(*id, before.progress, wanted.as_str().into());
                return Ok(((None, Some(undo)), true));
            }
            let next_id = task::next_of(tx, id)?;
            let next_was_there = undo::next_is_there(tx, id)?;
            let removed = reopen(tx, &current, now)?;
            if !same {
                task::write_progress(tx, id, wanted.as_str())?;
            }
            let after = task::raw(tx, id)?.ok_or(TaskError::NotFound)?;
            let undo = Undo::reopened(*id, &before, &after, next_id, next_was_there, removed);
            Ok(((None, undo), true))
        })
    }

    /// Makes the task repeat, or stop with `None`. A task without a date gets the first one
    /// of the series from `today` in the same change; one with a date keeps it. Saving the
    /// rule it already has is not a change. A rule that cannot be saved and read back is
    /// `InvalidRecurrence`.
    pub fn set_task_recurrence(
        &mut self,
        id: &TaskId,
        recurrence: Option<Recurrence>,
        today: Date,
    ) -> Result<Task, TaskError> {
        if recurrence.as_ref().is_some_and(|r| !r.is_valid()) {
            return Err(TaskError::InvalidRecurrence);
        }
        self.try_apply(|tx| {
            let current = task::find(tx, id)?.ok_or(TaskError::NotFound)?;
            if current.recurrence == recurrence {
                return Ok((current, false));
            }
            let mut new = current.clone();
            if let Some(rule) = &recurrence
                && new.due.is_none()
            {
                new.due = Some(Due {
                    date: rule.first(today),
                    time: None,
                });
                task::write_detail(tx, &new)?;
            }
            task::write_recurrence(tx, id, recurrence.as_ref())?;
            new.recurrence = recurrence;
            Ok((new, true))
        })
    }

    /// One change; saving what is already there is not a change. Empty title: `EmptyTitle`.
    pub fn update_task(&mut self, id: &TaskId, change: TaskChange) -> Result<Task, TaskError> {
        let change = match change {
            TaskChange::Title(title) => match title.trim() {
                "" => return Err(TaskError::EmptyTitle),
                title => TaskChange::Title(title.to_string()),
            },
            other => other,
        };
        let mut saved = None;
        self.apply(|tx| {
            let Some(current) = task::find(tx, id)? else {
                return Ok(false);
            };
            let new = changed(&current, change.clone());
            let differs = new != current;
            if differs {
                task::write_detail(tx, &new)?;
                // A rule that cannot be read is another version's data: it stays.
                if matches!(change, TaskChange::Due(None)) && current.recurrence.is_some() {
                    task::write_recurrence(tx, id, None)?;
                }
            }
            saved = Some(new);
            Ok(differs)
        })?;
        saved.ok_or(TaskError::NotFound)
    }

    /// Sets urgent and important together, in one change, and gives how to take it back. The
    /// same marks are not a change and give no undo.
    pub fn set_task_marks(
        &mut self,
        id: &TaskId,
        urgent: bool,
        important: bool,
    ) -> Result<(Task, Option<Undo>), TaskError> {
        self.try_apply(|tx| {
            let current = task::find(tx, id)?.ok_or(TaskError::NotFound)?;
            let before = (current.urgent, current.important);
            if before == (urgent, important) {
                return Ok(((current, None), false));
            }
            task::write_marks(tx, id, urgent, important)?;
            let new = Task {
                urgent,
                important,
                ..current
            };
            let undo = Undo::marked(*id, before, (urgent, important));
            Ok(((new, undo), true))
        })
    }

    /// Moves the due date of these tasks to `date`, keeping each one's time, and returns them
    /// as they are now. One change for all; the same date is not a change. Also how to take
    /// it back, if any task moved.
    pub fn reschedule(
        &mut self,
        ids: &[TaskId],
        date: Date,
    ) -> Result<(Vec<Task>, Option<Undo>), TaskError> {
        let mut saved = None;
        let mut moved = Vec::new();
        self.apply(|tx| {
            let all = task::list(tx)?;
            let mut tasks = Vec::with_capacity(ids.len());
            for id in ids {
                match all.iter().find(|task| task.id == *id) {
                    Some(current) => tasks.push(current.clone()),
                    None => return Ok(false),
                }
            }
            let mut differs = false;
            for current in &mut tasks {
                let time = current.due.and_then(|due| due.time);
                let new = changed(current, TaskChange::Due(Some(Due { date, time })));
                if new != *current {
                    let before = task::raw(tx, &new.id)?.map(|raw| raw.due);
                    task::write_detail(tx, &new)?;
                    let after = task::raw(tx, &new.id)?.map(|raw| raw.due);
                    if let (Some(before), Some(after)) = (before, after) {
                        moved.push((new.id, before, after));
                    }
                    *current = new;
                    differs = true;
                }
            }
            saved = Some(tasks);
            Ok(differs)
        })?;
        let tasks = saved.ok_or(TaskError::NotFound)?;
        Ok((tasks, Undo::rescheduled(moved)))
    }

    /// Takes the task to a day, keeping its time and its rule, or to no date at all: that
    /// drops the time too, and a task that repeats refuses (`RepeatsNeedADate`). One change,
    /// and how to take it back unless the task was already there.
    pub fn move_task_to_day(
        &mut self,
        id: &TaskId,
        day: Option<Date>,
    ) -> Result<(Task, Option<Undo>), TaskError> {
        if let Some(day) = day {
            let (mut tasks, undo) = self.reschedule(&[*id], day)?;
            return tasks
                .pop()
                .map(|task| (task, undo))
                .ok_or(TaskError::NotFound);
        }
        self.try_apply(|tx| {
            let current = task::find(tx, id)?.ok_or(TaskError::NotFound)?;
            let before = task::raw(tx, id)?.ok_or(TaskError::NotFound)?;
            // A rule that cannot be read is still a rule.
            if current.recurrence.is_some() || before.rule.0.is_some() {
                return Err(TaskError::RepeatsNeedADate);
            }
            if current.due.is_none() {
                return Ok(((current, None), false));
            }
            let new = changed(&current, TaskChange::Due(None));
            task::write_detail(tx, &new)?;
            let after = task::raw(tx, id)?.ok_or(TaskError::NotFound)?;
            let undo = Undo::rescheduled(vec![(*id, before.due, after.due)]);
            Ok(((new, undo), true))
        })
    }

    /// Sets `deleted_at` on the task and its steps; none of them appears in `tasks` again.
    /// Gives how to take it back.
    pub fn delete_task(&mut self, id: &TaskId) -> Result<Undo, TaskError> {
        self.try_apply(|tx| {
            let gone = undo::delete_recorded(tx, id)?.ok_or(TaskError::NotFound)?;
            Ok((Undo::deleted(gone), true))
        })
    }

    /// Takes an action back, in one change. It only puts back what the action changed and is
    /// still as the action left it: what was changed again since stays, and if nothing can
    /// be put back it is `TooLate` and nothing changes or counts. `now` is the day and the
    /// time zone the series count from, as in `set_task_completed`.
    pub fn undo(&mut self, undo: Undo, now: &Zoned) -> Result<Undone, TaskError> {
        self.try_apply(|tx| {
            Ok(match undo::run(tx, &undo, now)? {
                Some(tasks) => (Undone::Done(tasks), true),
                None => (Undone::TooLate, false),
            })
        })
    }

    /// Every task and group that is not deleted, read at once, for a file. It is not a
    /// change: nothing is written or counted. Moments are given in the zone of `now`.
    pub fn export_tasks(
        &self,
        workspace: &Workspace,
        now: &Zoned,
    ) -> Result<TasksExport, DatabaseError> {
        Ok(crate::storage::export::read(&self.conn, workspace, now)?)
    }
}

/// Marks `current` completed and, if it repeats, creates the next one.
fn complete(
    tx: &rusqlite::Transaction,
    current: &Task,
    now: &Zoned,
) -> rusqlite::Result<Option<Task>> {
    task::write_completed(tx, &current.id, Some(now.timestamp().as_millisecond()))?;
    let Some(rule) = &current.recurrence else {
        return Ok(None);
    };
    let done = now.date();
    let due = current.due.map_or(done, |due| due.date);
    let date = rule.next(due, done);
    // Counting from the completion, finishing early still gives a date before the old one.
    if date <= done || (rule.from == recurrence::From::Due && date <= due) {
        // The end of the calendar: there is no later date to repeat on.
        return Ok(None);
    }
    let mut next = task::insert(tx, &current.title, current.group)?;
    next.note = current.note.clone();
    next.urgent = current.urgent;
    next.important = current.important;
    next.due = Some(Due {
        date,
        time: current.due.and_then(|due| due.time),
    });
    next.recurrence = current.recurrence.clone();
    task::write_detail(tx, &next)?;
    task::write_recurrence(tx, &next.id, next.recurrence.as_ref())?;
    for step in &current.subtasks {
        next.subtasks
            .push(subtask::insert(tx, &next.id, &step.title)?);
    }
    // Where the completed one is, so that the pending ones keep their order.
    let mut order = task::in_group(tx, current.group)?;
    order.retain(|placed| placed.id != next.id);
    let at = order.iter().position(|placed| placed.id == current.id);
    order.insert(
        at.unwrap_or(order.len()),
        task::Placed {
            id: next.id,
            pending: true,
        },
    );
    task::place(tx, &order, current.group)?;
    task::write_next(tx, &current.id, Some(&next.id))?;
    Ok(Some(task::find(tx, &next.id)?.unwrap_or(next)))
}

/// Reopens `current`: its next task is removed if it is as it was created, and otherwise
/// both stay and `current` stops repeating. Gives the next task that was removed.
pub(in crate::storage) fn reopen(
    tx: &rusqlite::Transaction,
    current: &Task,
    now: &Zoned,
) -> rusqlite::Result<Option<Gone>> {
    task::write_completed(tx, &current.id, None)?;
    let Some(next_id) = task::next_of(tx, &current.id)? else {
        return Ok(None);
    };
    let intact = match task::find(tx, &next_id)? {
        Some(next) => is_untouched(&next, current, now),
        None => false,
    };
    let mut removed = None;
    if intact {
        removed = undo::delete_recorded(tx, &next_id)?;
    } else {
        task::write_recurrence(tx, &current.id, None)?;
    }
    task::write_next(tx, &current.id, None)?;
    Ok(removed)
}

/// Whether `next` is what completing `done` would have created: the same data, all steps
/// pending, and nothing done to it. Its place in the order does not count.
fn is_untouched(next: &Task, done: &Task, now: &Zoned) -> bool {
    let Some(rule) = &done.recurrence else {
        return false;
    };
    let Some(completed_day) = done.completed_at.and_then(|at| day_of(at, now.time_zone())) else {
        return false;
    };
    let due = done.due.map_or(completed_day, |due| due.date);
    let expected = Due {
        date: rule.next(due, completed_day),
        time: done.due.and_then(|due| due.time),
    };
    next.completed_at.is_none()
        && next.title == done.title
        && next.note == done.note
        && next.group == done.group
        && next.urgent == done.urgent
        && next.important == done.important
        && next.due == Some(expected)
        && next.recurrence == done.recurrence
        && next.subtasks.len() == done.subtasks.len()
        && next
            .subtasks
            .iter()
            .zip(&done.subtasks)
            .all(|(a, b)| a.completed_at.is_none() && a.title == b.title)
}
