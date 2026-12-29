// SPDX-License-Identifier: GPL-3.0-or-later

//! What it takes to take back an action. An [`Undo`] keeps the values from before and, where
//! they have to be compared, those the action left, only of what the action changed. It lives
//! in memory: nothing of it is saved. `Database::undo` runs it.

use jiff::ZonedDateTime as Zoned;
use rusqlite::{Transaction, params};

use crate::domain::group::GroupId;
use crate::domain::task::{Raw, RawDue, RawRule, TaskId};
use crate::storage::database::{now_millis, reopen};
use crate::storage::group;
use crate::storage::subtask;
use crate::storage::task;

/// How to take back one action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undo(Action);

#[derive(Debug, Clone, PartialEq, Eq)]
enum Action {
    Completed { id: TaskId, completed_at: i64 },
    Reopened(Reopened),
    Deleted(Gone),
    Rescheduled(Vec<Moved>),
    StepDeleted(GoneStep),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Reopened {
    id: TaskId,
    completed_at: i64,
    next_id: Option<TaskId>,
    /// Whether `next_id` pointed at a task that was there.
    next_was_there: bool,
    /// What the task had before, and what it has right after.
    rule: (RawRule, RawRule),
    due: RawDue,
    /// The next task that reopening removed.
    next: Option<Gone>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Moved {
    id: TaskId,
    before: RawDue,
    after: RawDue,
}

/// A task that an action deleted, and where it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Gone {
    id: TaskId,
    deleted_at: i64,
    group: Option<GroupId>,
    position: i64,
    /// Its neighbours among the tasks of its group at that moment.
    before: Option<TaskId>,
    after: Option<TaskId>,
    /// The steps that were deleted along with it, not the ones deleted earlier.
    steps: Vec<TaskId>,
    /// Whether the task it pointed at as its next one was there.
    next_was_there: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GoneStep {
    id: TaskId,
    parent: TaskId,
    deleted_at: i64,
    position: i64,
    before: Option<TaskId>,
    after: Option<TaskId>,
}

/// What `Database::undo` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Undone {
    /// The tasks it put back (for a step, its task).
    Done(Vec<TaskId>),
    /// What the action changed was changed again since: nothing was touched.
    TooLate,
}

impl Undo {
    pub(crate) fn completed(id: TaskId, completed_at: i64) -> Undo {
        Undo(Action::Completed { id, completed_at })
    }

    /// `before` and `after` are the task as it was and as reopening left it; `next` is the
    /// task that reopening removed, if it did.
    pub(crate) fn reopened(
        id: TaskId,
        before: &Raw,
        after: &Raw,
        next_id: Option<TaskId>,
        next_was_there: bool,
        next: Option<Gone>,
    ) -> Option<Undo> {
        Some(Undo(Action::Reopened(Reopened {
            id,
            completed_at: before.completed_at?,
            next_id,
            next_was_there,
            rule: (before.rule.clone(), after.rule.clone()),
            due: after.due.clone(),
            next,
        })))
    }

    pub(crate) fn deleted(gone: Gone) -> Undo {
        Undo(Action::Deleted(gone))
    }

    pub(crate) fn step_deleted(gone: GoneStep) -> Undo {
        Undo(Action::StepDeleted(gone))
    }

