// SPDX-License-Identifier: GPL-3.0-or-later

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::fsutil::write_atomic;

const MANIFEST: &str = "workspace.json";
const SUBDIRS: [&str; 3] = ["notes", "attachments", "data"];
const FORMAT: u32 = 1;
const FALLBACK_NAME: &str = "Workspace";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    pub id: Uuid,
    pub name: String,
    pub root: PathBuf,
}

#[derive(Debug)]
pub enum WorkspaceError {
    NotFound(PathBuf),
    /// `create` over a folder that holds other files.
    NotEmpty(PathBuf),
    NotAWorkspace(PathBuf),
    NewerFormat {
        found: u32,
        supported: u32,
    },
    /// `workspace.json` is unreadable.
    Invalid(String),
    Io(io::Error),
}

impl fmt::Display for WorkspaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(p) => write!(f, "folder not found: {}", p.display()),
            Self::NotEmpty(p) => write!(f, "folder is not empty: {}", p.display()),
            Self::NotAWorkspace(p) => write!(f, "not a workspace: {}", p.display()),
            Self::NewerFormat { found, supported } => write!(
                f,
                "workspace format {found} is newer than the supported format {supported}"
            ),
            Self::Invalid(msg) => write!(f, "invalid workspace.json: {msg}"),
            Self::Io(e) => write!(f, "I/O error: {e}"),
        }
    }
}

impl std::error::Error for WorkspaceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for WorkspaceError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    format: u32,
    // A string, not `Uuid`: uuid's serde feature is not an allowed dependency.
    id: String,
    name: String,
}

impl Workspace {
    /// Creates a workspace in `root`, or opens it if it already is one.
    ///
    /// A missing folder is created; an existing one must be empty. Nothing is written
    /// when it holds other files. `workspace.json` goes last, so a failed create never
    /// leaves something that looks like a valid workspace.
    pub fn create(root: &Path) -> Result<Workspace, WorkspaceError> {
        if root.join(MANIFEST).is_file() {
            return Workspace::open(root);
        }
        if root.exists() {
            if !root.is_dir() {
                return Err(WorkspaceError::NotEmpty(root.to_path_buf()));
            }
            if !is_blank(root)? {
                return Err(WorkspaceError::NotEmpty(root.to_path_buf()));
            }
        }

        fs::create_dir_all(root)?;
        for dir in SUBDIRS {
            fs::create_dir_all(root.join(dir))?;
        }
        let id = Uuid::now_v7();
        let manifest = Manifest {
            format: FORMAT,
            id: id.to_string(),
            name: default_name(root),
        };
        let json = serde_json::to_vec_pretty(&manifest).map_err(io::Error::from)?;
        write_atomic(&root.join(MANIFEST), &json)?;
        Ok(Workspace {
            id,
            name: manifest.name,
            root: root.to_path_buf(),
        })
    }

    /// Reads an existing workspace. Never writes to the folder.
    pub fn open(root: &Path) -> Result<Workspace, WorkspaceError> {
        if !root.is_dir() {
            return Err(WorkspaceError::NotFound(root.to_path_buf()));
        }
        let bytes = match fs::read(root.join(MANIFEST)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(WorkspaceError::NotAWorkspace(root.to_path_buf()));
            }
            Err(e) => return Err(e.into()),
        };
        let value: Value =
            serde_json::from_slice(&bytes).map_err(|e| WorkspaceError::Invalid(e.to_string()))?;
        // Checked before the other fields: a newer format may have changed them.
        let found = value
            .get("format")
            .and_then(Value::as_u64)
            .ok_or_else(|| WorkspaceError::Invalid("missing or invalid \"format\"".into()))?;
        let found = u32::try_from(found).unwrap_or(u32::MAX);
        if found > FORMAT {
            return Err(WorkspaceError::NewerFormat {
                found,
                supported: FORMAT,
            });
        }
        let manifest: Manifest =
            serde_json::from_value(value).map_err(|e| WorkspaceError::Invalid(e.to_string()))?;
        let id = Uuid::parse_str(&manifest.id)
            .map_err(|e| WorkspaceError::Invalid(format!("\"id\": {e}")))?;
        Ok(Workspace {
            id,
            name: manifest.name,
            root: root.to_path_buf(),
        })
    }
}

