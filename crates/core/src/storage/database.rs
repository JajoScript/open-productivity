// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use jiff::ZonedDateTime as Zoned;
use rusqlite::types::Type;
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use uuid::Uuid;

use crate::domain::dates::Date;
use crate::domain::recurrence::{self, Recurrence};
use crate::domain::subtask::Subtask;
use crate::domain::task::{Due, Task, TaskChange, TaskError, TaskId, changed};
use crate::domain::task_lists::day_of;
use crate::storage::export::TasksExport;
use crate::storage::group::{self, Group, GroupError, GroupId};
use crate::storage::subtask;
use crate::storage::task;
use crate::storage::undo::{self, Undo, Undone};
use crate::workspace::Device;
use crate::workspace::Workspace;

// What the tests in this folder reach through `super::*`.
#[cfg(test)]
use super::sync::{Arrival, ArrivalStatus, CopyProblemKind, Version, backup, publish};

#[cfg(test)]
mod fixes;
#[cfg(test)]
mod groups_tests;
#[cfg(test)]
mod quick_add_tests;
#[cfg(test)]
mod recurrence_tests;
#[cfg(test)]
mod scenarios;
#[cfg(test)]
mod subtasks_tests;
#[cfg(test)]
mod tasks_tests;
#[cfg(test)]
mod undo_tests;

/// Migration N is at index N-1 and sets `user_version` to N.
const MIGRATIONS: [&str; 7] = [
    include_str!("../../migrations/0001_setting.sql"),
    include_str!("../../migrations/0002_sync.sql"),
    include_str!("../../migrations/0003_task.sql"),
    include_str!("../../migrations/0004_task_detail.sql"),
    include_str!("../../migrations/0005_task_group.sql"),
    include_str!("../../migrations/0006_subtask.sql"),
    include_str!("../../migrations/0007_recurrence.sql"),
];
/// The first version that has the tables a copy needs to be compared.
const FIRST_SYNCABLE: u32 = 2;
pub(super) const DB_FILE: &str = "open-productivity.db";
pub(super) const APPLY_LOCK: &str = "apply.lock";
/// How long a change waits for another process that is loading a version.
const APPLY_WAIT: Duration = Duration::from_secs(5);
/// Counters are compared as numbers that other tools may read as floating point, and a
/// counter that reaches the largest integer could not be incremented. Nobody makes this many
/// changes: a copy with a counter outside 1 to this is not a copy of ours.
pub(crate) const MAX_COUNTER: i64 = 1 << 53;
/// The most characters of a computer's name that are shown.
const MAX_NAME_CHARS: usize = 100;

#[derive(Debug)]
pub enum DatabaseError {
    /// The database was written by a newer version; it is left untouched.
    NewerSchema {
        found: u32,
        supported: u32,
    },
    /// The database (or a copy about to be loaded) does not belong to this workspace.
    OtherWorkspace,
    /// The workspace folder is gone or is another workspace now.
    WorkspaceUnavailable,
    /// The local data changed (or the check was already used) since `check_arrival`:
    /// check again.
    StaleArrival,
    /// The index does not name a version that can be chosen.
    InvalidChoice,
    /// A copy that was reviewed no longer passes (or no longer matches what was shown).
    DamagedCopy(String),
    /// The database is not in WAL mode after loading a version.
    NotInWal,
    Sqlite(rusqlite::Error),
    Io(io::Error),
}

impl fmt::Display for DatabaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NewerSchema { found, supported } => write!(
                f,
                "database version {found} is newer than the supported version {supported}"
            ),
            Self::OtherWorkspace => write!(f, "the database belongs to another workspace"),
            Self::WorkspaceUnavailable => write!(f, "the workspace folder is not available"),
            Self::StaleArrival => write!(f, "the local data changed since the copies were checked"),
            Self::InvalidChoice => write!(f, "that version cannot be chosen"),
            Self::DamagedCopy(detail) => write!(f, "damaged copy: {detail}"),
            Self::NotInWal => write!(f, "the database is not in WAL mode"),
            Self::Sqlite(e) => write!(f, "database error: {e}"),
            Self::Io(e) => write!(f, "I/O error: {e}"),
        }
    }
}

