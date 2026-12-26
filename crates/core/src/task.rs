// SPDX-License-Identifier: GPL-3.0-or-later

//! Tasks and the queries behind them. The methods that run these are on `Database`, the only
//! one that can reach the connection.

use std::fmt;
use std::str::FromStr;

use rusqlite::types::Type;
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};
use uuid::Uuid;

use crate::database::{now_millis, uuid_column};
use crate::dates::{Date, Time};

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
    pub note: String,
    pub due: Option<Due>,
    pub urgent: bool,
    pub important: bool,
}

/// Local, without a time zone. Times are kept to the minute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Due {
    pub date: Date,
    pub time: Option<Time>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskChange {
    /// Trimmed; an empty one is refused.
    Title(String),
    Note(String),
    /// `None` removes the date and the time.
    Due(Option<Due>),
    Urgent(bool),
    Important(bool),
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
        note: String::new(),
        due: None,
        urgent: false,
        important: false,
    };
    tx.execute(
        "INSERT INTO task (id, title, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
        params![task.id.to_string(), task.title, task.created_at],
    )?;
    Ok(task)
}

const COLUMNS: &str =
    "id, title, created_at, completed_at, note, due_date, due_time, urgent, important";

pub(crate) fn list(conn: &Connection) -> rusqlite::Result<Vec<Task>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM task WHERE deleted_at IS NULL
         ORDER BY completed_at IS NOT NULL, created_at, id"
    ))?;
    let tasks = stmt.query_map([], from_row)?;
    tasks.collect()
}

/// `None` if the task does not exist or was deleted.
pub(crate) fn find(conn: &Connection, id: &TaskId) -> rusqlite::Result<Option<Task>> {
    conn.query_row(
        &format!("SELECT {COLUMNS} FROM task WHERE id = ?1 AND deleted_at IS NULL"),
        [id.to_string()],
        from_row,
    )
    .optional()
}

fn from_row(r: &Row) -> rusqlite::Result<Task> {
    let date: Option<Date> = parsed_column(r, 5)?;
    let time = parsed_column(r, 6)?;
    Ok(Task {
        id: TaskId(uuid_column(&r.get::<_, String>(0)?)?),
        title: r.get(1)?,
        created_at: r.get(2)?,
        completed_at: r.get(3)?,
        note: r.get(4)?,
        due: date.map(|date| Due { date, time }),
        urgent: r.get(7)?,
        important: r.get(8)?,
    })
}

fn parsed_column<T>(r: &Row, index: usize) -> rusqlite::Result<Option<T>>
where
    T: FromStr,
    T::Err: std::error::Error + Send + Sync + 'static,
{
    r.get::<_, Option<String>>(index)?
        .map(|text| {
            text.parse().map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(index, Type::Text, Box::new(e))
            })
        })
        .transpose()
}

/// `task` with `change` made to it, as it will be read back.
pub(crate) fn changed(task: &Task, change: TaskChange) -> Task {
    let mut task = task.clone();
    match change {
        TaskChange::Title(title) => task.title = title,
        TaskChange::Note(note) => task.note = note,
        TaskChange::Due(due) => {
            task.due = due.map(|due| Due {
                time: due.time.map(|t| Time::constant(t.hour(), t.minute(), 0, 0)),
                ..due
            });
        }
        TaskChange::Urgent(urgent) => task.urgent = urgent,
        TaskChange::Important(important) => task.important = important,
    }
    task
}

/// Saves what a [`TaskChange`] can change.
pub(crate) fn write_detail(tx: &Transaction, task: &Task) -> rusqlite::Result<()> {
    let date = task.due.map(|due| due.date.to_string());
    let time = task
        .due
        .and_then(|due| due.time)
        .map(|t| format!("{:02}:{:02}", t.hour(), t.minute()));
    tx.execute(
        "UPDATE task SET title = ?2, note = ?3, due_date = ?4, due_time = ?5, urgent = ?6,
         important = ?7, updated_at = ?8 WHERE id = ?1",
        params![
            task.id.to_string(),
            task.title,
            task.note,
            date,
            time,
            task.urgent,
            task.important,
            now_millis()
        ],
    )?;
    Ok(())
}

/// Marks the task as deleted; `false` if there was none to mark.
pub(crate) fn mark_deleted(tx: &Transaction, id: &TaskId) -> rusqlite::Result<bool> {
    let now = now_millis();
    let rows = tx.execute(
        "UPDATE task SET deleted_at = ?2, updated_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id.to_string(), now],
    )?;
    Ok(rows > 0)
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
