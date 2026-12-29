// SPDX-License-Identifier: GPL-3.0-or-later

//! What the screens of the tasks have on the way: the parts and groups that fold, and the
//! rows that arrive and leave.

use std::collections::HashMap;

use gpui_kit::{App, SharedString, Window};
use open_productivity_core::{GroupId, TaskId};

use super::rows::Rows;
use super::tasks::{Face, Part};
use crate::design::transitions::{Fold, OPEN, Transition};

/// What a step that leaves is painted with.
pub(super) struct StepFace {
    pub title: SharedString,
    pub completed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum FoldKey {
    Overdue,
    Completed,
    Group(GroupId),
}

impl FoldKey {
    pub(super) fn of(part: Part) -> Option<Self> {
        match part {
            Part::Overdue => Some(Self::Overdue),
            Part::Completed => Some(Self::Completed),
            _ => None,
        }
    }
}

/// What the screens of the tasks have on the way.
#[derive(Default)]
pub(super) struct Motions {
    pub(super) detail: Transition,
    pub(super) panel: Transition,
    pub(super) picker: Transition,
    /// The box to write a task in one line.
    pub(super) quick: Transition,
    pub(super) menu: Transition,
    /// The group whose menu is open, or was until it began to leave.
    pub(super) menu_of: Option<GroupId>,
    pub(super) notices: Transition,
    folds: HashMap<FoldKey, Fold>,
    /// The rows of the list, the steps of the detail and the groups of the panel.
    pub(super) tasks: Rows<Part, TaskId, Face>,
    pub(super) steps: Rows<(), TaskId, StepFace>,
    pub(super) groups: Rows<(), GroupId, ()>,
}

impl Motions {
    /// A part or a group that is open or closed, as it is now.
    pub(super) fn fold(
        &mut self,
        key: FoldKey,
        open: bool,
        window: &mut Window,
        cx: &App,
    ) -> (f32, &Fold) {
        let fold = self.folds.entry(key).or_default();
        let value = fold.transition.toward(open, OPEN, window, cx);
        (value, fold)
    }

    /// The group opens with no movement: what takes the focus inside it is scrolled to at once,
    /// which needs its whole height.
    pub(super) fn unfold_at_once(&mut self, key: FoldKey) {
        self.folds.remove(&key);
    }

    #[cfg(test)]
    pub(super) fn folded(&self, key: FoldKey) -> f32 {
        self.folds
            .get(&key)
            .map_or(0., |fold| fold.transition.value())
    }

    /// Another list or module starts as it is.
    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }
}
