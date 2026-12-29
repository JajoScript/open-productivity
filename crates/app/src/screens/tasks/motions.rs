// SPDX-License-Identifier: GPL-3.0-or-later

//! What the screens of the tasks have on the way: the parts and groups that fold, and the
//! rows that arrive and leave.

use std::collections::HashMap;

use gpui_kit::{App, SharedString, Window};
use open_productivity_core::{GroupId, TaskId};

use crate::design::transitions::{Fold, OPEN, Transition};
use crate::screens::tasks::list::{Face, Part};
use crate::screens::tasks::rows::Rows;

/// What a step that leaves is painted with.
pub(crate) struct StepFace {
    pub title: SharedString,
    pub completed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum FoldKey {
    Overdue,
    Completed,
    Group(GroupId),
}

impl FoldKey {
    pub(crate) fn of(part: Part) -> Option<Self> {
        match part {
            Part::Overdue => Some(Self::Overdue),
            Part::Completed => Some(Self::Completed),
            _ => None,
        }
    }
}

/// What the screens of the tasks have on the way.
#[derive(Default)]
pub(crate) struct Motions {
    pub(crate) detail: Transition,
    pub(crate) panel: Transition,
    pub(crate) picker: Transition,
    /// The box to write a task in one line.
    pub(crate) quick: Transition,
    /// The palette of commands.
    pub(crate) palette: Transition,
    /// The box to search the tasks.
    pub(crate) search: Transition,
    pub(crate) menu: Transition,
    /// The group whose menu is open, or was until it began to leave.
    pub(crate) menu_of: Option<GroupId>,
    pub(crate) notices: Transition,
    /// The notice at the bottom.
    pub(crate) toast: Transition,
    folds: HashMap<FoldKey, Fold>,
    /// The rows of the list, the steps of the detail and the groups of the panel.
    pub(crate) tasks: Rows<Part, TaskId, Face>,
    pub(crate) steps: Rows<(), TaskId, StepFace>,
    pub(crate) groups: Rows<(), GroupId, ()>,
}

impl Motions {
    /// A part or a group that is open or closed, as it is now.
    pub(crate) fn fold(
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
    pub(crate) fn unfold_at_once(&mut self, key: FoldKey) {
        self.folds.remove(&key);
    }

    #[cfg(test)]
    pub(crate) fn folded(&self, key: FoldKey) -> f32 {
        self.folds
            .get(&key)
            .map_or(0., |fold| fold.transition.value())
    }

    /// Another list or module starts as it is.
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }
}