    /// `None` if nothing moved.
    pub(crate) fn rescheduled(moved: Vec<(TaskId, RawDue, RawDue)>) -> Option<Undo> {
        if moved.is_empty() {
            return None;
        }
        let moved = moved
            .into_iter()
            .map(|(id, before, after)| Moved { id, before, after })
            .collect();
        Some(Undo(Action::Rescheduled(moved)))
    }
}

/// Takes the task and its steps out of the lists, remembering where it was. `None` if there
/// is no such task.
pub(crate) fn delete_recorded(tx: &Transaction, id: &TaskId) -> rusqlite::Result<Option<Gone>> {
    let Some(current) = task::find(tx, id)? else {
        return Ok(None);
    };
    let order: Vec<TaskId> = task::in_group(tx, current.group)?
        .into_iter()
        .map(|placed| placed.id)
        .collect();
    let (before, after) = neighbours(&order, id);
    let steps = current.subtasks.iter().map(|step| step.id).collect();
    let next_was_there = next_is_there(tx, id)?;
    task::mark_deleted(tx, id)?;
    Ok(Some(Gone {
        id: *id,
        deleted_at: deleted_at(tx, id)?,
        group: current.group,
        position: current.position,
        before,
        after,
        steps,
        next_was_there,
    }))
}

/// Like `delete_recorded`, for a step. `None` if there is no such step.
pub(crate) fn delete_step_recorded(
    tx: &Transaction,
    id: &TaskId,
) -> rusqlite::Result<Option<GoneStep>> {
    let Some((parent, _)) = subtask::find(tx, id)? else {
        return Ok(None);
    };
    let order: Vec<TaskId> = subtask::of(tx, &parent)?.iter().map(|s| s.id).collect();
    let (before, after) = neighbours(&order, id);
    let position = tx.query_row(
        "SELECT position FROM task WHERE id = ?1",
        [id.to_string()],
        |r| r.get(0),
    )?;
    subtask::mark_deleted(tx, id)?;
    Ok(Some(GoneStep {
        id: *id,
        parent,
        deleted_at: deleted_at(tx, id)?,
        position,
        before,
        after,
    }))
}

fn deleted_at(tx: &Transaction, id: &TaskId) -> rusqlite::Result<i64> {
    tx.query_row(
        "SELECT deleted_at FROM task WHERE id = ?1",
        [id.to_string()],
        |r| r.get(0),
    )
}

fn neighbours(order: &[TaskId], id: &TaskId) -> (Option<TaskId>, Option<TaskId>) {
    let Some(at) = order.iter().position(|other| other == id) else {
        return (None, None);
    };
    (
        at.checked_sub(1).map(|i| order[i]),
        order.get(at + 1).copied(),
    )
}

/// Where among `order` (without the one that comes back) it goes: before the one that
/// followed it, else after the one that preceded it, else by the number it had.
fn index_in(
    order: &[TaskId],
    before: Option<TaskId>,
    after: Option<TaskId>,
    by_number: i64,
) -> usize {
    let find = |wanted: Option<TaskId>| wanted.and_then(|w| order.iter().position(|id| *id == w));
    find(after)
        .or_else(|| find(before).map(|i| i + 1))
        .unwrap_or_else(|| (by_number.max(0) as usize).min(order.len()))
}

/// Brings a deleted task and the steps deleted with it back, in its place. `false`, and
/// nothing to keep, if it is not deleted by that action any more.
fn restore(tx: &Transaction, gone: &Gone) -> rusqlite::Result<bool> {
    let now = now_millis();
    let rows = tx.execute(
        "UPDATE task SET deleted_at = NULL, updated_at = ?3
         WHERE id = ?1 AND parent_id IS NULL AND deleted_at = ?2",
        params![gone.id.to_string(), gone.deleted_at, now],
    )?;
    if rows == 0 {
        return Ok(false);
    }
    for step in &gone.steps {
        tx.execute(
            "UPDATE task SET deleted_at = NULL, updated_at = ?4
             WHERE id = ?1 AND parent_id = ?2 AND deleted_at = ?3",
            params![step.to_string(), gone.id.to_string(), gone.deleted_at, now],
        )?;
    }
    clear_dangling_next(tx, &gone.id, gone.next_was_there)?;

    let group_is_there = match gone.group {
        Some(wanted) => group::list(tx)?.iter().any(|g| g.id == wanted),
        None => true,
    };
    let (group, before, after) = if group_is_there {
        (gone.group, gone.before, gone.after)
    } else {
        (None, None, None)
    };
    let mut order: Vec<task::Placed> = task::in_group(tx, group)?;
    order.retain(|placed| placed.id != gone.id);
    let ids: Vec<TaskId> = order.iter().map(|placed| placed.id).collect();
    let at = if group_is_there {
        let by_number = tx.query_row(
            "SELECT count(*) FROM task
             WHERE group_id IS ?1 AND parent_id IS NULL AND deleted_at IS NULL
               AND id <> ?2 AND position < ?3",
            params![
                group.map(|g| g.to_string()),
                gone.id.to_string(),
                gone.position
            ],
            |r| r.get::<_, i64>(0),
        )?;
        index_in(&ids, before, after, by_number)
    } else {
        ids.len()
    };
    let pending = task::is_completed(tx, &gone.id)?.map(|done| !done);
    order.insert(
        at,
        task::Placed {
            id: gone.id,
            pending: pending.unwrap_or(true),
        },
    );
    task::place(tx, &order, group)?;
    Ok(true)
}

/// Whether the task that `id` points at as its next one is there.
pub(crate) fn next_is_there(tx: &Transaction, id: &TaskId) -> rusqlite::Result<bool> {
    match task::next_of(tx, id)? {
        Some(next) => Ok(task::find(tx, &next)?.is_some()),
        None => Ok(false),
    }
}

/// Putting a task back must not leave it pointing at a next one that went away since: if it
/// was already gone before the action, it stays as it was.
fn clear_dangling_next(tx: &Transaction, id: &TaskId, was_there: bool) -> rusqlite::Result<()> {
    if was_there && task::next_of(tx, id)?.is_some() && !next_is_there(tx, id)? {
        task::write_next(tx, id, None)?;
    }
    Ok(())
}

fn restore_step(tx: &Transaction, gone: &GoneStep) -> rusqlite::Result<bool> {
    if task::is_completed(tx, &gone.parent)?.is_none() {
        return Ok(false);
    }
    let rows = tx.execute(
        "UPDATE task SET deleted_at = NULL, updated_at = ?3
         WHERE id = ?1 AND parent_id = ?4 AND deleted_at = ?2",
        params![
            gone.id.to_string(),
            gone.deleted_at,
            now_millis(),
            gone.parent.to_string()
        ],
    )?;
    if rows == 0 {
        return Ok(false);
    }
    let mut ids: Vec<TaskId> = subtask::of(tx, &gone.parent)?
        .iter()
        .map(|step| step.id)
        .collect();
    ids.retain(|id| *id != gone.id);
    let by_number = tx.query_row(
        "SELECT count(*) FROM task
         WHERE parent_id = ?1 AND deleted_at IS NULL AND id <> ?2 AND position < ?3",
        params![gone.parent.to_string(), gone.id.to_string(), gone.position],
        |r| r.get::<_, i64>(0),
    )?;
    let at = index_in(&ids, gone.before, gone.after, by_number);
    ids.insert(at, gone.id);
    subtask::place(tx, &ids)?;
    Ok(true)
}

/// Takes the action back where what it left is still there. `None`: it was too late, and the
/// caller must not keep anything this wrote.
pub(crate) fn run(
    tx: &Transaction,
    undo: &Undo,
    now: &Zoned,
) -> rusqlite::Result<Option<Vec<TaskId>>> {
    match &undo.0 {
        Action::Completed { id, completed_at } => {
            let Some(current) = task::find(tx, id)? else {
                return Ok(None);
            };
            if current.completed_at != Some(*completed_at) {
                return Ok(None);
            }
            reopen(tx, &current, now)?;
            Ok(Some(vec![*id]))
        }
        Action::Reopened(r) => {
            let Some(raw) = task::raw(tx, &r.id)? else {
                return Ok(None);
            };
            if raw.completed_at.is_some() || raw.due != r.due || raw.rule != r.rule.1 {
                return Ok(None);
            }
            let mut done = vec![r.id];
            if let Some(next) = &r.next {
                if !restore(tx, next)? {
                    return Ok(None);
                }
                done.push(next.id);
            }
            task::write_completed(tx, &r.id, Some(r.completed_at))?;
            if r.rule.0 != r.rule.1 {
                task::write_raw_rule(tx, &r.id, &r.rule.0)?;
            }
            task::write_next(tx, &r.id, r.next_id.as_ref())?;
            clear_dangling_next(tx, &r.id, r.next_was_there)?;
            Ok(Some(done))
        }
        Action::Deleted(gone) => Ok(restore(tx, gone)?.then(|| vec![gone.id])),
        Action::Rescheduled(moves) => {
            let mut done = Vec::new();
            for moved in moves {
                let Some(raw) = task::raw(tx, &moved.id)? else {
                    continue;
                };
                if raw.due == moved.after {
                    task::write_raw_due(tx, &moved.id, &moved.before)?;
                    done.push(moved.id);
                }
            }
            Ok((!done.is_empty()).then_some(done))
        }
        Action::StepDeleted(gone) => Ok(restore_step(tx, gone)?.then(|| vec![gone.parent])),
    }
}
