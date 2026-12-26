// SPDX-License-Identifier: GPL-3.0-or-later

//! Tasks and the queries behind them. The methods that run these are on `Database`, the only
//! one that can reach the connection.

use std::fmt;

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use uuid::Uuid;

use crate::database::{now_millis, uuid_column};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TaskId(Uuid);

impl fmt::Display for TaskId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub id: TaskId,
    pub title: String,
    pub created_at: i64,
    pub completed_at: Option<i64>,
}

#[derive(Debug)]
pub enum TaskError {
    EmptyTitle,
    /// There is no such task, or it was deleted.
    NotFound,
    Sqlite(rusqlite::Error),
}

impl fmt::Display for TaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyTitle => write!(f, "the task has no title"),
            Self::NotFound => write!(f, "the task does not exist"),
            Self::Sqlite(e) => write!(f, "database error: {e}"),
        }
    }
}

impl std::error::Error for TaskError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Sqlite(e) => Some(e),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for TaskError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Sqlite(e)
    }
}

/// A new pending task with `title` as given: the caller has already checked it.
pub(crate) fn insert(tx: &Transaction, title: &str) -> rusqlite::Result<Task> {
    let task = Task {
        id: TaskId(Uuid::now_v7()),
        title: title.to_string(),
        created_at: now_millis(),
        completed_at: None,
    };
    tx.execute(
        "INSERT INTO task (id, title, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
        params![task.id.to_string(), task.title, task.created_at],
    )?;
    Ok(task)
}

pub(crate) fn list(conn: &Connection) -> rusqlite::Result<Vec<Task>> {
    let mut stmt = conn.prepare(
        "SELECT id, title, created_at, completed_at FROM task WHERE deleted_at IS NULL
         ORDER BY completed_at IS NOT NULL, created_at, id",
    )?;
    let tasks = stmt.query_map([], |r| {
        Ok(Task {
            id: TaskId(uuid_column(&r.get::<_, String>(0)?)?),
            title: r.get(1)?,
            created_at: r.get(2)?,
            completed_at: r.get(3)?,
        })
    })?;
    tasks.collect()
}

/// Whether the task is completed; `None` if it does not exist.
pub(crate) fn is_completed(conn: &Connection, id: &TaskId) -> rusqlite::Result<Option<bool>> {
    conn.query_row(
        "SELECT completed_at IS NOT NULL FROM task WHERE id = ?1 AND deleted_at IS NULL",
        [id.to_string()],
        |r| r.get(0),
    )
    .optional()
}

pub(crate) fn write_completed(
    tx: &Transaction,
    id: &TaskId,
    completed: bool,
) -> rusqlite::Result<()> {
    let now = now_millis();
    tx.execute(
        "UPDATE task SET completed_at = ?2, updated_at = ?3 WHERE id = ?1",
        params![id.to_string(), completed.then_some(now), now],
    )?;
    Ok(())
}
