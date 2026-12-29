// SPDX-License-Identifier: GPL-3.0-or-later

use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::fsutil::write_atomic;

const FILE: &str = "device.json";
const FALLBACK_NAME: &str = "Computer";
const MAX_NAME_CHARS: usize = 100;

/// A computer that uses the application. `name` is for display, e.g. "Laptop (Linux)".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub id: Uuid,
    pub name: String,
}

#[derive(Serialize, Deserialize)]
struct Stored {
    // A string, not `Uuid`: uuid's serde feature is not an allowed dependency.
    id: String,
    system_name: String,
}

/// The id of this computer, created once and kept in `data_dir` (never in a workspace).
///
/// When the system name no longer matches the saved one (what happens on a cloned
/// computer), or the file is damaged, a new id is created: two computers with the same
/// id would overwrite each other's data.
pub fn this_device(data_dir: &Path) -> io::Result<Device> {
    device_named(data_dir, &read_system_name())
}

fn device_named(data_dir: &Path, system_name: &str) -> io::Result<Device> {
    let path = data_dir.join(FILE);
    let saved = match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice::<Stored>(&bytes)
            .ok()
            .filter(|s| s.system_name == system_name)
            .and_then(|s| Uuid::parse_str(&s.id).ok()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let id = match saved {
        Some(id) => id,
        None => {
            let id = Uuid::now_v7();
            let stored = Stored {
                id: id.to_string(),
                system_name: system_name.to_string(),
            };
            fs::create_dir_all(data_dir)?;
            let json = serde_json::to_vec_pretty(&stored).map_err(io::Error::from)?;
            write_atomic(&path, &json)?;
            id
        }
    };
    Ok(Device {
        id,
        name: format!("{system_name} ({})", platform_label()),
    })
}

fn platform_label() -> &'static str {
    if cfg!(windows) {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else {
        "Linux"
    }
}

fn read_system_name() -> String {
    let raw = if cfg!(windows) {
        std::env::var("COMPUTERNAME").ok()
    } else {
        fs::read_to_string("/proc/sys/kernel/hostname").ok()
    };
    clean_name(raw.as_deref())
}

fn clean_name(raw: Option<&str>) -> String {
    raw.map(str::trim)
        .filter(|n| !n.is_empty())
        .map(|n| n.chars().take(MAX_NAME_CHARS).collect())
        .unwrap_or_else(|| FALLBACK_NAME.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_id_is_created_once_and_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let first = device_named(&data, "Laptop").unwrap();
        let second = device_named(&data, "Laptop").unwrap();
        assert_eq!(first, second);
        assert!(first.name.starts_with("Laptop ("));
        assert!(first.name.ends_with(')'));
    }

    #[test]
    fn a_different_system_name_gets_a_new_id() {
        let tmp = tempfile::tempdir().unwrap();
        let first = device_named(tmp.path(), "Laptop").unwrap();
        let other = device_named(tmp.path(), "Desktop").unwrap();
        assert_ne!(first.id, other.id);
        // The new id is the one saved from now on.
        assert_eq!(device_named(tmp.path(), "Desktop").unwrap(), other);
    }

    #[test]
    fn a_damaged_file_gets_a_new_id() {
        let tmp = tempfile::tempdir().unwrap();
        let first = device_named(tmp.path(), "Laptop").unwrap();
        for junk in [
            &b""[..],
            b"{",
            b"{\"id\":\"nope\",\"system_name\":\"Laptop\"}",
        ] {
            fs::write(tmp.path().join(FILE), junk).unwrap();
            let again = device_named(tmp.path(), "Laptop").unwrap();
            assert_ne!(again.id, first.id);
            assert_eq!(device_named(tmp.path(), "Laptop").unwrap(), again);
        }
    }

    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean_name(Some(" box\n")), "box");
        assert_eq!(clean_name(Some("  \n")), FALLBACK_NAME);
        assert_eq!(clean_name(None), FALLBACK_NAME);
        assert_eq!(clean_name(Some(&"x".repeat(500))).chars().count(), 100);
    }

    #[test]
    fn this_device_works_on_the_real_system() {
        let tmp = tempfile::tempdir().unwrap();
        let device = this_device(tmp.path()).unwrap();
        assert_eq!(this_device(tmp.path()).unwrap(), device);
    }
}
