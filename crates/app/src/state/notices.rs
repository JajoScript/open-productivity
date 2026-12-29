// SPDX-License-Identifier: GPL-3.0-or-later

//! What the application tells the person, and the places where a notice replaces another.

use open_productivity_core::{CopyProblem, Language};

use super::Session;
use super::cause::Cause;
use crate::text;

/// What a notice is about. A new notice replaces the ones of its own kind and no other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Slot {
    General,
    /// What the check of the copies found when the workspace was opened.
    Arrival,
    /// The last publication failed.
    Publish,
    /// What completing a task that repeats said, or creating one; any change to a task or
    /// going elsewhere makes it obsolete.
    Completion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    Error,
    Warning,
    /// Something that happened and needs no action.
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub kind: NoticeKind,
    pub cause: Cause,
}

impl Notice {
    pub(super) fn error(cause: Cause) -> Self {
        Notice {
            kind: NoticeKind::Error,
            cause,
        }
    }

    pub(super) fn warning(cause: Cause) -> Self {
        Notice {
            kind: NoticeKind::Warning,
            cause,
        }
    }

    pub(super) fn info(cause: Cause) -> Self {
        Notice {
            kind: NoticeKind::Info,
            cause,
        }
    }

    pub fn text(&self, language: Language) -> String {
        text::cause(language, &self.cause)
    }
}

impl Session {
    pub fn notices(&self) -> &[Notice] {
        &self.notices
    }

    /// The first notice, for tests that expect only one.
    #[cfg(test)]
    pub fn notice(&self) -> Option<&Notice> {
        self.notices.first()
    }

    /// Replaces the notices of the same kind as this one.
    pub(super) fn show(&mut self, notice: Notice) {
        let slot = notice.cause.slot();
        self.notices.retain(|n| n.cause.slot() != slot);
        self.notices.push(notice);
    }

    pub(super) fn clear(&mut self, slot: Slot) {
        self.notices.retain(|n| n.cause.slot() != slot);
    }

    /// Drops a failed-save notice, and only that kind.
    pub(super) fn clear_save_failure(&mut self) {
        self.notices.retain(|n| !n.cause.is_save_failure());
    }

    /// What the check of the copies found. A copy that was ignored is told whatever else
    /// happened; several are one sentence with their number.
    pub(super) fn show_arrival(&mut self, loaded: Option<Notice>, problems: &[CopyProblem]) {
        self.clear(Slot::Arrival);
        self.notices.extend(loaded);
        for problem in problems {
            eprintln!(
                "{}: copy data/{}.db ignored: {:?}",
                text::APP_TITLE,
                problem.device_id,
                problem.kind
            );
        }
        match problems {
            [] => {}
            [one] => self.notices.push(Notice::warning(Cause::from(one))),
            many => self
                .notices
                .push(Notice::warning(Cause::CopyProblems { count: many.len() })),
        }
    }
}

impl Session {
    /// The native picker could not start (not the user cancelling). The technical detail
    /// is the caller's to log; the screen only asks for a typed path.
    pub fn picker_failed(&mut self) {
        self.show(Notice::warning(Cause::PickerFailed));
    }

    /// Shows a problem with the typed path, as the picker flow would show it.
    pub fn path_error(&mut self, cause: Cause) {
        self.show(Notice::error(cause));
    }
}
