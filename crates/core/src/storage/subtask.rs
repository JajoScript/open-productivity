// SPDX-License-Identifier: GPL-3.0-or-later

//! The steps of a task and the queries behind them. A step is a row of `task` with a
//! `parent_id`: it has no group, and its position is among the steps of the same task. The
//! methods that run these are on `Database`, the only one that can reach the connection.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};
use uuid::Uuid;

use crate::storage::database::{now_millis, uuid_column};
use crate::storage::task::TaskId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subtask {
    pub id: TaskId,
    pub title: String,
    pub completed_at: Option<i64>,
}

/// The steps that are not deleted of every task that has any, each in order.
pub(crate) fn all(conn: &Connection) -> rusqlite::Result<HashMap<TaskId, Vec<Subtask>>> {
    let mut stmt = conn.prepare(
        "SELECT id, title, completed_at, parent_id FROM task
         WHERE parent_id IS NOT NULL AND deleted_at IS NULL
         ORDER BY position, created_at, id",
    )?;
    let rows = stmt.query_map([], |r| Ok((id_column(r, 3)?, from_row(r)?)))?;
    let mut all: HashMap<TaskId, Vec<Subtask>> = HashMap::new();
    for row in rows {
        let (parent, subtask) = row?;
        all.entry(parent).or_default().push(subtask);
    }
    Ok(all)
}

/// The steps of `parent` that are not deleted, in order.
pub(crate) fn of(conn: &Connection, parent: &TaskId) -> rusqlite::Result<Vec<Subtask>> {
    let mut stmt = conn.prepare(
        "SELECT id, title, completed_at FROM task
         WHERE parent_id = ?1 AND deleted_at IS NULL
         ORDER BY position, created_at, id",
    )?;
    let subtasks = stmt.query_map([parent.to_string()], from_row)?;
    subtasks.collect()
}

/// A step and the task it is of; `None` if there is no such step or it was deleted.
pub(crate) fn find(conn: &Connection, id: &TaskId) -> rusqlite::Result<Option<(TaskId, Subtask)>> {
    conn.query_row(
        "SELECT id, title, completed_at, parent_id FROM task
         WHERE id = ?1 AND parent_id IS NOT NULL AND deleted_at IS NULL",
        [id.to_string()],
        |r| Ok((id_column(r, 3)?, from_row(r)?)),
    )
    .optional()
}

fn id_column(r: &Row, index: usize) -> rusqlite::Result<TaskId> {
    Ok(TaskId(uuid_column(&r.get::<_, String>(index)?)?))
}

fn from_row(r: &Row) -> rusqlite::Result<Subtask> {
    Ok(Subtask {
        id: id_column(r, 0)?,
        title: r.get(1)?,
        completed_at: r.get(2)?,
    })
}

/// A new pending step at the end of those of `parent`, with `title` and `parent` as given:
/// the caller has already checked them.
pub(crate) fn insert(tx: &Transaction, parent: &TaskId, title: &str) -> rusqlite::Result<Subtask> {
    let position: i64 = tx.query_row(
        "SELECT COALESCE(MAX(position) + 1, 0) FROM task
         WHERE parent_id = ?1 AND deleted_at IS NULL",
        [parent.to_string()],
        |r| r.get(0),
    )?;
    let subtask = Subtask {
        id: TaskId(Uuid::now_v7()),
        title: title.to_string(),
        completed_at: None,
    };
    tx.execute(
        "INSERT INTO task (id, title, created_at, updated_at, parent_id, position)
         VALUES (?1, ?2, ?3, ?3, ?4, ?5)",
        params![
            subtask.id.to_string(),
            subtask.title,
            now_millis(),
            parent.to_string(),
            position
        ],
    )?;
    Ok(subtask)
}

pub(crate) fn write_title(tx: &Transaction, id: &TaskId, title: &str) -> rusqlite::Result<()> {
    tx.execute(
        "UPDATE task SET title = ?2, updated_at = ?3 WHERE id = ?1 AND parent_id IS NOT NULL",
        params![id.to_string(), title, now_millis()],
    )?;
    Ok(())
}

pub(crate) fn write_completed(
    tx: &Transaction,
    id: &TaskId,
    completed: bool,
) -> rusqlite::Result<()> {
    let now = now_millis();
    tx.execute(
        "UPDATE task SET completed_at = ?2, updated_at = ?3
         WHERE id = ?1 AND parent_id IS NOT NULL",
        params![id.to_string(), completed.then_some(now), now],
    )?;
    Ok(())
}

/// Numbers `ids`, the steps of one task, in this order; only the ones that move are written.
pub(crate) fn place(tx: &Transaction, ids: &[TaskId]) -> rusqlite::Result<()> {
    let mut stmt = tx.prepare(
        "UPDATE task SET position = ?2, updated_at = ?3
         WHERE id = ?1 AND parent_id IS NOT NULL AND position <> ?2",
    )?;
    let now = now_millis();
    for (position, id) in ids.iter().enumerate() {
        stmt.execute(params![id.to_string(), position as i64, now])?;
    }
    Ok(())
}

pub(crate) fn mark_deleted(tx: &Transaction, id: &TaskId) -> rusqlite::Result<()> {
    let now = now_millis();
    tx.execute(
        "UPDATE task SET deleted_at = ?2, updated_at = ?2
         WHERE id = ?1 AND parent_id IS NOT NULL",
        params![id.to_string(), now],
    )?;
    Ok(())
}