impl std::error::Error for DatabaseError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Sqlite(e) => Some(e),
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for DatabaseError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Sqlite(e)
    }
}

impl From<io::Error> for DatabaseError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// What a database knows about who changed what: a counter per computer, and the last change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct State {
    pub workspace_id: Uuid,
    pub counters: BTreeMap<Uuid, i64>,
    pub names: BTreeMap<Uuid, String>,
    pub last_device: Uuid,
    pub changed_at: i64,
}

impl State {
    pub fn has_changes(&self) -> bool {
        !self.counters.is_empty()
    }

    /// Every counter here is at least the one in `other`.
    pub fn contains(&self, other: &State) -> bool {
        other
            .counters
            .iter()
            .all(|(id, n)| self.counters.get(id).copied().unwrap_or(0) >= *n)
    }
}

/// The workspace's database on this computer.
///
/// Every change goes through [`Database::apply`], which counts it for this computer in the
/// same transaction. The connection is private so nothing can change data without counting.
pub struct Database {
    pub(super) conn: Connection,
    pub(super) ws: Workspace,
    pub(super) device: Device,
    /// `<data_dir>/workspaces/<id>`: the database, backups and scratch space.
    pub(super) dir: PathBuf,
    /// The `check_arrival` whose result may still be used.
    pub(super) current_check: Option<u64>,
}

