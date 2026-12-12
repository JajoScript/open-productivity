// SPDX-License-Identifier: GPL-3.0-or-later

use std::fmt;
use std::fs;
use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};

use crate::workspace::Workspace;

/// Migration N is at index N-1 and sets `user_version` to N.
const MIGRATIONS: [&str; 1] = [include_str!("../migrations/0001_setting.sql")];

#[derive(Debug)]
pub enum DatabaseError {
    /// The database was written by a newer version; it is left untouched.
    NewerSchema {
        found: u32,
        supported: u32,
    },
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
            Self::NewerSchema { .. } => None,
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

/// Opens (creating if needed) `<data_dir>/workspaces/<id>/open-productivity.db` and migrates it.
pub fn open_database(data_dir: &Path, workspace: &Workspace) -> Result<Connection, DatabaseError> {
    let dir = data_dir.join("workspaces").join(workspace.id.to_string());
    fs::create_dir_all(&dir)?;
    let mut conn = Connection::open(dir.join("open-productivity.db"))?;
    conn.busy_timeout(Duration::from_secs(5))?;

    // Checked before any pragma that could write to the file.
    let found: u32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let supported = MIGRATIONS.len() as u32;
    if found > supported {
        return Err(DatabaseError::NewerSchema { found, supported });
    }

    conn.pragma_update_and_check(None, "journal_mode", "WAL", |r| r.get::<_, String>(0))?;
    conn.pragma_update(None, "foreign_keys", true)?;

    for (index, sql) in MIGRATIONS.iter().enumerate().skip(found as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", index as u32 + 1)?;
        tx.commit()?;
    }
    Ok(conn)
}

pub fn get_setting(conn: &Connection, key: &str) -> Result<Option<String>, rusqlite::Error> {
    conn.query_row("SELECT value FROM setting WHERE key = ?1", [key], |r| {
        r.get(0)
    })
    .optional()
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) -> Result<(), rusqlite::Error> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    conn.execute(
        "INSERT INTO setting (key, value, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        params![key, value, now],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(root: &Path) -> Workspace {
        Workspace::create(root).unwrap()
    }

    #[test]
    fn database_lives_outside_the_workspace() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("ws");
        let data = tmp.path().join("data");
        let ws = workspace(&root);
        let conn = open_database(&data, &ws).unwrap();

        let db = data
            .join("workspaces")
            .join(ws.id.to_string())
            .join("open-productivity.db");
        assert!(db.is_file());
        assert!(!root.join("open-productivity.db").exists());
        assert!(!root.join("data/open-productivity.db").exists());

        let version: u32 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, 1);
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
    }

    #[test]
    fn reopening_keeps_data() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let ws = workspace(&tmp.path().join("ws"));

        let conn = open_database(&data, &ws).unwrap();
        assert_eq!(get_setting(&conn, "k").unwrap(), None);
        set_setting(&conn, "k", "one").unwrap();
        set_setting(&conn, "k", "two").unwrap();
        drop(conn);

        let conn = open_database(&data, &ws).unwrap();
        assert_eq!(get_setting(&conn, "k").unwrap().as_deref(), Some("two"));
        let rows: i64 = conn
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
        let db = dir.join("open-productivity.db");
        {
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch("PRAGMA user_version = 99; CREATE TABLE future (x);")
                .unwrap();
        }
        let before = fs::read(&db).unwrap();

        match open_database(&data, &ws) {
            Err(DatabaseError::NewerSchema { found, supported }) => {
                assert_eq!((found, supported), (99, 1));
            }
            other => panic!("unexpected: {:?}", other.map(|_| ())),
        }
        assert_eq!(fs::read(&db).unwrap(), before);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    }
}
