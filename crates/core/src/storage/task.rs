// SPDX-License-Identifier: GPL-3.0-or-later

//! Tasks and the queries behind them. The methods that run these are on `Database`, the only
//! one that can reach the connection.

use std::fmt;
use std::str::FromStr;

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};
use uuid::Uuid;

use crate::domain::dates::{Date, Time};
use crate::domain::recurrence::Recurrence;
use crate::storage::database::{now_millis, uuid_column};
use crate::storage::group::GroupId;
use crate::storage::subtask::{self, Subtask};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TaskId(pub(crate) Uuid);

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
    /// `None`: in the inbox.
    pub group: Option<GroupId>,
    /// The manual order within its group or the inbox.
    pub position: i64,
    /// Its steps, in order.
    pub subtasks: Vec<Subtask>,
    /// `None` also when the rule that is saved cannot be read: it stays saved, untouched.
    pub recurrence: Option<Recurrence>,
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
    /// There is no such task or group, or it was deleted.
    NotFound,
    /// A rule that could not be saved and read back (see `Recurrence::is_valid`).
    InvalidRecurrence,
    Sqlite(rusqlite::Error),
}

impl fmt::Display for TaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyTitle => write!(f, "the task has no title"),
            Self::NotFound => write!(f, "the task or the group does not exist"),
            Self::InvalidRecurrence => write!(f, "the repetition is not valid"),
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

/// A new pending task at the end of `group`, with `title` and `group` as given: the caller
/// has already checked them.
pub(crate) fn insert(
    tx: &Transaction,
    title: &str,
    group: Option<GroupId>,
) -> rusqlite::Result<Task> {
    let position: i64 = tx.query_row(
        "SELECT COALESCE(MAX(position) + 1, 0) FROM task
         WHERE group_id IS ?1 AND parent_id IS NULL AND deleted_at IS NULL",
        [group.map(|g| g.to_string())],
        |r| r.get(0),
    )?;
    let task = Task {
        id: TaskId(Uuid::now_v7()),
        title: title.to_string(),
        created_at: now_millis(),
        completed_at: None,
        note: String::new(),
        due: None,
        urgent: false,
        important: false,
        group,
        position,
        subtasks: Vec::new(),
        recurrence: None,
    };
    tx.execute(
        "INSERT INTO task (id, title, created_at, updated_at, group_id, position)
         VALUES (?1, ?2, ?3, ?3, ?4, ?5)",
        params![
            task.id.to_string(),
            task.title,
            task.created_at,
            task.group.map(|g| g.to_string()),
            task.position
        ],
    )?;
    Ok(task)
}

const COLUMNS: &str = "id, title, created_at, completed_at, note, due_date, due_time, urgent, \
     important, group_id, position, repeat_rule, repeat_from";

pub(crate) fn list(conn: &Connection) -> rusqlite::Result<Vec<Task>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM task WHERE parent_id IS NULL AND deleted_at IS NULL
         ORDER BY completed_at IS NOT NULL, created_at, id"
    ))?;
    let mut tasks = stmt
        .query_map([], from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut subtasks = subtask::all(conn)?;
    for task in &mut tasks {
        task.subtasks = subtasks.remove(&task.id).unwrap_or_default();
    }
    Ok(tasks)
}

/// `None` if the task does not exist or was deleted.
pub(crate) fn find(conn: &Connection, id: &TaskId) -> rusqlite::Result<Option<Task>> {
    let mut task = conn
        .query_row(
            &format!(
                "SELECT {COLUMNS} FROM task
                 WHERE id = ?1 AND parent_id IS NULL AND deleted_at IS NULL"
            ),
            [id.to_string()],
            from_row,
        )
        .optional()?;
    if let Some(task) = &mut task {
        task.subtasks = subtask::of(conn, id)?;
    }
    Ok(task)
}