impl Database {
    /// Opens (creating if needed) `<data_dir>/workspaces/<id>/open-productivity.db` and migrates it.
    pub fn open(
        data_dir: &Path,
        ws: &Workspace,
        device: &Device,
    ) -> Result<Database, DatabaseError> {
        let dir = workspace_dir(data_dir, ws);
        fs::create_dir_all(&dir)?;
        let mut conn = Connection::open(dir.join(DB_FILE))?;
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.pragma_update(None, "trusted_schema", false)?;

        // Checked before any pragma that could write to the file.
        check_version(&conn)?;

        conn.pragma_update_and_check(None, "journal_mode", "WAL", |r| r.get::<_, String>(0))?;
        conn.pragma_update(None, "foreign_keys", true)?;
        migrate(&mut conn)?;
        ensure_state(&mut conn, ws, device)?;
        Ok(Database {
            conn,
            ws: ws.clone(),
            device: device.clone(),
            dir,
            current_check: None,
        })
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>, rusqlite::Error> {
        self.conn
            .query_row("SELECT value FROM setting WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()
    }

    /// Saving the value that is already there is not a change.
    pub fn set_setting(&mut self, key: &str, value: &str) -> Result<(), rusqlite::Error> {
        self.apply(|tx| {
            let current: Option<String> = tx
                .query_row("SELECT value FROM setting WHERE key = ?1", [key], |r| {
                    r.get(0)
                })
                .optional()?;
            if current.as_deref() == Some(value) {
                return Ok(false);
            }
            tx.execute(
                "INSERT INTO setting (key, value, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                params![key, value, now_millis()],
            )?;
            Ok(true)
        })
    }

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

    /// The groups that are not deleted, by parent (the top level first) and then position.
    pub fn groups(&self) -> Result<Vec<Group>, rusqlite::Error> {
        group::list(&self.conn)
    }

    /// Trims the name and puts the group after its siblings.
    pub fn add_group(&mut self, name: &str, parent: Option<GroupId>) -> Result<Group, GroupError> {
        let name = group_name(name)?;
        self.try_apply(|tx| {
            let groups = group::list(tx)?;
            if let Some(parent) = parent {
                let parent = find_group(&groups, parent)?;
                if parent.parent.is_some() {
                    return Err(GroupError::TooDeep);
                }
            }
            group::check_name(&groups, name, parent, None)?;
            Ok((group::insert(tx, &groups, name, parent)?, true))
        })
    }

    /// Saving the name it already has is not a change.
    pub fn rename_group(&mut self, id: GroupId, name: &str) -> Result<Group, GroupError> {
        let name = group_name(name)?;
        self.try_apply(|tx| {
            let groups = group::list(tx)?;
            let mut renamed = find_group(&groups, id)?.clone();
            if renamed.name == name {
                return Ok((renamed, false));
            }
            group::check_name(&groups, name, renamed.parent, Some(id))?;
            group::write_name(tx, id, name)?;
            renamed.name = name.to_string();
            Ok((renamed, true))
        })
    }

    /// Moves a group under `parent` (`None`: the top level), where it ends up at `index`
    /// among its new siblings, itself not counted; past the last one puts it at the end.
    /// Leaving it where it is is not a change.
    pub fn move_group(
        &mut self,
        id: GroupId,
        parent: Option<GroupId>,
        index: usize,
    ) -> Result<(), GroupError> {
        self.try_apply(|tx| {
            let groups = group::list(tx)?;
            let moved = find_group(&groups, id)?;
            let same = moved.parent == parent;
            if let Some(to) = parent {
                if to == id || find_group(&groups, to)?.parent.is_some() {
                    return Err(GroupError::TooDeep);
                }
                if groups.iter().any(|g| g.parent == Some(id)) {
                    return Err(GroupError::HasSubgroups);
                }
            }
            if !same {
                group::check_name(&groups, &moved.name, parent, Some(id))?;
            }
            let mut siblings = children(&groups, parent);
            let before = siblings.iter().position(|g| *g == id);
            siblings.retain(|g| *g != id);
            let index = index.min(siblings.len());
            if before == Some(index) {
                return Ok(((), false));
            }
            siblings.insert(index, id);
            group::place(tx, &siblings, parent)?;
            if !same {
                let mut left = children(&groups, moved.parent);
                left.retain(|g| *g != id);
                group::place(tx, &left, moved.parent)?;
            }
            Ok(((), true))
        })
    }

    /// Marks the group and its subgroups as deleted. No task is deleted: theirs go to the
    /// end of the inbox, the group's own first and then each subgroup's, in their order.
    pub fn delete_group(&mut self, id: GroupId) -> Result<(), GroupError> {
        self.try_apply(|tx| {
            let groups = group::list(tx)?;
            let parent = find_group(&groups, id)?.parent;
            let mut inbox = task::in_group(tx, None)?;
            for gone in std::iter::once(id).chain(children(&groups, Some(id))) {
                inbox.extend(task::in_group(tx, Some(gone))?);
                task::release_deleted(tx, gone)?;
                group::mark_deleted(tx, gone)?;
            }
            task::place(tx, &inbox, None)?;
            let mut left = children(&groups, parent);
            left.retain(|g| *g != id);
            group::place(tx, &left, parent)?;
            Ok(((), true))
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

    /// Sets `deleted_at` on the task and its steps; none of them appears in `tasks` again.
    /// Gives how to take it back.
    pub fn delete_task(&mut self, id: &TaskId) -> Result<Undo, TaskError> {
        self.try_apply(|tx| {
            let gone = undo::delete_recorded(tx, id)?.ok_or(TaskError::NotFound)?;
            Ok((Undo::deleted(gone), true))
        })
    }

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

    /// The only way to change data: runs `change` in a transaction and, if it returns `true`,
    /// counts one change for this computer before committing. `false` rolls back.
    ///
    /// Waits (up to a few seconds) for another process that is loading a version: what that
    /// replaces must not take a change that nobody checked.
    pub(crate) fn apply(
        &mut self,
        change: impl FnOnce(&rusqlite::Transaction) -> rusqlite::Result<bool>,
    ) -> Result<(), rusqlite::Error> {
        let busy = |detail: String| {
            rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY),
                Some(detail),
            )
        };
        let _lock = super::sync::lock::Lock::wait_up_to(&self.dir.join(APPLY_LOCK), APPLY_WAIT)
            .map_err(|e| busy(e.to_string()))?
            .ok_or_else(|| busy("another process is loading a version".into()))?;
        self.apply_locked(change)
    }

    /// `apply` for whoever already holds the apply lock.
    pub(super) fn apply_locked(
        &mut self,
        change: impl FnOnce(&rusqlite::Transaction) -> rusqlite::Result<bool>,
    ) -> Result<(), rusqlite::Error> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if change(&tx)? {
            record_change(&tx, &self.device)?;
            tx.commit()?;
        }
        Ok(())
    }

    /// `apply` for a change that can be refused: a refusal is rolled back and not counted.
    /// `change` returns its result and whether anything changed.
    fn try_apply<T, E: From<rusqlite::Error>>(
        &mut self,
        change: impl FnOnce(&rusqlite::Transaction) -> Result<(T, bool), E>,
    ) -> Result<T, E> {
        let mut outcome = None;
        self.apply(|tx| {
            Ok(match change(tx) {
                Ok((value, changed)) => {
                    outcome = Some(Ok(value));
                    changed
                }
                Err(e) => {
                    outcome = Some(Err(e));
                    false
                }
            })
        })?;
        outcome.expect("a change that succeeded ran")
    }

    pub(crate) fn state(&self) -> rusqlite::Result<State> {
        read_state(&self.conn)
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
pub(crate) fn reopen(
    tx: &rusqlite::Transaction,
    current: &Task,
    now: &Zoned,
) -> rusqlite::Result<Option<undo::Gone>> {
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

/// The name trimmed; an empty one is refused.
fn group_name(name: &str) -> Result<&str, GroupError> {
    match name.trim() {
        "" => Err(GroupError::EmptyName),
        name => Ok(name),
    }
}

fn find_group(groups: &[Group], id: GroupId) -> Result<&Group, GroupError> {
    groups
        .iter()
        .find(|g| g.id == id)
        .ok_or(GroupError::NotFound)
}

/// The groups right under `parent`, in order, as `group::list` gives them.
fn children(groups: &[Group], parent: Option<GroupId>) -> Vec<GroupId> {
    groups
        .iter()
        .filter(|g| g.parent == parent)
        .map(|g| g.id)
        .collect()
}

pub(super) fn workspace_dir(data_dir: &Path, ws: &Workspace) -> PathBuf {
    data_dir.join("workspaces").join(ws.id.to_string())
}

pub(crate) fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

pub(super) fn supported_version() -> u32 {
    MIGRATIONS.len() as u32
}

fn user_version(conn: &Connection) -> rusqlite::Result<u32> {
    conn.pragma_query_value(None, "user_version", |r| r.get(0))
}

pub(super) fn check_version(conn: &Connection) -> Result<u32, DatabaseError> {
    let found = user_version(conn)?;
    let supported = supported_version();
    if found > supported {
        return Err(DatabaseError::NewerSchema { found, supported });
    }
    Ok(found)
}

fn migrate(conn: &mut Connection) -> Result<(), DatabaseError> {
    let found = user_version(conn)?;
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(found as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", index as u32 + 1)?;
        tx.commit()?;
    }
    Ok(())
}

/// Fills the single `workspace_state` row. A database from before the counters that already
/// has data counts as one change of this computer, once: otherwise it would look empty and
/// be replaced without asking.
fn ensure_state(
    conn: &mut Connection,
    ws: &Workspace,
    device: &Device,
) -> Result<(), DatabaseError> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let saved: Option<String> = tx
        .query_row("SELECT workspace_id FROM workspace_state", [], |r| r.get(0))
        .optional()?;
    match saved {
        Some(id) if id == ws.id.to_string() => {}
        Some(_) => return Err(DatabaseError::OtherWorkspace),
        None => {
            tx.execute(
                "INSERT INTO workspace_state (one, workspace_id, last_device, last_changed_at)
                 VALUES (1, ?1, ?2, 0)",
                params![ws.id.to_string(), device.id.to_string()],
            )?;
            let rows: i64 = tx.query_row("SELECT count(*) FROM setting", [], |r| r.get(0))?;
            let counted: i64 = tx.query_row("SELECT count(*) FROM device", [], |r| r.get(0))?;
            if rows > 0 && counted == 0 {
                record_change(&tx, device)?;
            }
        }
    }
    tx.commit()?;
    Ok(())
}

pub(crate) fn record_change(conn: &Connection, device: &Device) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO device (id, name, counter) VALUES (?1, ?2, 1)
         ON CONFLICT(id) DO UPDATE SET name = excluded.name, counter = MIN(counter, ?3 - 1) + 1",
        params![device.id.to_string(), device.name, MAX_COUNTER],
    )?;
    conn.execute(
        "UPDATE workspace_state SET last_device = ?1, last_changed_at = ?2",
        params![device.id.to_string(), now_millis()],
    )?;
    Ok(())
}

/// Takes the highest counter of every computer across `states`. The caller then counts one
/// more change, so the result contains all of them.
pub(crate) fn merge_counters(conn: &Connection, states: &[&State]) -> rusqlite::Result<()> {
    let mut best: BTreeMap<Uuid, (i64, &str)> = BTreeMap::new();
    for state in states {
        for (id, counter) in &state.counters {
            let name = state.names.get(id).map_or("", String::as_str);
            if best.get(id).is_none_or(|(n, _)| counter > n) {
                best.insert(*id, (*counter, name));
            }
        }
    }
    for (id, (counter, name)) in best {
        conn.execute(
            "INSERT INTO device (id, name, counter) VALUES (?1, ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, counter = excluded.counter
             WHERE excluded.counter > device.counter",
            params![id.to_string(), name, counter],
        )?;
    }
    Ok(())
}

pub(crate) fn uuid_column(text: &str) -> rusqlite::Result<Uuid> {
    Uuid::parse_str(text)
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(0, Type::Text, Box::new(e)))
}

/// A computer's name as it came in a copy: no control characters and a sensible length.
fn display_name(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME_CHARS)
        .collect()
}

