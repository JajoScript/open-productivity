// SPDX-License-Identifier: GPL-3.0-or-later

//! Locks between processes (and between connections of one process), on a file in the local
//! folder of the workspace. The system drops them when the holder dies, so a crash never
//! leaves one behind.
//!
//! Two locks exist, `publish.lock` and `apply.lock`, and no code takes both at once, so
//! they cannot block each other. Each is taken before any SQLite lock, never after.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

/// Held until dropped (closing the file releases it).
#[derive(Debug)]
pub(in crate::storage) struct Lock {
    _file: File,
}

fn open(path: &Path) -> io::Result<File> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
}

impl Lock {
    /// Waits as long as it takes.
    pub fn wait(path: &Path) -> io::Result<Lock> {
        let file = open(path)?;
        file.lock()?;
        Ok(Lock { _file: file })
    }

    /// `None` if someone else holds it.
    pub fn try_take(path: &Path) -> io::Result<Option<Lock>> {
        let file = open(path)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Lock { _file: file })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(e),
        }
    }

    /// Waits up to `limit`; `None` if it was not released by then.
    pub fn wait_up_to(path: &Path, limit: Duration) -> io::Result<Option<Lock>> {
        let start = Instant::now();
        loop {
            if let Some(lock) = Lock::try_take(path)? {
                return Ok(Some(lock));
            }
            if start.elapsed() >= limit {
                return Ok(None);
            }
            thread::sleep(Duration::from_millis(5));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lock_is_exclusive_until_dropped_even_in_one_process() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("sub").join("x.lock");
        let first = Lock::try_take(&path).unwrap().expect("free");
        assert!(Lock::try_take(&path).unwrap().is_none());
        assert!(
            Lock::wait_up_to(&path, Duration::from_millis(20))
                .unwrap()
                .is_none()
        );
        drop(first);
        assert!(Lock::try_take(&path).unwrap().is_some());
    }
}