/// The task without its steps, which are read apart.
fn from_row(r: &Row) -> rusqlite::Result<Task> {
    let date: Option<Date> = due_column(r, 5)?;
    let time = due_column(r, 6)?;
    let group: Option<String> = r.get(9)?;
    Ok(Task {
        id: TaskId(uuid_column(&r.get::<_, String>(0)?)?),
        title: r.get(1)?,
        created_at: r.get(2)?,
        completed_at: r.get(3)?,
        note: r.get(4)?,
        due: date.map(|date| Due { date, time }),
        urgent: r.get(7)?,
        important: r.get(8)?,
        group: group.map(|id| uuid_column(&id)).transpose()?.map(GroupId),
        position: r.get(10)?,
        subtasks: Vec::new(),
        recurrence: match (
            r.get::<_, Option<String>>(11)?,
            r.get::<_, Option<String>>(12)?,
        ) {
            (Some(rule), Some(from)) => Recurrence::from_text(&rule, &from),
            _ => None,
        },
    })
}

/// A date or a time. One that cannot be read, as only an altered copy would have, is taken
/// as none: the rest of the list has to be shown.
fn due_column<T: FromStr>(r: &Row, index: usize) -> rusqlite::Result<Option<T>> {
    let text: Option<String> = r.get(index)?;
    Ok(text.and_then(|text| text.parse().ok()))
}

