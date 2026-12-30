// SPDX-License-Identifier: GPL-3.0-or-later

//! The copy that is kept before a database from an older version changes its schema.

use std::path::PathBuf;

use super::progress_tests::{SCHEMA_7_COLUMNS, rows, write_schema_7};
use super::tests::device;
use super::*;

fn backups_in(dir: &Path) -> Vec<PathBuf> {
    match fs::read_dir(dir.join(BACKUPS_DIR)) {
        Ok(entries) => entries.map(|e| e.unwrap().path()).collect(),
        Err(_) => Vec::new(),
    }
}

/// The schema of `conn`, as SQLite keeps it.
fn schema(conn: &Connection) -> Vec<(String, Option<String>)> {
    let mut stmt = conn
        .prepare("SELECT name, sql FROM sqlite_master ORDER BY name")
        .unwrap();
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

struct Old {
    _tmp: tempfile::TempDir,
    data: PathBuf,
    dir: PathBuf,
    ws: Workspace,
    device: Device,
    before: Vec<Vec<rusqlite::types::Value>>,
}

/// A computer whose database is from the version before (schema 7).
fn old() -> Old {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let ws = Workspace::create(&tmp.path().join("ws")).unwrap();
    let device = device("A");
    let dir = workspace_dir(&data, &ws);
    fs::create_dir_all(&dir).unwrap();
    let before = write_schema_7(&dir.join(DB_FILE), &ws, &device);
    Old {
        _tmp: tmp,
        data,
        dir,
        ws,
        device,
        before,
    }
}

#[test]
fn upgrading_keeps_a_copy_that_the_previous_version_can_open() {
    let old = old();
    let db = Database::open(&old.data, &old.ws, &old.device).unwrap();
    assert_eq!(user_version(&db.conn).unwrap(), supported_version());

    let backups = backups_in(&old.dir);
    assert_eq!(backups.len(), 1, "{backups:?}");
    let name = backups[0].file_name().unwrap().to_str().unwrap();
    assert!(name.ends_with("-upgrade-v7.db"), "{name}");

    // What the previous version checks and reads: its version, its schema, its data.
    let copy = Connection::open_with_flags(&backups[0], OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    assert_eq!(user_version(&copy).unwrap(), 7);
    let previous = Connection::open_in_memory().unwrap();
    for sql in &MIGRATIONS[..7] {
        previous.execute_batch(sql).unwrap();
    }
    assert_eq!(schema(&copy), schema(&previous));
    assert_eq!(rows(&copy, SCHEMA_7_COLUMNS), old.before);
}

#[test]
fn a_new_database_and_one_that_is_up_to_date_make_no_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let ws = Workspace::create(&tmp.path().join("ws")).unwrap();
    for _ in 0..2 {
        drop(Database::open(&data, &ws, &device("A")).unwrap());
        assert!(backups_in(&workspace_dir(&data, &ws)).is_empty());
    }

    // Nor does an upgraded one when it is opened again.
    let old = old();
    for _ in 0..2 {
        drop(Database::open(&old.data, &old.ws, &old.device).unwrap());
        assert_eq!(backups_in(&old.dir).len(), 1);
    }
}

#[test]
fn if_the_copy_fails_the_database_is_not_upgraded() {
    let old = old();
    // A file where the folder should be.
    let blocker = old.dir.join(BACKUPS_DIR);
    fs::write(&blocker, "x").unwrap();
    assert!(matches!(
        Database::open(&old.data, &old.ws, &old.device),
        Err(DatabaseError::UpgradeBackup(_))
    ));
    {
        let conn = Connection::open(old.dir.join(DB_FILE)).unwrap();
        assert_eq!(user_version(&conn).unwrap(), 7);
        assert_eq!(rows(&conn, SCHEMA_7_COLUMNS), old.before);
    }

    // Once it can be made, it opens.
    fs::remove_file(&blocker).unwrap();
    drop(Database::open(&old.data, &old.ws, &old.device).unwrap());
    assert_eq!(backups_in(&old.dir).len(), 1);
}