/// True when the folder has no entries other than empty `notes`, `attachments` or `data`
/// (what an interrupted create leaves behind).
fn is_blank(root: &Path) -> io::Result<bool> {
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let known = entry
            .file_name()
            .to_str()
            .is_some_and(|n| SUBDIRS.contains(&n));
        if !known || !entry.path().is_dir() || fs::read_dir(entry.path())?.next().is_some() {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Roots such as `/` or `C:\` have no folder name.
fn default_name(root: &Path) -> String {
    root.file_name()
        .map(|n| n.to_string_lossy().trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| FALLBACK_NAME.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(dir: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
        let mut out = Vec::new();
        fn walk(dir: &Path, out: &mut Vec<(PathBuf, Option<Vec<u8>>)>) {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    out.push((path.clone(), None));
                    walk(&path, out);
                } else {
                    let bytes = fs::read(&path).unwrap();
                    out.push((path, Some(bytes)));
                }
            }
        }
        walk(dir, &mut out);
        out.sort();
        out
    }

    fn write_manifest(root: &Path, json: &str) {
        fs::write(root.join(MANIFEST), json).unwrap();
    }

    #[test]
    fn create_in_missing_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("a/My Notes");
        let ws = Workspace::create(&root).unwrap();
        assert_eq!(ws.name, "My Notes");
        assert_eq!(ws.root, root);
        for dir in SUBDIRS {
            assert!(root.join(dir).is_dir());
        }
        assert_eq!(Workspace::open(&root).unwrap(), ws);
        let json: Value = serde_json::from_slice(&fs::read(root.join(MANIFEST)).unwrap()).unwrap();
        assert_eq!(json["format"], 1);
        assert_eq!(json["id"], ws.id.to_string());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 4);
    }

    #[test]
    fn create_in_empty_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = Workspace::create(tmp.path()).unwrap();
        assert!(tmp.path().join(MANIFEST).is_file());
        assert_eq!(Workspace::open(tmp.path()).unwrap().id, ws.id);
    }

    #[test]
    fn create_on_existing_workspace_opens_it_unchanged() {
        let tmp = tempfile::tempdir().unwrap();
        let first = Workspace::create(tmp.path()).unwrap();
        fs::remove_dir(tmp.path().join("notes")).unwrap();
        let before = snapshot(tmp.path());
        let second = Workspace::create(tmp.path()).unwrap();
        assert_eq!(first, second);
        assert_eq!(snapshot(tmp.path()), before);
    }

    #[test]
    fn create_with_other_files_writes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("report.txt"), "hello").unwrap();
        fs::create_dir(tmp.path().join("photos")).unwrap();
        let before = snapshot(tmp.path());
        assert!(matches!(
            Workspace::create(tmp.path()),
            Err(WorkspaceError::NotEmpty(_))
        ));
        assert_eq!(snapshot(tmp.path()), before);
    }

    #[test]
    fn create_over_a_file_is_not_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("file");
        fs::write(&file, "x").unwrap();
        assert!(matches!(
            Workspace::create(&file),
            Err(WorkspaceError::NotEmpty(_))
        ));
    }

    #[test]
    fn create_retries_after_an_interrupted_create() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir(tmp.path().join("notes")).unwrap();
        fs::create_dir(tmp.path().join("data")).unwrap();
        Workspace::create(tmp.path()).unwrap();
    }

    #[test]
    fn create_does_not_adopt_known_folders_that_hold_files() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir(tmp.path().join("notes")).unwrap();
        fs::write(tmp.path().join("notes/a.md"), "x").unwrap();
        assert!(matches!(
            Workspace::create(tmp.path()),
            Err(WorkspaceError::NotEmpty(_))
        ));
    }

    #[test]
    fn default_name_handles_roots_without_a_name() {
        assert_eq!(default_name(Path::new("/")), FALLBACK_NAME);
        assert_eq!(default_name(Path::new("")), FALLBACK_NAME);
        assert_eq!(default_name(Path::new("/home/me/Work")), "Work");
    }

    #[test]
    fn open_missing_folder() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(matches!(
            Workspace::open(&tmp.path().join("nope")),
            Err(WorkspaceError::NotFound(_))
        ));
    }

    #[test]
    fn open_folder_that_is_not_a_workspace_writes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("a.txt"), "x").unwrap();
        let before = snapshot(tmp.path());
        assert!(matches!(
            Workspace::open(tmp.path()),
            Err(WorkspaceError::NotAWorkspace(_))
        ));
        assert_eq!(snapshot(tmp.path()), before);
    }

    #[test]
    fn open_newer_format() {
        let tmp = tempfile::tempdir().unwrap();
        write_manifest(tmp.path(), r#"{"format": 2, "something": "else"}"#);
        let before = snapshot(tmp.path());
        match Workspace::open(tmp.path()) {
            Err(WorkspaceError::NewerFormat { found, supported }) => {
                assert_eq!((found, supported), (2, 1));
            }
            other => panic!("unexpected: {other:?}"),
        }
        assert_eq!(snapshot(tmp.path()), before);
    }

    #[test]
    fn open_unreadable_manifest() {
        let tmp = tempfile::tempdir().unwrap();
        for bad in [
            "",
            "{ nope",
            "[]",
            r#"{"id": "x"}"#,
            r#"{"format": 1, "id": "not-a-uuid", "name": "n"}"#,
            r#"{"format": 1}"#,
        ] {
            write_manifest(tmp.path(), bad);
            assert!(
                matches!(Workspace::open(tmp.path()), Err(WorkspaceError::Invalid(_))),
                "input: {bad}"
            );
        }
    }

    #[test]
    fn open_without_subfolders_is_fine_and_writes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = Workspace::create(tmp.path()).unwrap();
        for dir in SUBDIRS {
            fs::remove_dir(tmp.path().join(dir)).unwrap();
        }
        let before = snapshot(tmp.path());
        assert_eq!(Workspace::open(tmp.path()).unwrap(), ws);
        assert_eq!(snapshot(tmp.path()), before);
    }
}