/// `task` with `change` made to it, as it will be read back.
pub(crate) fn changed(task: &Task, change: TaskChange) -> Task {
    let mut task = task.clone();
    match change {
        TaskChange::Title(title) => task.title = title,
        TaskChange::Note(note) => task.note = note,
        TaskChange::Due(due) => {
            if due.is_none() {
                task.recurrence = None;
            }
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
         important = ?7, updated_at = ?8 WHERE id = ?1 AND parent_id IS NULL",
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

/// Marks the task and its steps as deleted, at the same moment; `false` if there was no
/// task to mark. Steps deleted before keep their own moment.
pub(crate) fn mark_deleted(tx: &Transaction, id: &TaskId) -> rusqlite::Result<bool> {
    let now = now_millis();
    let rows = tx.execute(
        "UPDATE task SET deleted_at = ?2, updated_at = ?2
         WHERE id = ?1 AND parent_id IS NULL AND deleted_at IS NULL",
        params![id.to_string(), now],
    )?;
    if rows == 0 {
        return Ok(false);
    }
    tx.execute(
        "UPDATE task SET deleted_at = ?2, updated_at = ?2
         WHERE parent_id = ?1 AND deleted_at IS NULL",
        params![id.to_string(), now],
    )?;
    Ok(true)
}

/// Whether the task is completed; `None` if it does not exist.
pub(crate) fn is_completed(conn: &Connection, id: &TaskId) -> rusqlite::Result<Option<bool>> {
    conn.query_row(
        "SELECT completed_at IS NOT NULL FROM task
         WHERE id = ?1 AND parent_id IS NULL AND deleted_at IS NULL",
        [id.to_string()],
        |r| r.get(0),
    )
    .optional()
}

/// `at`: when it was completed, in milliseconds; `None` reopens it.
pub(crate) fn write_completed(
    tx: &Transaction,
    id: &TaskId,
    at: Option<i64>,
) -> rusqlite::Result<()> {
    tx.execute(
        "UPDATE task SET completed_at = ?2, updated_at = ?3 WHERE id = ?1 AND parent_id IS NULL",
        params![id.to_string(), at, now_millis()],
    )?;
    Ok(())
}

/// Saves the rule, or removes it (and where it counts from) with `None`.
pub(crate) fn write_recurrence(
    tx: &Transaction,
    id: &TaskId,
    recurrence: Option<&Recurrence>,
) -> rusqlite::Result<()> {
    tx.execute(
        "UPDATE task SET repeat_rule = ?2, repeat_from = ?3, updated_at = ?4
         WHERE id = ?1 AND parent_id IS NULL",
        params![
            id.to_string(),
            recurrence.map(Recurrence::rule_text),
            recurrence.map(|r| r.from.as_str()),
            now_millis()
        ],
    )?;
    Ok(())
}

/// The task that was created when this one was completed, if any.
pub(crate) fn next_of(conn: &Connection, id: &TaskId) -> rusqlite::Result<Option<TaskId>> {
    let next: Option<String> = conn.query_row(
        "SELECT next_id FROM task WHERE id = ?1 AND parent_id IS NULL",
        [id.to_string()],
        |r| r.get(0),
    )?;
    next.map(|next| Ok(TaskId(uuid_column(&next)?))).transpose()
}

pub(crate) fn write_next(
    tx: &Transaction,
    id: &TaskId,
    next: Option<&TaskId>,
) -> rusqlite::Result<()> {
    tx.execute(
        "UPDATE task SET next_id = ?2, updated_at = ?3 WHERE id = ?1 AND parent_id IS NULL",
        params![id.to_string(), next.map(TaskId::to_string), now_millis()],
    )?;
    Ok(())
}

/// The date and the time of a task as they are saved, readable or not.
pub(crate) type RawDue = (Option<String>, Option<String>);
/// The rule and where it counts from as they are saved, readable or not.
pub(crate) type RawRule = (Option<String>, Option<String>);

/// What an undo compares and puts back of a task, as saved.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Raw {
    pub completed_at: Option<i64>,
    pub due: RawDue,
    pub rule: RawRule,
}

/// `None` if the task does not exist or was deleted.
pub(crate) fn raw(conn: &Connection, id: &TaskId) -> rusqlite::Result<Option<Raw>> {
    conn.query_row(
        "SELECT completed_at, due_date, due_time, repeat_rule, repeat_from FROM task
         WHERE id = ?1 AND parent_id IS NULL AND deleted_at IS NULL",
        [id.to_string()],
        |r| {
            Ok(Raw {
                completed_at: r.get(0)?,
                due: (r.get(1)?, r.get(2)?),
                rule: (r.get(3)?, r.get(4)?),
            })
        },
    )
    .optional()
}

pub(crate) fn write_raw_due(tx: &Transaction, id: &TaskId, due: &RawDue) -> rusqlite::Result<()> {
    tx.execute(
        "UPDATE task SET due_date = ?2, due_time = ?3, updated_at = ?4
         WHERE id = ?1 AND parent_id IS NULL",
        params![id.to_string(), due.0, due.1, now_millis()],
    )?;
    Ok(())
}

pub(crate) fn write_raw_rule(
    tx: &Transaction,
    id: &TaskId,
    rule: &RawRule,
) -> rusqlite::Result<()> {
    tx.execute(
        "UPDATE task SET repeat_rule = ?2, repeat_from = ?3, updated_at = ?4
         WHERE id = ?1 AND parent_id IS NULL",
        params![id.to_string(), rule.0, rule.1, now_millis()],
    )?;
    Ok(())
}

/// A task as far as the manual order is concerned.
pub(crate) struct Placed {
    pub id: TaskId,
    pub pending: bool,
}

/// Takes the deleted tasks out of `group`, so that none points at a group that is gone.
/// Nothing else of them changes.
pub(crate) fn release_deleted(tx: &Transaction, group: GroupId) -> rusqlite::Result<()> {
    tx.execute(
        "UPDATE task SET group_id = NULL
         WHERE group_id = ?1 AND parent_id IS NULL AND deleted_at IS NOT NULL",
        [group.to_string()],
    )?;
    Ok(())
}

/// The tasks of a group (or the inbox) that are not deleted, completed ones included, in
/// manual order.
pub(crate) fn in_group(conn: &Connection, group: Option<GroupId>) -> rusqlite::Result<Vec<Placed>> {
    let mut stmt = conn.prepare(
        "SELECT id, completed_at IS NULL FROM task
         WHERE group_id IS ?1 AND parent_id IS NULL AND deleted_at IS NULL
         ORDER BY position, created_at, id",
    )?;
    let tasks = stmt.query_map([group.map(|g| g.to_string())], |r| {
        Ok(Placed {
            id: TaskId(uuid_column(&r.get::<_, String>(0)?)?),
            pending: r.get(1)?,
        })
    })?;
    tasks.collect()
}

/// Puts `tasks`, in this order, in `group`; only the ones that move are written.
pub(crate) fn place(
    tx: &Transaction,
    tasks: &[Placed],
    group: Option<GroupId>,
) -> rusqlite::Result<()> {
    let mut stmt = tx.prepare(
        "UPDATE task SET group_id = ?2, position = ?3, updated_at = ?4
         WHERE id = ?1 AND parent_id IS NULL AND (group_id IS NOT ?2 OR position <> ?3)",
    )?;
    let group = group.map(|g| g.to_string());
    let now = now_millis();
    for (position, task) in tasks.iter().enumerate() {
        stmt.execute(params![task.id.to_string(), group, position as i64, now])?;
    }
    Ok(())
}
