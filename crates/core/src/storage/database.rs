// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::types::Type;
use rusqlite::{Connection, TransactionBehavior, params};
use uuid::Uuid;

use crate::storage::sync::lock::Lock;
use crate::workspace::{Device, Workspace};

pub(super) use open::{
    BACKUPS_DIR, DB_FILE, ReviewFailure, check_version, review_copy, snapshot, supported_version,
    workspace_dir,
};
pub use settings::{first_weekday, set_first_weekday};
pub(super) use tasks::reopen;

// What the tests in this folder reach through `super::*`.
#[cfg(test)]
use super::sync::{Arrival, ArrivalStatus, CopyProblemKind, Version, backup, publish};
#[cfg(test)]
use crate::domain::{
    dates::Date,
    group::{GroupError, GroupId},
    task::{Due, Task, TaskChange, TaskError, TaskId},
};
#[cfg(test)]
use crate::storage::task;
#[cfg(test)]
use jiff::ZonedDateTime as Zoned;
#[cfg(test)]
use open::{MIGRATIONS, user_version};
#[cfg(test)]
use rusqlite::{OpenFlags, OptionalExtension};
#[cfg(test)]
use std::{fs, path::Path};

mod groups;
mod open;
mod settings;
mod subtasks;
mod tasks;

#[cfg(test)]
mod fixes;
#[cfg(test)]
mod groups_tests;
#[cfg(test)]
mod progress_tests;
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
#[cfg(test)]
mod upgrade_tests;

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
    /// The copy made before changing the schema failed, so the schema was not changed.
    UpgradeBackup(String),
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
            Self::UpgradeBackup(detail) => {
                write!(
                    f,
                    "could not back up the database before upgrading it: {detail}"
                )
            }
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
        let _lock = Lock::wait_up_to(&self.dir.join(APPLY_LOCK), APPLY_WAIT)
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
}

pub(crate) fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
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
        assert_eq!(user_version(conn).unwrap(), 8);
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
                assert_eq!((found, supported), (99, 8));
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