pub(crate) fn read_state(conn: &Connection) -> rusqlite::Result<State> {
    let (workspace_id, last_device, changed_at): (String, String, i64) = conn.query_row(
        "SELECT workspace_id, last_device, last_changed_at FROM workspace_state",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let mut counters = BTreeMap::new();
    let mut names = BTreeMap::new();
    let mut stmt = conn.prepare("SELECT id, name, counter FROM device")?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
        ))
    })?;
    for row in rows {
        let (id, name, counter) = row?;
        let id = uuid_column(&id)?;
        counters.insert(id, counter);
        names.insert(id, display_name(&name));
    }
    Ok(State {
        workspace_id: uuid_column(&workspace_id)?,
        counters,
        names,
        last_device: uuid_column(&last_device)?,
        changed_at,
    })
}

/// Why a copy of the database was not accepted.
pub(crate) enum ReviewFailure {
    Damaged(String),
    NewerSchema(u32),
    OtherWorkspace,
}

/// Opens a copy (always in a local folder, never in the workspace) and checks it before
/// anything is read from it: schema version, integrity and workspace. Older versions are
/// migrated in the copy.
pub(crate) fn review_copy(path: &Path, ws: &Workspace) -> Result<State, ReviewFailure> {
    let damaged = |e: rusqlite::Error| ReviewFailure::Damaged(e.to_string());
    let mut conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(damaged)?;
    conn.busy_timeout(Duration::from_secs(5)).map_err(damaged)?;
    conn.pragma_update(None, "trusted_schema", false)
        .map_err(damaged)?;
    conn.pragma_update(None, "cell_size_check", true)
        .map_err(damaged)?;

    let found = user_version(&conn).map_err(damaged)?;
    let supported = supported_version();
    if found > supported {
        return Err(ReviewFailure::NewerSchema(found));
    }
    if found < FIRST_SYNCABLE {
        return Err(ReviewFailure::Damaged(format!("schema version {found}")));
    }
    let verdict: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(damaged)?;
    if verdict != "ok" {
        return Err(ReviewFailure::Damaged(verdict));
    }
    migrate(&mut conn).map_err(|e| ReviewFailure::Damaged(e.to_string()))?;
    // Anything the application did not create (a trigger, a view, another column) could act
    // on the data once the copy is loaded.
    if layout_of(&conn).map_err(damaged)? != *expected_layout() {
        return Err(ReviewFailure::Damaged(
            "the schema is not the expected one".into(),
        ));
    }
    let state = read_state(&conn).map_err(damaged)?;
    if state.workspace_id != ws.id {
        return Err(ReviewFailure::OtherWorkspace);
    }
    if let Some(n) = state
        .counters
        .values()
        .find(|n| !(1..=MAX_COUNTER).contains(*n))
    {
        return Err(ReviewFailure::Damaged(format!("counter {n}")));
    }
    Ok(state)
}

