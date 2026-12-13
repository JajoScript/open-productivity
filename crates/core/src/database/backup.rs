// SPDX-License-Identifier: GPL-3.0-or-later

//! Backups of what a load or a resolution replaces, in `<workspace dir>/backups/`.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use rusqlite::Connection;

use super::{DatabaseError, now_millis, snapshot};

const KEEP: usize = 10;

/// The backups of one operation. Each is written under another name and renamed at the end,
/// so a backup that exists is complete.
pub(super) struct Batch {
    dir: PathBuf,
    created: Vec<PathBuf>,
}

impl Batch {
    pub fn new(dir: PathBuf) -> io::Result<Batch> {
        fs::create_dir_all(&dir)?;
        Ok(Batch {
            dir,
            created: Vec::new(),
        })
    }

    /// Backs up the open database.
    pub fn add_snapshot(&mut self, conn: &Connection, tag: &str) -> Result<PathBuf, DatabaseError> {
        let (tmp, target) = self.names(tag);
        let result = snapshot(conn, &tmp).and_then(|()| Ok(fs::rename(&tmp, &target)?));
        self.finish(tmp, target, result)
    }

    /// Backs up a file that was already reviewed.
    pub fn add_copy(&mut self, from: &Path, tag: &str) -> Result<PathBuf, DatabaseError> {
        let (tmp, target) = self.names(tag);
        let result = (|| {
            let mut file = fs::File::create(&tmp)?;
            file.write_all(&fs::read(from)?)?;
            file.sync_all()?;
            fs::rename(&tmp, &target)
        })();
        self.finish(tmp, target, result.map_err(Into::into))
    }

    fn finish(
        &mut self,
        tmp: PathBuf,
        target: PathBuf,
        result: Result<(), DatabaseError>,
    ) -> Result<PathBuf, DatabaseError> {
        match result {
            Ok(()) => {
                self.created.push(target.clone());
                Ok(target)
            }
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                Err(e)
            }
        }
    }

    /// Names sort by date; an existing name is never reused.
    fn names(&self, tag: &str) -> (PathBuf, PathBuf) {
        let mut millis = now_millis();
        loop {
            let name = format!("{millis:015}-{tag}.db");
            let target = self.dir.join(&name);
            if !target.exists() {
                return (self.dir.join(format!(".{name}.tmp")), target);
            }
            millis += 1;
        }
    }

    /// Keeps the last ten, and never deletes one made by this operation. Failing to delete
    /// loses nothing, so it is ignored.
    pub fn prune(&self) {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return;
        };
        let mut backups: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with(".db") && !n.starts_with('.'))
            })
            .collect();
        backups.sort();
        let excess = backups.len().saturating_sub(KEEP);
        for old in backups
            .iter()
            .filter(|p| !self.created.contains(p))
            .take(excess)
        {
            let _ = fs::remove_file(old);
        }
    }
}
