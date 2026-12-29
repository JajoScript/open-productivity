// SPDX-License-Identifier: GPL-3.0-or-later

use std::fs;
use std::io;
use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};
use uuid::Uuid;

use super::backup::copy_synced;
use super::lock::Lock;
use crate::fsutil::{Scratch, remove_stale};
use crate::storage::database::{
    DB_FILE, DatabaseError, ReviewFailure, check_version, read_state, review_copy, snapshot,
    workspace_dir,
};
use crate::workspace::Device;
use crate::workspace::Workspace;

const LOCK: &str = "publish.lock";
const SCRATCH: &str = "publish";
/// Scratch folders older than this belong to a process that died.
const STALE: Duration = Duration::from_secs(24 * 60 * 60);

/// Publishes a copy of the local database as `<workspace>/data/<device id>.db`.
///
/// Opens its own connection, so it can run on another thread. The copy is made in a local
/// folder of its own, reviewed, copied to the workspace under a temporary name and renamed at
/// the end: SQLite never works on the workspace folder, and a failure leaves the previous copy
/// intact. Publications of one workspace wait for each other, in any process. A database
/// without changes is not published.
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

    // One publication at a time per workspace, whatever process it is in. Held until done.
    let _lock = Lock::wait(&dir.join(LOCK))?;
    let parent = dir.join(SCRATCH);
    remove_stale(&parent, STALE);
    // A folder of its own: nothing else ever uses these names.
    let scratch = Scratch::create(&parent)?;
    publish_from(&local, scratch.path(), ws, device)
}

fn publish_from(
    local: &Connection,
    scratch: &Path,
    ws: &Workspace,
    device: &Device,
) -> Result<(), DatabaseError> {
    let copy = scratch.join("copy.db");
    snapshot(local, &copy)?;
    review_copy(&copy, ws).map_err(|failure| match failure {
        ReviewFailure::Damaged(detail) => DatabaseError::DamagedCopy(detail),
        ReviewFailure::NewerSchema(found) => DatabaseError::NewerSchema {
            found,
            supported: crate::storage::database::supported_version(),
        },
        ReviewFailure::OtherWorkspace => DatabaseError::OtherWorkspace,
    })?;
    // What is published is the file that was just reviewed, not another read of anything.
    let reviewed = fs::metadata(&copy)?.len();
    if reviewed == 0 {
        return Err(DatabaseError::DamagedCopy("the copy is empty".into()));
    }

    let shared = ws.root.join("data");
    fs::create_dir_all(&shared)?;
    remove_own_leftovers(&shared, device.id);
    let tmp = shared.join(format!("{}.{}.tmp", device.id, Uuid::now_v7()));
    let result = (|| {
        let written = copy_synced(&copy, &tmp)?;
        if written != reviewed || fs::metadata(&tmp)?.len() != reviewed {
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
