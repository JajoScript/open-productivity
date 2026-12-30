// SPDX-License-Identifier: GPL-3.0-or-later

//! Backups of what a load, a resolution or an upgrade replaces, in `<workspace dir>/backups/`.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use rusqlite::Connection;

use crate::storage::database::{DatabaseError, now_millis, snapshot};

const KEEP: usize = 10;
/// Digits of the date at the start of a name.
const DATE_LEN: usize = 15;

/// Why a backup was made. The last ten of each kind are kept: a routine load must not
/// push out the version a conflict discarded. The kind is in the file name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::storage) enum Kind {
    /// A newer version was loaded over local changes.
    Load,
    /// Part of resolving a conflict.
    Conflict,
    /// The database as it was before this version changed its schema.
    Upgrade,
}

impl Kind {
    const ALL: [Kind; 3] = [Kind::Load, Kind::Conflict, Kind::Upgrade];

    fn name(self) -> &'static str {
        match self {
            Kind::Load => "load",
            Kind::Conflict => "conflict",
            Kind::Upgrade => "upgrade",
        }
    }

    /// Names are `<date>-<kind>-<tag>.db`. Backups from before kinds existed (any other
    /// name) belong to no kind: they are never pruned.
    fn of(file_name: &str) -> Option<Kind> {
        let date = file_name.get(..DATE_LEN)?;
        let rest = file_name.get(DATE_LEN..)?.strip_prefix('-')?;
        if !date.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        Kind::ALL.into_iter().find(|kind| {
            rest.strip_prefix(kind.name())
                .is_some_and(|after| after.starts_with('-'))
        })
    }
}

/// Copies `from` to `to` in chunks (never the whole file in memory) and flushes it to disk.
/// Returns the bytes written.
pub(in crate::storage) fn copy_synced(from: &Path, to: &Path) -> io::Result<u64> {
    let mut source = fs::File::open(from)?;
    let mut file = fs::File::create(to)?;
    let written = io::copy(&mut source, &mut file)?;
    file.flush()?;
    file.sync_all()?;
    Ok(written)
}

/// The backups of one operation. Each is written under another name and renamed at the end,
/// so a backup that exists is complete.
pub(in crate::storage) struct Batch {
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
    pub fn add_snapshot(
        &mut self,
        conn: &Connection,
        kind: Kind,
        tag: &str,
    ) -> Result<PathBuf, DatabaseError> {
        let (tmp, target) = self.names(kind, tag);
        let result = snapshot(conn, &tmp).and_then(|()| Ok(fs::rename(&tmp, &target)?));
        self.finish(tmp, target, result)
    }

    /// Backs up a file that was already reviewed.
    pub fn add_copy(
        &mut self,
        from: &Path,
        kind: Kind,
        tag: &str,
    ) -> Result<PathBuf, DatabaseError> {
        let (tmp, target) = self.names(kind, tag);
        let result = (|| {
            let written = copy_synced(from, &tmp)?;
            if written != fs::metadata(from)?.len() {
                return Err(io::Error::other("the backup was not written completely"));
            }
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
    fn names(&self, kind: Kind, tag: &str) -> (PathBuf, PathBuf) {
        let mut millis = now_millis();
        let kind = kind.name();
        loop {
            let name = format!("{millis:015}-{kind}-{tag}.db");
            let target = self.dir.join(&name);
            if !target.exists() {
                return (self.dir.join(format!(".{name}.tmp")), target);
            }
            millis += 1;
        }
    }

    /// Keeps the last ten of each kind, and never deletes one made by this operation.
    /// Failing to delete loses nothing, so it is ignored.
    pub fn prune(&self) {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return;
        };
        let mut backups: Vec<(Kind, PathBuf)> = entries
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let name = entry.file_name();
                let kind = Kind::of(name.to_str()?.strip_suffix(".db")?)?;
                Some((kind, entry.path()))
            })
            .collect();
        backups.sort_by(|a, b| a.1.cmp(&b.1));
        for kind in Kind::ALL {
            let of_kind: Vec<&PathBuf> = backups
                .iter()
                .filter(|(k, _)| *k == kind)
                .map(|(_, path)| path)
                .collect();
            let excess = of_kind.len().saturating_sub(KEEP);
            for old in of_kind
                .into_iter()
                .filter(|p| !self.created.contains(p))
                .take(excess)
            {
                let _ = fs::remove_file(old);
            }
        }
    }
}
