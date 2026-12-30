// SPDX-License-Identifier: GPL-3.0-or-later

//! Comparing the local database with the copies other computers left in the workspace, and
//! loading one of them. Nothing here opens a file inside the workspace folder with SQLite:
//! copies are first brought to a local scratch folder.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use rusqlite::backup::Backup;
use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use uuid::Uuid;

use super::backup::{Batch, Kind};
use super::lock::Lock;
use crate::fsutil::{Scratch, remove_stale};
use crate::storage::database::{
    APPLY_LOCK, BACKUPS_DIR, Database, DatabaseError, ReviewFailure, State, merge_counters,
    record_change, review_copy,
};
use crate::workspace::Device;

const SCRATCH: &str = "arrival";
/// How long a load waits for another one that is running. Short in tests, which hold the
/// lock on purpose.
const LOAD_WAIT: Duration = if cfg!(test) {
    Duration::from_millis(100)
} else {
    Duration::from_secs(5)
};
/// Scratch folders older than this belong to a process that died.
const STALE: Duration = Duration::from_secs(24 * 60 * 60);
static NEXT_CHECK: AtomicU64 = AtomicU64::new(1);

/// Who made the last change of a version, and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub device: Device,
    pub changed_at: i64,
    pub local: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArrivalStatus {
    /// Nothing newer anywhere.
    UpToDate,
    /// Contains everything the local data has.
    Newer(Version),
    /// Versions that neither contain nor are contained by each other.
    Conflict(Vec<Version>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CopyProblemKind {
    Damaged(String),
    NewerSchema { found: u32 },
    Unreadable(String),
    OtherWorkspace,
}

/// A copy in the workspace that was ignored. `device_id` comes from the file name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyProblem {
    pub device_id: Uuid,
    pub kind: CopyProblemKind,
}

#[derive(Debug)]
pub struct Arrival {
    pub status: ArrivalStatus,
    pub problems: Vec<CopyProblem>,
    /// No copy in the folder contains the local data.
    pub needs_publish: bool,
    check: u64,
    local: State,
    candidates: Vec<Candidate>,
    /// Candidates behind `status`, in the same order as its versions.
    choices: Vec<usize>,
    /// The folder with the reviewed copies: this check's own, deleted when it is dropped.
    _scratch: Scratch,
}

#[derive(Debug)]
struct Candidate {
    state: State,
    /// The reviewed scratch copy; `None` for the local data.
    path: Option<PathBuf>,
}

impl Candidate {
    fn is_local(&self) -> bool {
        self.path.is_none()
    }

    fn version(&self) -> Version {
        let state = &self.state;
        Version {
            device: Device {
                id: state.last_device,
                name: state
                    .names
                    .get(&state.last_device)
                    .filter(|name| !name.is_empty())
                    .cloned()
                    .unwrap_or_else(|| state.last_device.to_string()),
            },
            changed_at: state.changed_at,
            local: self.is_local(),
        }
    }
}

/// `states[0]` is the local one. Equal versions count once (the first wins), and what is left
/// that no other contains is returned.
fn maximal(states: &[&State]) -> Vec<usize> {
    let kept: Vec<usize> = (0..states.len())
        .filter(|&i| !(0..i).any(|j| states[j].counters == states[i].counters))
        .collect();
    kept.iter()
        .copied()
        .filter(|&i| {
            !kept
                .iter()
                .any(|&j| j != i && states[j].contains(states[i]))
        })
        .collect()
}

impl Database {
    fn backups_dir(&self) -> PathBuf {
        self.dir.join(BACKUPS_DIR)
    }

    /// Compares the local data with every valid copy in `<workspace>/data/`. Changes neither
    /// the local database nor the workspace folder.
    pub fn check_arrival(&mut self) -> Result<Arrival, DatabaseError> {
        self.current_check = None;
        let local = self.state()?;
        let parent = self.dir.join(SCRATCH);
        remove_stale(&parent, STALE);
        // Each check has a folder of its own, so another check of the same workspace (in
        // this or another process) never deletes the copies this one is about to load.
        let scratch = Scratch::create(&parent)?;

        let mut candidates = vec![Candidate {
            state: local.clone(),
            path: None,
        }];
        let mut problems = Vec::new();
        for (id, source) in copies_in(&self.ws.root.join("data"))? {
            let scratch_copy = scratch.path().join(format!("{id}.db"));
            let kind = match fs::copy(&source, &scratch_copy) {
                Err(e) => Some(CopyProblemKind::Unreadable(e.to_string())),
                Ok(_) => match review_copy(&scratch_copy, &self.ws) {
                    Ok(state) => {
                        candidates.push(Candidate {
                            state,
                            path: Some(scratch_copy.clone()),
                        });
                        None
                    }
                    Err(ReviewFailure::Damaged(detail)) => Some(CopyProblemKind::Damaged(detail)),
                    Err(ReviewFailure::NewerSchema(found)) => {
                        Some(CopyProblemKind::NewerSchema { found })
                    }
                    Err(ReviewFailure::OtherWorkspace) => Some(CopyProblemKind::OtherWorkspace),
                },
            };
            if let Some(kind) = kind {
                let _ = fs::remove_file(&scratch_copy);
                problems.push(CopyProblem {
                    device_id: id,
                    kind,
                });
            }
        }

        let states: Vec<&State> = candidates.iter().map(|c| &c.state).collect();
        let choices = maximal(&states);
        let status = match choices.as_slice() {
            [0] => ArrivalStatus::UpToDate,
            [only] => ArrivalStatus::Newer(candidates[*only].version()),
            many => {
                ArrivalStatus::Conflict(many.iter().map(|&i| candidates[i].version()).collect())
            }
        };
        let needs_publish =
            local.has_changes() && !candidates[1..].iter().any(|c| c.state.contains(&local));

        let check = NEXT_CHECK.fetch_add(1, Ordering::Relaxed);
        self.current_check = Some(check);
        Ok(Arrival {
            status,
            problems,
            needs_publish,
            check,
            local,
            candidates,
            choices,
            _scratch: scratch,
        })
    }

    /// The check must be the latest one and the local data must be as it was then.
    fn ensure_current(&self, arrival: &Arrival) -> Result<(), DatabaseError> {
        if self.current_check != Some(arrival.check) || self.state()? != arrival.local {
            return Err(DatabaseError::StaleArrival);
        }
        Ok(())
    }

    /// Loads the version at `index` of the status (`Newer` has only index 0), exactly the
    /// copy that was reviewed. What is replaced is backed up first; if a backup fails nothing
    /// is replaced. Returns the backup of the local data, if it had changes.
    ///
    /// Resolving a conflict joins the counters of all the versions and counts one more
    /// change, so the result contains them all and, if two computers resolve the same
    /// conflict separately, it is a conflict again.
    pub fn adopt(
        &mut self,
        arrival: &Arrival,
        index: usize,
    ) -> Result<Option<PathBuf>, DatabaseError> {
        let _lock = self.lock_for_loading()?;
        self.ensure_current(arrival)?;
        let choice = match &arrival.status {
            ArrivalStatus::UpToDate => return Err(DatabaseError::InvalidChoice),
            ArrivalStatus::Newer(_) if index == 0 => arrival.choices[0],
            ArrivalStatus::Newer(_) => return Err(DatabaseError::InvalidChoice),
            ArrivalStatus::Conflict(_) => *arrival
                .choices
                .get(index)
                .ok_or(DatabaseError::InvalidChoice)?,
        };
        let chosen = &arrival.candidates[choice];
        let Some(chosen_path) = &chosen.path else {
            self.keep_local_locked(arrival)?;
            return Ok(None);
        };
        let conflict = matches!(arrival.status, ArrivalStatus::Conflict(_));

        // Backups first: if one fails, nothing has been replaced.
        let mut batch = Batch::new(self.backups_dir())?;
        let local_backup = if arrival.local.has_changes() {
            let kind = if conflict { Kind::Conflict } else { Kind::Load };
            let tag = format!("local-{}", self.device.id);
            Some(batch.add_snapshot(&self.conn, kind, &tag)?)
        } else {
            None
        };
        if conflict {
            self.back_up_unchosen(arrival, choice, &mut batch)?;
        }

        // The scratch copy is what was shown; make sure it still is.
        let still = review_copy(chosen_path, &self.ws)
            .map_err(|_| DatabaseError::DamagedCopy("the checked copy changed".into()))?;
        if still != chosen.state {
            return Err(DatabaseError::DamagedCopy(
                "the checked copy changed".into(),
            ));
        }
        let mut source = Connection::open_with_flags(
            chosen_path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        source.pragma_update(None, "trusted_schema", false)?;
        if conflict {
            let all: Vec<&State> = arrival.candidates.iter().map(|c| &c.state).collect();
            let tx = source.transaction_with_behavior(TransactionBehavior::Immediate)?;
            merge_counters(&tx, &all)?;
            record_change(&tx, &self.device)?;
            tx.commit()?;
        }

        // One step: a cut leaves the old database or the new one, never a mix.
        {
            let backup = Backup::new(&source, &mut self.conn)?;
            backup.run_to_completion(i32::MAX, Duration::ZERO, None)?;
        }
        self.conn.pragma_update(None, "foreign_keys", true)?;
        let mode: String = self
            .conn
            .pragma_query_value(None, "journal_mode", |r| r.get(0))?;
        if mode != "wal" {
            return Err(DatabaseError::NotInWal);
        }
        // Closed first: Windows cannot delete a file that is open.
        drop(source);
        self.finish_resolution(batch);
        Ok(local_backup)
    }

    /// Keeps the local data in a conflict: backs up the other versions and joins the counters.
    pub fn keep_local(&mut self, arrival: &Arrival) -> Result<(), DatabaseError> {
        let _lock = self.lock_for_loading()?;
        self.keep_local_locked(arrival)
    }

    /// Takes the lock that keeps another process from changing the local data between the
    /// moment it is checked and the moment it is replaced. Whoever arrives second waits for
    /// the first and then finds the data changed (`ensure_current` says so); if the first
    /// takes too long it is out of date all the same, and checking again is the way out.
    fn lock_for_loading(&self) -> Result<Lock, DatabaseError> {
        Lock::wait_up_to(&self.dir.join(APPLY_LOCK), LOAD_WAIT)?.ok_or(DatabaseError::StaleArrival)
    }

    fn keep_local_locked(&mut self, arrival: &Arrival) -> Result<(), DatabaseError> {
        self.ensure_current(arrival)?;
        let ArrivalStatus::Conflict(_) = &arrival.status else {
            return Err(DatabaseError::InvalidChoice);
        };
        if !arrival.choices.contains(&0) {
            return Err(DatabaseError::InvalidChoice);
        }
        let mut batch = Batch::new(self.backups_dir())?;
        self.back_up_unchosen(arrival, 0, &mut batch)?;
        let all: Vec<&State> = arrival.candidates.iter().map(|c| &c.state).collect();
        self.apply_locked(|tx| merge_counters(tx, &all).map(|()| true))?;
        self.finish_resolution(batch);
        Ok(())
    }

    fn back_up_unchosen(
        &self,
        arrival: &Arrival,
        chosen: usize,
        batch: &mut Batch,
    ) -> Result<(), DatabaseError> {
        for &i in &arrival.choices {
            let candidate = &arrival.candidates[i];
            if i == chosen {
                continue;
            }
            if let Some(path) = &candidate.path {
                let tag = format!("other-{}", candidate.state.last_device);
                batch.add_copy(path, Kind::Conflict, &tag)?;
            }
        }
        Ok(())
    }

    fn finish_resolution(&mut self, batch: Batch) {
        self.current_check = None;
        batch.prune();
    }
}

/// `<uuid>.db` files in `dir`, by name. No folder is no copies; anything else is ignored.
fn copies_in(dir: &Path) -> io::Result<Vec<(Uuid, PathBuf)>> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut copies = BTreeMap::new();
    for entry in entries {
        let path = entry?.path();
        let Some(id) = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(".db"))
            .and_then(|stem| Uuid::parse_str(stem).ok().filter(|u| u.to_string() == stem))
        else {
            continue;
        };
        if path.is_file() {
            copies.insert(id, path);
        }
    }
    Ok(copies.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(counters: &[(u128, i64)]) -> State {
        State {
            workspace_id: Uuid::nil(),
            counters: counters
                .iter()
                .map(|(id, n)| (Uuid::from_u128(*id), *n))
                .collect(),
            names: BTreeMap::new(),
            last_device: Uuid::nil(),
            changed_at: 0,
        }
    }

    fn pick(states: &[State]) -> Vec<usize> {
        maximal(&states.iter().collect::<Vec<_>>())
    }

    #[test]
    fn a_local_without_changes_is_contained_in_every_copy() {
        assert_eq!(pick(&[state(&[]), state(&[(1, 2)])]), [1]);
        assert_eq!(pick(&[state(&[]), state(&[])]), [0]);
    }

    #[test]
    fn equal_versions_count_once_and_the_local_wins() {
        assert_eq!(pick(&[state(&[(1, 2)]), state(&[(1, 2)])]), [0]);
        assert_eq!(
            pick(&[state(&[(1, 1)]), state(&[(2, 1)]), state(&[(2, 1)])]),
            [0, 1]
        );
    }

    #[test]
    fn a_version_that_contains_the_others_is_the_only_one() {
        let states = [state(&[(1, 1)]), state(&[(1, 2)]), state(&[(1, 2), (2, 1)])];
        assert_eq!(pick(&states), [2]);
    }

    #[test]
    fn a_conflict_lists_only_versions_not_contained_in_another() {
        let states = [
            state(&[(1, 1)]),
            state(&[(1, 1), (2, 1)]),
            state(&[(1, 1), (3, 1)]),
            state(&[(1, 1)]),
        ];
        // The local is contained in both, so it is not shown.
        assert_eq!(pick(&states), [1, 2]);
    }
}
