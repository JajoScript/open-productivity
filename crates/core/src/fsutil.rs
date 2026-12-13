// SPDX-License-Identifier: GPL-3.0-or-later

use std::fs;
use std::io::{self, Write};
use std::path::Path;

/// Writes to a sibling temp file and renames it over `path`, so readers never see a partial file.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
    let mut tmp_name = std::ffi::OsString::from(".");
    tmp_name.push(name);
    tmp_name.push(".tmp");
    let tmp = path.with_file_name(tmp_name);

    let result = (|| {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Removes what is in `dir` and was last changed more than `age` ago: leftovers of processes
/// that died. Anything newer may belong to a process that is still working. Failing to delete
/// loses nothing, so it is ignored.
pub(crate) fn remove_stale(dir: &Path, age: std::time::Duration) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let now = std::time::SystemTime::now();
    for entry in entries.filter_map(Result::ok) {
        let Ok(modified) = entry.metadata().and_then(|m| m.modified()) else {
            continue;
        };
        if now.duration_since(modified).is_ok_and(|old| old >= age) {
            let path = entry.path();
            if path.is_dir() {
                let _ = fs::remove_dir_all(&path);
            } else {
                let _ = fs::remove_file(&path);
            }
        }
    }
}

/// A folder of scratch files that belongs to whoever holds this, and is deleted (with what
/// is in it) when it is dropped; its parent too, if that is left empty. Close every file in
/// it first: Windows cannot delete what is open.
#[derive(Debug)]
pub(crate) struct Scratch {
    path: std::path::PathBuf,
}

impl Scratch {
    /// A new, empty folder `<parent>/<unique name>`. The name is short: Windows paths are
    /// limited to 260 characters, and the copies inside already have long names.
    pub fn create(parent: &Path) -> io::Result<Scratch> {
        // Another holder may remove the empty parent at any moment: that and a name already
        // taken are retried.
        // Windows answers "access denied" for a folder that is being deleted. A real
        // permission problem gives up after a few attempts.
        let retry = |e: &io::Error| {
            matches!(
                e.kind(),
                io::ErrorKind::AlreadyExists
                    | io::ErrorKind::NotFound
                    | io::ErrorKind::PermissionDenied
            )
        };
        for attempt in 0.. {
            if attempt > 0 {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            let name = format!("{:08x}", uuid::Uuid::now_v7().as_u128() as u32);
            let path = parent.join(name);
            match fs::create_dir_all(parent).and_then(|()| fs::create_dir(&path)) {
                Ok(()) => return Ok(Scratch { path }),
                Err(e) if attempt < 200 && retry(&e) => {}
                Err(e) => return Err(e),
            }
        }
        unreachable!()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
        if let Some(parent) = self.path.parent() {
            // Only if empty: other folders there belong to someone else.
            let _ = fs::remove_dir(parent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn stale_removes_only_what_is_old_enough() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("file"), "x").unwrap();
        fs::create_dir(tmp.path().join("dir")).unwrap();
        fs::write(tmp.path().join("dir").join("inner"), "x").unwrap();

        remove_stale(tmp.path(), Duration::from_secs(86_400));
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 2);
        remove_stale(tmp.path(), Duration::ZERO);
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
    }

    #[test]
    fn scratch_folders_made_and_dropped_at_the_same_time_never_fail() {
        let tmp = tempfile::tempdir().unwrap();
        let parent = tmp.path().join("p");
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    for _ in 0..1000 {
                        drop(Scratch::create(&parent).unwrap());
                    }
                });
            }
        });
        assert!(!parent.exists());
    }

    #[test]
    fn a_scratch_folder_is_unique_and_leaves_nothing_behind() {
        let tmp = tempfile::tempdir().unwrap();
        let parent = tmp.path().join("p");
        let (a, b) = (
            Scratch::create(&parent).unwrap(),
            Scratch::create(&parent).unwrap(),
        );
        assert_ne!(a.path(), b.path());
        fs::write(a.path().join("f"), "x").unwrap();
        drop(a);
        assert!(parent.exists(), "the other one is still there");
        assert!(b.path().exists());
        drop(b);
        assert!(!parent.exists());
    }
}
