// SPDX-License-Identifier: GPL-3.0-or-later

//! Reads the source files and fails if the folders depend on each other the wrong way:
//! `domain` knows nothing of `storage`, `workspace`, SQLite or the disk, and `workspace`
//! does not use `storage`.

use std::fs;
use std::path::{Path, PathBuf};

/// A folder and what its files must not mention.
struct Rule {
    folder: &'static str,
    forbidden: &'static [&'static str],
}

const RULES: &[Rule] = &[
    Rule {
        folder: "domain",
        forbidden: &[
            "crate::storage",
            "crate::workspace",
            "rusqlite",
            "std::fs",
            "fs::",
        ],
    },
    Rule {
        folder: "workspace",
        forbidden: &["crate::storage"],
    },
];

/// Allowed uses: (file, forbidden text, why).
const EXCEPTIONS: &[(&str, &str, &str)] = &[
    (
        "domain/task.rs",
        "rusqlite",
        "`TaskError::Sqlite` carries the database error, and the application matches on it",
    ),
    (
        "domain/group.rs",
        "rusqlite",
        "`GroupError::Sqlite` carries the database error, and the application matches on it",
    ),
];

fn rust_files(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

/// The lines of code of a file, without comments.
fn code_of(path: &Path) -> String {
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn folders_depend_on_each_other_in_one_direction() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut broken = Vec::new();
    let mut used = vec![false; EXCEPTIONS.len()];
    for rule in RULES {
        let mut files = Vec::new();
        rust_files(&src.join(rule.folder), &mut files);
        assert!(!files.is_empty(), "no files in {}", rule.folder);
        for file in files {
            let name = file
                .strip_prefix(&src)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let code = code_of(&file);
            for text in rule.forbidden {
                if !code.contains(text) {
                    continue;
                }
                match EXCEPTIONS
                    .iter()
                    .position(|(f, t, _)| *f == name && t == text)
                {
                    Some(i) => used[i] = true,
                    None => broken.push(format!("{name} uses `{text}`")),
                }
            }
        }
    }
    assert!(
        broken.is_empty(),
        "wrong dependencies:\n{}",
        broken.join("\n")
    );
    for (i, (file, text, _)) in EXCEPTIONS.iter().enumerate() {
        assert!(
            used[i],
            "{file} no longer uses `{text}`: remove its exception"
        );
    }
}
