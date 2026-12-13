// SPDX-License-Identifier: GPL-3.0-or-later

use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};
use uuid::Uuid;

use super::{
    DB_FILE, DatabaseError, ReviewFailure, check_version, read_state, review_copy, snapshot,
    workspace_dir,
};
use crate::device::Device;
use crate::workspace::Workspace;

/// Publishes a copy of the local database as `<workspace>/data/<device id>.db`.
///
/// Opens its own connection, so it can run on another thread. The copy is made in the local
/// folder, reviewed, copied to the workspace under a temporary name and renamed at the end:
/// SQLite never works on the workspace folder, and a failure leaves the previous copy intact.
/// A database without changes is not published.
pub fn publish(data_dir: &Path, ws: &Workspace, device: &Device) -> Result<(), DatabaseError> {
    match Workspace::open(&ws.root) {
        Ok(found) if found.id == ws.id => {}
        _ => return Err(DatabaseError::WorkspaceUnavailable),
    }

    let dir = workspace_dir(data_dir, ws);
    let local = Connection::open_with_flags(
        dir.join(DB_FILE),
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    local.busy_timeout(Duration::from_secs(5))?;
    check_version(&local)?;
    if !read_state(&local)?.has_changes() {
        return Ok(());
    }

    let scratch = dir.join("publish");
    let result = publish_from(&local, &scratch, ws, device);
    let _ = fs::remove_dir_all(&scratch);
    result
}

fn publish_from(
    local: &Connection,
    scratch: &Path,
    ws: &Workspace,
    device: &Device,
) -> Result<(), DatabaseError> {
    match fs::remove_dir_all(scratch) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    fs::create_dir_all(scratch)?;
    let copy = scratch.join(format!("{}.db", device.id));
    snapshot(local, &copy)?;
    review_copy(&copy, ws).map_err(|failure| match failure {
        ReviewFailure::Damaged(detail) => DatabaseError::DamagedCopy(detail),
        ReviewFailure::NewerSchema(found) => DatabaseError::NewerSchema {
            found,
            supported: super::supported_version(),
        },
        ReviewFailure::OtherWorkspace => DatabaseError::OtherWorkspace,
    })?;

    let shared = ws.root.join("data");
    fs::create_dir_all(&shared)?;
    remove_own_leftovers(&shared, device.id);
    let tmp = shared.join(format!("{}.{}.tmp", device.id, Uuid::now_v7()));
    let result = (|| {
        let bytes = fs::read(&copy)?;
        let mut file = fs::File::create(&tmp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        if fs::metadata(&tmp)?.len() != bytes.len() as u64 {
            return Err(io::Error::other("the copy was not written completely"));
        }
        fs::rename(&tmp, shared.join(format!("{}.db", device.id)))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    Ok(result?)
}

/// Temporary files of an interrupted earlier publication by this device.
fn remove_own_leftovers(shared: &Path, id: Uuid) {
    let prefix = format!("{id}.");
    let Ok(entries) = fs::read_dir(shared) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(&prefix) && name.ends_with(".tmp") {
            let _ = fs::remove_file(entry.path());
        }
    }
}
