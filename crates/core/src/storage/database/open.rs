// SPDX-License-Identifier: GPL-3.0-or-later

//! Opening a database: where it is, its schema and its migrations, and checking a copy of one.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};

use super::{Database, DatabaseError, MAX_COUNTER, State, read_state, record_change};
use crate::storage::sync::backup::{Batch, Kind};
use crate::workspace::{Device, Workspace};

/// Migration N is at index N-1 and sets `user_version` to N.
pub(super) const MIGRATIONS: [&str; 8] = [
    include_str!("../../../migrations/0001_setting.sql"),
    include_str!("../../../migrations/0002_sync.sql"),
    include_str!("../../../migrations/0003_task.sql"),
    include_str!("../../../migrations/0004_task_detail.sql"),
    include_str!("../../../migrations/0005_task_group.sql"),
    include_str!("../../../migrations/0006_subtask.sql"),
    include_str!("../../../migrations/0007_recurrence.sql"),
    include_str!("../../../migrations/0008_progress.sql"),
];
/// The first version that has the tables a copy needs to be compared.
const FIRST_SYNCABLE: u32 = 2;
pub(in crate::storage) const DB_FILE: &str = "open-productivity.db";
pub(in crate::storage) const BACKUPS_DIR: &str = "backups";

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
        let found = check_version(&conn)?;

        conn.pragma_update_and_check(None, "journal_mode", "WAL", |r| r.get::<_, String>(0))?;
        conn.pragma_update(None, "foreign_keys", true)?;
        back_up_before_migrating(&conn, found, &dir)?;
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
}

pub(in crate::storage) fn workspace_dir(data_dir: &Path, ws: &Workspace) -> PathBuf {
    data_dir.join("workspaces").join(ws.id.to_string())
}

pub(in crate::storage) fn supported_version() -> u32 {
    MIGRATIONS.len() as u32
}

pub(super) fn user_version(conn: &Connection) -> rusqlite::Result<u32> {
    conn.pragma_query_value(None, "user_version", |r| r.get(0))
}

pub(in crate::storage) fn check_version(conn: &Connection) -> Result<u32, DatabaseError> {
    let found = user_version(conn)?;
    let supported = supported_version();
    if found > supported {
        return Err(DatabaseError::NewerSchema { found, supported });
    }
    Ok(found)
}

/// A database that is about to change its schema is copied first to `backups/`: the version
/// that wrote it cannot open it afterwards. A new one (version 0) has nothing to keep.
fn back_up_before_migrating(
    conn: &Connection,
    found: u32,
    dir: &Path,
) -> Result<(), DatabaseError> {
    if found == 0 || found == supported_version() {
        return Ok(());
    }
    let mut batch = Batch::new(dir.join(BACKUPS_DIR))
        .map_err(|e| DatabaseError::UpgradeBackup(e.to_string()))?;
    batch
        .add_snapshot(conn, Kind::Upgrade, &format!("v{found}"))
        .map_err(|e| DatabaseError::UpgradeBackup(e.to_string()))?;
    batch.prune();
    Ok(())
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

/// Why a copy of the database was not accepted.
pub(in crate::storage) enum ReviewFailure {
    Damaged(String),
    NewerSchema(u32),
    OtherWorkspace,
}

/// Opens a copy (always in a local folder, never in the workspace) and checks it before
/// anything is read from it: schema version, integrity and workspace. Older versions are
/// migrated in the copy.
pub(in crate::storage) fn review_copy(path: &Path, ws: &Workspace) -> Result<State, ReviewFailure> {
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
pub(in crate::storage) fn snapshot(conn: &Connection, dest: &Path) -> Result<(), DatabaseError> {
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