/// Everything about how a database is laid out: its schema and its page size.
#[derive(Debug, PartialEq, Eq)]
struct Layout {
    objects: Vec<(String, String, String, Option<String>)>,
    page_size: i64,
}

fn layout_of(conn: &Connection) -> rusqlite::Result<Layout> {
    let mut stmt = conn.prepare("SELECT type, name, tbl_name, sql FROM sqlite_master")?;
    let mut objects = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    objects.sort();
    Ok(Layout {
        objects,
        page_size: conn.pragma_query_value(None, "page_size", |r| r.get(0))?,
    })
}

/// The layout of a new database, as the migrations leave it.
fn expected_layout() -> &'static Layout {
    static EXPECTED: OnceLock<Layout> = OnceLock::new();
    EXPECTED.get_or_init(|| {
        let mut conn = Connection::open_in_memory().expect("an in-memory database opens");
        migrate(&mut conn).expect("the migrations apply to a new database");
        layout_of(&conn).expect("a new database can be read")
    })
}

/// Writes a consistent single-file copy of `conn` to `dest` (not in WAL mode, so no `-wal`
/// file travels with it). `dest` must be in a local folder.
pub(crate) fn snapshot(conn: &Connection, dest: &Path) -> Result<(), DatabaseError> {
    match fs::remove_file(dest) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let text = dest
        .to_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path is not valid UTF-8"))?;
    conn.execute("VACUUM INTO ?1", [text])?;
    let copy = Connection::open_with_flags(dest, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    copy.pragma_update_and_check(None, "journal_mode", "DELETE", |r| r.get::<_, String>(0))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(root: &Path) -> Workspace {
        Workspace::create(root).unwrap()
    }

    /// A moment in UTC, as `YYYY-MM-DDTHH:MM`.
    pub(super) fn at(text: &str) -> Zoned {
        format!("{text}:00[UTC]").parse().unwrap()
    }

    pub(super) fn now() -> Zoned {
        at("2027-03-10T12:00")
    }

    pub(super) fn device(name: &str) -> Device {
        Device {
            id: Uuid::now_v7(),
            name: name.to_string(),
        }
    }

    #[test]
    fn database_lives_outside_the_workspace() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("ws");
        let data = tmp.path().join("data");
        let ws = workspace(&root);
        let db = Database::open(&data, &ws, &device("A")).unwrap();

        let file = data
            .join("workspaces")
            .join(ws.id.to_string())
            .join("open-productivity.db");
        assert!(file.is_file());
        assert!(!root.join("open-productivity.db").exists());
        assert!(!root.join("data/open-productivity.db").exists());

        let conn = &db.conn;
        assert_eq!(user_version(conn).unwrap(), 7);
        let fk: bool = conn
            .pragma_query_value(None, "foreign_keys", |r| r.get(0))
            .unwrap();
        assert!(fk);
        let mode: String = conn
            .pragma_query_value(None, "journal_mode", |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
        let timeout: i64 = conn
            .pragma_query_value(None, "busy_timeout", |r| r.get(0))
            .unwrap();
        assert_eq!(timeout, 5000);
        let trusted: bool = conn
            .pragma_query_value(None, "trusted_schema", |r| r.get(0))
            .unwrap();
        assert!(!trusted);
    }

    #[test]
    fn reopening_keeps_data() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let ws = workspace(&tmp.path().join("ws"));
        let dev = device("A");

        let mut db = Database::open(&data, &ws, &dev).unwrap();
        assert_eq!(db.get_setting("k").unwrap(), None);
        db.set_setting("k", "one").unwrap();
        db.set_setting("k", "two").unwrap();
        drop(db);

        let db = Database::open(&data, &ws, &dev).unwrap();
        assert_eq!(db.get_setting("k").unwrap().as_deref(), Some("two"));
        let rows: i64 = db
            .conn
            .query_row("SELECT count(*) FROM setting", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 1);
    }

    #[test]
    fn newer_database_is_rejected_and_not_modified() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let ws = workspace(&tmp.path().join("ws"));
        let dir = data.join("workspaces").join(ws.id.to_string());
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("open-productivity.db");
        {
            let conn = Connection::open(&file).unwrap();
            conn.execute_batch("PRAGMA user_version = 99; CREATE TABLE future (x);")
                .unwrap();
        }
        let before = fs::read(&file).unwrap();

        match Database::open(&data, &ws, &device("A")) {
            Err(DatabaseError::NewerSchema { found, supported }) => {
                assert_eq!((found, supported), (99, 7));
            }
            other => panic!("unexpected: {:?}", other.map(|_| ())),
        }
        assert_eq!(fs::read(&file).unwrap(), before);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    }

    #[test]
    fn every_change_counts_once_and_the_same_value_does_not() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = workspace(&tmp.path().join("ws"));
        let dev = device("A");
        let mut db = Database::open(&tmp.path().join("data"), &ws, &dev).unwrap();
        assert!(!db.state().unwrap().has_changes());

        db.set_setting("k", "one").unwrap();
        let first = db.state().unwrap();
        assert_eq!(first.counters.get(&dev.id), Some(&1));
        assert_eq!(first.last_device, dev.id);
        assert!(first.changed_at > 0);

        db.set_setting("k", "one").unwrap();
        assert_eq!(db.state().unwrap(), first);

        db.set_setting("k", "two").unwrap();
        assert_eq!(db.state().unwrap().counters.get(&dev.id), Some(&2));
    }

    #[test]
    fn a_failed_change_is_not_counted() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = workspace(&tmp.path().join("ws"));
        let mut db = Database::open(&tmp.path().join("data"), &ws, &device("A")).unwrap();
        let before = db.state().unwrap();
        let result = db.apply(|tx| {
            tx.execute("INSERT INTO setting VALUES ('k', 'v', 0)", [])?;
            tx.execute("INSERT INTO missing VALUES (1)", [])?;
            Ok(true)
        });
        assert!(result.is_err());
        assert_eq!(db.state().unwrap(), before);
        assert_eq!(db.get_setting("k").unwrap(), None);
    }

    /// A database from version 1 that has data, written the way the previous release did.
    pub(super) fn legacy_database(data: &Path, ws: &Workspace) {
        let dir = workspace_dir(data, ws);
        fs::create_dir_all(&dir).unwrap();
        let conn = Connection::open(dir.join(DB_FILE)).unwrap();
        conn.pragma_update_and_check(None, "journal_mode", "WAL", |r| r.get::<_, String>(0))
            .unwrap();
        conn.execute_batch(MIGRATIONS[0]).unwrap();
        conn.execute_batch(
            "INSERT INTO setting VALUES ('week.first_day', 'friday', 1); PRAGMA user_version = 1;",
        )
        .unwrap();
    }

    #[test]
    fn an_older_database_with_data_counts_as_one_change_once() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let ws = workspace(&tmp.path().join("ws"));
        let dev = device("A");
        legacy_database(&data, &ws);

        let db = Database::open(&data, &ws, &dev).unwrap();
        assert_eq!(db.state().unwrap().counters.get(&dev.id), Some(&1));
        assert_eq!(
            db.get_setting("week.first_day").unwrap().as_deref(),
            Some("friday")
        );
        drop(db);
        let db = Database::open(&data, &ws, &dev).unwrap();
        assert_eq!(db.state().unwrap().counters.get(&dev.id), Some(&1));
    }

    #[test]
    fn an_older_empty_database_stays_without_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let ws = workspace(&tmp.path().join("ws"));
        let dir = workspace_dir(&data, &ws);
        fs::create_dir_all(&dir).unwrap();
        {
            let conn = Connection::open(dir.join(DB_FILE)).unwrap();
            conn.execute_batch(MIGRATIONS[0]).unwrap();
            conn.execute_batch("PRAGMA user_version = 1;").unwrap();
        }
        let db = Database::open(&data, &ws, &device("A")).unwrap();
        assert!(!db.state().unwrap().has_changes());
    }

    #[test]
    fn a_database_of_another_workspace_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let ws = workspace(&tmp.path().join("ws"));
        drop(Database::open(&data, &ws, &device("A")).unwrap());
        let file = workspace_dir(&data, &ws).join(DB_FILE);
        Connection::open(&file)
            .unwrap()
            .execute(
                "UPDATE workspace_state SET workspace_id = ?1",
                [Uuid::now_v7().to_string()],
            )
            .unwrap();
        assert!(matches!(
            Database::open(&data, &ws, &device("A")),
            Err(DatabaseError::OtherWorkspace)
        ));
    }
}
