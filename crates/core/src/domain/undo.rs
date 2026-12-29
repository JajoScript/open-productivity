// SPDX-License-Identifier: GPL-3.0-or-later

//! What it takes to take back an action. An [`Undo`] keeps the values from before and, where
//! they have to be compared, those the action left, only of what the action changed. It lives
//! in memory: nothing of it is saved. `Database::undo` runs it.

use crate::domain::group::GroupId;
use crate::domain::task::{Raw, RawDue, RawRule, TaskId};

/// How to take back one action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undo(pub(crate) Action);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Action {
    Completed {
        id: TaskId,
        completed_at: i64,
    },
    Reopened(Box<Reopened>),
    /// The progress as saved before and after, known or not.
    Progress {
        id: TaskId,
        before: String,
        after: String,
    },
    Deleted(Gone),
    Rescheduled(Vec<Moved>),
    Marked(Marked),
    StepDeleted(GoneStep),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reopened {
    pub(crate) id: TaskId,
    pub(crate) completed_at: i64,
    pub(crate) next_id: Option<TaskId>,
    /// Whether `next_id` pointed at a task that was there.
    pub(crate) next_was_there: bool,
    /// What the task had before, and what it has right after.
    pub(crate) rule: (RawRule, RawRule),
    pub(crate) due: RawDue,
    /// The progress it had and the one reopening left it with.
    pub(crate) progress: (String, String),
    /// The next task that reopening removed.
    pub(crate) next: Option<Gone>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Moved {
    pub(crate) id: TaskId,
    pub(crate) before: RawDue,
    pub(crate) after: RawDue,
}

/// The two marks of a task, `(urgent, important)`, before and after an action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Marked {
    pub(crate) id: TaskId,
    pub(crate) before: (bool, bool),
    pub(crate) after: (bool, bool),
}

/// A task that an action deleted, and where it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Gone {
    pub(crate) id: TaskId,
    pub(crate) deleted_at: i64,
    pub(crate) group: Option<GroupId>,
    pub(crate) position: i64,
    /// Its neighbours among the tasks of its group at that moment.
    pub(crate) before: Option<TaskId>,
    pub(crate) after: Option<TaskId>,
    /// The steps that were deleted along with it, not the ones deleted earlier.
    pub(crate) steps: Vec<TaskId>,
    /// Whether the task it pointed at as its next one was there.
    pub(crate) next_was_there: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GoneStep {
    pub(crate) id: TaskId,
    pub(crate) parent: TaskId,
    pub(crate) deleted_at: i64,
    pub(crate) position: i64,
    pub(crate) before: Option<TaskId>,
    pub(crate) after: Option<TaskId>,
}

/// What `Database::undo` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Undone {
    /// The tasks it put back (for a step, its task).
    Done(Vec<TaskId>),
    /// What the action changed was changed again since: nothing was touched.
    TooLate,
}

impl Undo {
    pub(crate) fn completed(id: TaskId, completed_at: i64) -> Undo {
        Undo(Action::Completed { id, completed_at })
    }

    /// `before` and `after` are the task as it was and as reopening left it; `next` is the
    /// task that reopening removed, if it did.
    pub(crate) fn reopened(
        id: TaskId,
        before: &Raw,
        after: &Raw,
        next_id: Option<TaskId>,
        next_was_there: bool,
        next: Option<Gone>,
    ) -> Option<Undo> {
        Some(Undo(Action::Reopened(Box::new(Reopened {
            id,
            completed_at: before.completed_at?,
            next_id,
            next_was_there,
            rule: (before.rule.clone(), after.rule.clone()),
            due: after.due.clone(),
            progress: (before.progress.clone(), after.progress.clone()),
            next,
        }))))
    }

    pub(crate) fn progressed(id: TaskId, before: String, after: String) -> Undo {
        Undo(Action::Progress { id, before, after })
    }

    pub(crate) fn deleted(gone: Gone) -> Undo {
        Undo(Action::Deleted(gone))
    }

    pub(crate) fn step_deleted(gone: GoneStep) -> Undo {
        Undo(Action::StepDeleted(gone))
    }

    /// `None` if the marks did not change.
    pub(crate) fn marked(id: TaskId, before: (bool, bool), after: (bool, bool)) -> Option<Undo> {
        (before != after).then_some(Undo(Action::Marked(Marked { id, before, after })))
    }

    /// `None` if nothing moved.
    pub(crate) fn rescheduled(moved: Vec<(TaskId, RawDue, RawDue)>) -> Option<Undo> {
        if moved.is_empty() {
            return None;
        }
        let moved = moved
            .into_iter()
            .map(|(id, before, after)| Moved { id, before, after })
            .collect();
        Some(Undo(Action::Rescheduled(moved)))
    }
}

pub(crate) fn neighbours(order: &[TaskId], id: &TaskId) -> (Option<TaskId>, Option<TaskId>) {
    let Some(at) = order.iter().position(|other| other == id) else {
        return (None, None);
    };
    (
        at.checked_sub(1).map(|i| order[i]),
        order.get(at + 1).copied(),
    )
}

/// Where among `order` (without the one that comes back) it goes: before the one that
/// followed it, else after the one that preceded it, else by the number it had.
pub(crate) fn index_in(
    order: &[TaskId],
    before: Option<TaskId>,
    after: Option<TaskId>,
    by_number: i64,
) -> usize {
    let find = |wanted: Option<TaskId>| wanted.and_then(|w| order.iter().position(|id| *id == w));
    find(after)
        .or_else(|| find(before).map(|i| i + 1))
        .unwrap_or_else(|| (by_number.max(0) as usize).min(order.len()))
}
