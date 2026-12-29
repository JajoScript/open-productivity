// SPDX-License-Identifier: GPL-3.0-or-later

//! The queries that put back what an action changed. An [`Undo`] says what to put back, and
//! `Database::undo` runs it here.

use jiff::ZonedDateTime as Zoned;
use rusqlite::{Transaction, params};

use crate::domain::task::TaskId;
use crate::domain::undo::{Action, Gone, GoneStep, Undo, index_in, neighbours};
use crate::storage::database::{now_millis, reopen};
use crate::storage::group;
use crate::storage::subtask;
use crate::storage::task;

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
            if raw.completed_at.is_some()
                || raw.due != r.due
                || raw.rule != r.rule.1
                || (r.progress.0 != r.progress.1 && raw.progress != r.progress.1)
            {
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
            if r.progress.0 != r.progress.1 {
                task::write_progress(tx, &r.id, &r.progress.0)?;
            }
            task::write_next(tx, &r.id, r.next_id.as_ref())?;
            clear_dangling_next(tx, &r.id, r.next_was_there)?;
            Ok(Some(done))
        }
        Action::Progress { id, before, after } => {
            let Some(raw) = task::raw(tx, id)? else {
                return Ok(None);
            };
            if raw.completed_at.is_some() || raw.progress != *after {
                return Ok(None);
            }
            task::write_progress(tx, id, before)?;
            Ok(Some(vec![*id]))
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
        Action::Marked(marked) => {
            let Some(current) = task::find(tx, &marked.id)? else {
                return Ok(None);
            };
            // Each mark goes back only if the action changed it and it is still as left.
            let back = |now: bool, before: bool, after: bool| {
                if before != after && now == after {
                    before
                } else {
                    now
                }
            };
            let urgent = back(current.urgent, marked.before.0, marked.after.0);
            let important = back(current.important, marked.before.1, marked.after.1);
            if (urgent, important) == (current.urgent, current.important) {
                return Ok(None);
            }
            task::write_marks(tx, &marked.id, urgent, important)?;
            Ok(Some(vec![marked.id]))
        }
        Action::StepDeleted(gone) => Ok(restore_step(tx, gone)?.then(|| vec![gone.parent])),
    }
}
