// SPDX-License-Identifier: GPL-3.0-or-later

//! Exporting the tasks: the name of the file, what reading them for it can say, and where the
//! proposed path goes. No window code, so it is tested directly.

use std::path::{Path, PathBuf};

use jiff::civil::Date;
use open_productivity_core::{Language, TasksExport, Workspace};

use super::cause::Cause;
use super::notices::Notice;
use super::{Screen, Session};
use crate::state::clock::Moment;

/// Characters a file name cannot have on Windows. Linux would take most of them, but a file
/// written here may be opened there.
const FORBIDDEN: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

/// The longest part of the name taken from the workspace's, in characters.
const NAME_PART: usize = 60;

/// `<workspace>-tareas-aaaa-mm-dd.json` (`-tasks-` in English), with nothing in the
/// workspace's name that a file name cannot have.
pub fn export_file_name(workspace: &str, day: Date, language: Language) -> String {
    let word = match language {
        Language::Es => "tareas",
        Language::En => "tasks",
    };
    let cleaned: String = workspace
        .chars()
        .filter(|c| !c.is_control() && !FORBIDDEN.contains(c))
        .take(NAME_PART)
        .collect();
    // Windows drops a trailing dot or space.
    let cleaned = cleaned.trim_matches(|c: char| c.is_whitespace() || c == '.');
    let name = if cleaned.is_empty() {
        "workspace"
    } else {
        cleaned
    };
    format!(
        "{name}-{word}-{:04}-{:02}-{:02}.json",
        day.year(),
        day.month(),
        day.day()
    )
}

/// Where the dialog opens and the typed path starts: the documents folder if there is one,
/// then the home folder.
pub fn export_folder(documents: Option<PathBuf>, home: Option<PathBuf>) -> Option<PathBuf> {
    [documents, home]
        .into_iter()
        .flatten()
        .find(|dir| dir.is_dir())
}

/// What the export is waiting for. Only one thing at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Idle,
    /// The system dialog is open.
    Dialog,
    /// The file is being written.
    Writing,
}

/// The state of the row in the settings.
#[derive(Debug, Default)]
pub struct Exporting {
    pub phase: Phase,
    /// The path is asked for in the row, because there is no dialog.
    pub field: bool,
    /// The file that exists and was named once: naming it again replaces it.
    pub replace: Option<PathBuf>,
    /// The workspace it started in, and a count that changes each time that is left, so an
    /// answer that arrives later knows it is not for this one.
    pub workspace: Option<String>,
    pub generation: u64,
}

impl Exporting {
    /// A second request does nothing while one is going on.
    pub fn busy(&self) -> bool {
        self.phase != Phase::Idle
    }

    /// Another workspace (or none) is on: whatever was asked belongs to the one before.
    pub fn follow(&mut self, workspace: Option<String>) {
        if self.workspace != workspace {
            *self = Exporting {
                workspace,
                generation: self.generation + 1,
                ..Exporting::default()
            };
        }
    }
}

impl Session {
    /// The open workspace.
    pub fn workspace(&self) -> Option<&Workspace> {
        match &self.screen {
            Screen::Workspace(ws) => Some(ws),
            _ => None,
        }
    }

    /// Everything the file will have, read at once. It is not a change: nothing is saved,
    /// counted or published. `None` without an open workspace.
    pub fn read_export(&mut self, now: &Moment) -> Option<Result<TasksExport, Cause>> {
        let ws = self.workspace()?.clone();
        let db = self.database.as_ref()?;
        Some(
            db.export_tasks(&ws, &now.zoned())
                .map_err(|e| Cause::ExportFailed(e.to_string())),
        )
    }

    /// What the person just did, so it floats at the bottom; out of the workspace, which is
    /// where that notice lives, it goes with the others.
    pub fn exported(&mut self, count: usize, path: &Path) {
        let notice = Notice::info(Cause::Exported {
            count,
            path: path.to_path_buf(),
        });
        // A failure of a try before is not news any more.
        self.notices.retain(|n| !n.cause.is_export_failure());
        if self.workspace().is_some() {
            self.show_toast(notice, false);
        } else {
            self.show(notice);
        }
    }

    pub fn export_failed(&mut self, cause: Cause) {
        // The one that went well before would say the opposite at the bottom.
        if matches!(self.toast(), Some(toast) if matches!(toast.notice.cause, Cause::Exported { .. }))
        {
            self.dismiss_toast();
        }
        self.show(Notice::error(cause));
    }
}

impl Moment {
    pub fn date(&self) -> Date {
        self.minute().0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day() -> Date {
        Date::constant(2026, 12, 29)
    }

    #[test]
    fn the_name_has_the_workspace_the_word_and_the_day_in_each_language() {
        assert_eq!(
            export_file_name("Personal", day(), Language::Es),
            "Personal-tareas-2026-12-29.json"
        );
        assert_eq!(
            export_file_name("Personal", day(), Language::En),
            "Personal-tasks-2026-12-29.json"
        );
        assert_eq!(
            export_file_name("Casa", Date::constant(2027, 1, 5), Language::Es),
            "Casa-tareas-2027-01-05.json"
        );
    }

    #[test]
    fn what_windows_does_not_allow_in_a_name_is_left_out() {
        for (given, kept) in [
            ("a/b\\c:d", "abcd"),
            ("¿Qué? <hoy> *|\"", "¿Qué hoy"),
            ("tab\there\nnew", "tabherenew"),
            ("  Mi casa. ", "Mi casa"),
            ("Niño 🍞", "Niño 🍞"),
        ] {
            assert_eq!(
                export_file_name(given, day(), Language::Es),
                format!("{kept}-tareas-2026-12-29.json")
            );
        }
    }

    #[test]
    fn a_name_that_leaves_nothing_is_called_workspace() {
        for given in ["", "///", " . ", "<>:"] {
            assert_eq!(
                export_file_name(given, day(), Language::En),
                "workspace-tasks-2026-12-29.json"
            );
        }
    }

    #[test]
    fn a_very_long_name_is_cut_by_letters_not_bytes() {
        let name = export_file_name(&"ñ".repeat(200), day(), Language::Es);
        assert_eq!(name.chars().filter(|c| *c == 'ñ').count(), NAME_PART);
    }

    #[test]
    fn the_folder_is_documents_then_home_and_only_if_it_exists() {
        let tmp = tempfile::tempdir().unwrap();
        let docs = tmp.path().join("Documents");
        let home = tmp.path().to_path_buf();
        assert_eq!(
            export_folder(Some(docs.clone()), Some(home.clone())),
            Some(home.clone())
        );
        std::fs::create_dir(&docs).unwrap();
        assert_eq!(
            export_folder(Some(docs.clone()), Some(home.clone())),
            Some(docs)
        );
        assert_eq!(export_folder(None, None), None);
    }
}
