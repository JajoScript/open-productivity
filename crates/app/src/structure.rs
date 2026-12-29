// SPDX-License-Identifier: GPL-3.0-or-later

//! The rule of dependencies between the folders of the application, checked by reading the
//! `crate::` and `super::` paths of every file:
//!
//! - `screens` and `app` may use everything.
//! - `components` only uses `design` and `text`.
//! - `design` and `text` do not use `components`, `screens` or `app`.
//! - `state` does not use `components`, `screens` or `design`.

use std::fs;
use std::path::{Path, PathBuf};

/// What each folder may not use.
const FORBIDDEN: &[(&str, &[&str])] = &[
    ("design", &["components", "screens", "app"]),
    ("text", &["components", "screens", "app"]),
    ("state", &["components", "screens", "design"]),
    ("components", &["state", "screens", "app"]),
];

/// Places where the rule is broken on purpose: the file, the folder it uses and why.
const EXCEPTIONS: &[(&str, &str, &str)] = &[];

fn sources(dir: &Path, into: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, into);
        } else if path.extension().is_some_and(|e| e == "rs") {
            into.push(path);
        }
    }
}

/// The first name of the paths that follow `prefix` in `code`: with `crate::{a::b, c}` it is
/// `a` and `c`.
fn first_names(code: &str, prefix: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = code;
    while let Some(at) = rest.find(prefix) {
        let before = rest[..at].chars().next_back();
        rest = &rest[at + prefix.len()..];
        if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
            continue;
        }
        if let Some(group) = rest.strip_prefix('{') {
            let mut depth = 0;
            let mut item = String::new();
            for c in group.chars() {
                match c {
                    '{' => depth += 1,
                    '}' if depth == 0 => break,
                    '}' => depth -= 1,
                    _ => {}
                }
                if c == ',' && depth == 0 {
                    names.push(std::mem::take(&mut item));
                } else {
                    item.push(c);
                }
            }
            names.push(item);
        } else {
            names.push(rest.to_string());
        }
    }
    names
        .into_iter()
        .map(|n| {
            n.trim()
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect::<String>()
        })
        .filter(|n| !n.is_empty())
        .collect()
}

/// The folders a file uses. `parent` is the folder `super::` names, empty at the root.
fn uses(source: &str, parent: &str) -> Vec<String> {
    let mut found = Vec::new();
    // `super::` is only the folder's when it is not inside a module of the same file.
    let mut nested = false;
    for line in source.lines() {
        let code = line.split("//").next().unwrap();
        if code.starts_with("mod ") && code.trim_end().ends_with('{') {
            nested = true;
        } else if code.starts_with('}') {
            nested = false;
        }
        found.extend(first_names(code, "crate::"));
        if !nested {
            if parent.is_empty() {
                found.extend(first_names(code, "super::"));
            } else if !first_names(code, "super::").is_empty() {
                found.push(parent.to_string());
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

/// The folders each file uses and may not.
fn breaks() -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&root, &mut files);
    let mut broken = Vec::new();
    for file in files {
        let relative = file.strip_prefix(&root).unwrap();
        let name = relative.to_str().unwrap().replace('\\', "/");
        let area = name
            .split('/')
            .next()
            .unwrap()
            .trim_end_matches(".rs")
            .to_string();
        let Some((_, forbidden)) = FORBIDDEN.iter().find(|(a, _)| *a == area) else {
            continue;
        };
        // The folder of the module that `super::` names, if it is not the root.
        let parent = relative
            .parent()
            .and_then(|p| p.components().next())
            .map(|c| c.as_os_str().to_str().unwrap().to_string())
            .unwrap_or_default();
        let source = fs::read_to_string(&file).unwrap();
        for used in uses(&source, &parent) {
            let excused = EXCEPTIONS.iter().any(|(f, u, _)| *f == name && *u == used);
            if forbidden.contains(&used.as_str()) && !excused {
                broken.push(format!("{name} uses {used}, and {area} may not"));
            }
        }
    }
    broken
}

#[test]
fn the_folders_only_use_what_the_rule_of_dependencies_lets_them() {
    let broken = breaks();
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}

#[test]
fn every_exception_is_still_needed() {
    let still_uses = |file: &str, used: &str| {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let source = fs::read_to_string(root.join(file)).unwrap();
        let parent = Path::new(file)
            .parent()
            .and_then(|p| p.components().next())
            .map(|c| c.as_os_str().to_str().unwrap().to_string())
            .unwrap_or_default();
        uses(&source, &parent).iter().any(|u| u == used)
    };
    for (file, used, reason) in EXCEPTIONS {
        assert!(!reason.is_empty(), "{file}: an exception says why");
        assert!(
            still_uses(file, used),
            "{file} no longer uses {used}: remove the exception"
        );
    }
}

#[test]
fn the_reader_of_paths_finds_the_first_name_of_each() {
    assert_eq!(
        first_names("use crate::{a::b, c, d::{e, f}};", "crate::"),
        ["a", "c", "d"]
    );
    assert_eq!(first_names("use crate::text::Datum;", "crate::"), ["text"]);
    assert_eq!(
        first_names("use not_crate::text;", "crate::"),
        Vec::<String>::new()
    );
    assert_eq!(first_names("super::parts::x()", "super::"), ["parts"]);
}

#[test]
fn a_file_that_breaks_the_rule_is_found() {
    assert_eq!(
        uses("use crate::screens::tasks::list;\nuse crate::text;\n", ""),
        ["screens", "text"]
    );
    assert_eq!(uses("use super::AppView;\n", "components"), ["components"]);
    // Inside a module of the file, `super` is the file.
    assert!(uses("mod tests {\n    use super::*;\n}\n", "components").is_empty());
}
