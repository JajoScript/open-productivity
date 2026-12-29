// SPDX-License-Identifier: GPL-3.0-or-later

//! What can be undone in this session, and the notice that floats at the bottom with what
//! the person just did.

use open_productivity_core::{TaskId, Undo, Undone};

use super::Session;
use super::cause::Cause;
use super::notices::{Notice, NoticeKind};
use crate::state::clock::Moment;

/// How many actions are kept. Older ones are forgotten.
pub const UNDO_LIMIT: usize = 20;

/// What was done, as much as it takes to say what was undone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Undoable {
    Completed(String),
    Reopened(String),
    Deleted(String),
    StepDeleted(String),
    Rescheduled(usize),
    Marked(String),
    Progressed(String),
}

pub(super) struct Entry {
    undo: Undo,
    what: Undoable,
}

/// The notice at the bottom. `seq` tells a new one from the one before, even if they say the
/// same; `undo` is whether its button undoes something.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    pub notice: Notice,
    pub seq: u64,
    pub undo: bool,
}

impl Session {
    pub fn toast(&self) -> Option<&Toast> {
        self.toast.as_ref()
    }

    pub fn dismiss_toast(&mut self) {
        self.toast = None;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    #[cfg(test)]
    pub fn undo_count(&self) -> usize {
        self.undo_stack.len()
    }

    pub(super) fn show_toast(&mut self, notice: Notice, undo: bool) {
        self.toast_count += 1;
        self.toast = Some(Toast {
            notice,
            seq: self.toast_count,
            undo,
        });
    }

    /// Keeps how to undo what was just done, and says it.
    pub(super) fn remember(&mut self, undo: Undo, what: Undoable, cause: Cause) {
        if self.undo_stack.len() == UNDO_LIMIT {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(Entry { undo, what });
        self.show_toast(
            Notice {
                kind: NoticeKind::Info,
                cause,
            },
            true,
        );
    }

    /// Another workspace or another version of it: what was done in the one before cannot
    /// be undone in this one.
    pub(super) fn forget_undo(&mut self) {
        self.undo_stack.clear();
        self.toast = None;
    }

    /// Undoes the last action. The tasks it brought back, which is none if it was too late
    /// (the notice says so) or if there was nothing to undo.
    pub fn undo_last(&mut self, now: &Moment) -> Vec<TaskId> {
        let Some(entry) = self.undo_stack.pop() else {
            return Vec::new();
        };
        let Some(db) = self.database.as_mut() else {
            return Vec::new();
        };
        match db.undo(entry.undo, &now.zoned()) {
            Ok(Undone::Done(ids)) => {
                self.task_saved();
                self.show(Notice::info(Cause::Undone(entry.what)));
                ids
            }
            Ok(Undone::TooLate) => {
                self.show(Notice::info(Cause::TooLate));
                Vec::new()
            }
            Err(e) => {
                self.task_failed(&e);
                Vec::new()
            }
        }
    }
}
