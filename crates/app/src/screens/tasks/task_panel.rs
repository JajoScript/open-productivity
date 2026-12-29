// SPDX-License-Identifier: GPL-3.0-or-later

//! The panel of the tasks: the fixed lists and, under them, the groups as a tree. It stays
//! beside the list where there is room, and opens over it where there is not. Groups are
//! made, renamed and deleted here.

mod draw;

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    Bounds, Context, ElementId, Entity, FocusHandle, Focusable as _, KeyDownEvent, Pixels,
    ScrollHandle, Subscription, Window,
};

use open_productivity_core::{GroupError, GroupId};

use crate::app::view::AppView;
use crate::design::scale::*;
use crate::design::ticks::Epoch;
use crate::design::transitions;
use crate::screens::tasks::motions::FoldKey;
use crate::state::{Section, TaskList};
use crate::text;

/// The icons of the lists, written here: the ones the application carries do not have them.
macro_rules! icon {
    ($shapes:literal) => {
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3">"#,
            $shapes,
            "</svg>"
        )
        .as_bytes()
    };
}

pub(crate) const GROUP_ICON: &[u8] = icon!(r#"<path d="M1.5 3h5l1.5 2h6.5v8.5h-13z"/>"#);

/// The corner and the arrow of what hangs from something.
pub(crate) const SUBGROUP_ICON: &[u8] = icon!(r#"<path d="M4 2v7.5h8M10 7.5l2 2-2 2"/>"#);

const RENAME_ICON: &[u8] = icon!(r#"<path d="M2.5 13.5h3l8-8-3-3-8 8z"/>"#);

const TRASH_ICON: &[u8] = icon!(r#"<path d="M2.5 4h11M6 4V2h4v2M4 4l.8 10.5h6.4L12 4"/>"#);

/// Lines with their marks: the tasks, and all of them.
pub(crate) const LINES_ICON: &[u8] =
    icon!(r#"<path d="M5.5 3.5h9M5.5 8h9M5.5 12.5h9M1.5 3.5h1.5M1.5 8h1.5M1.5 12.5h1.5"/>"#);

/// A calendar with a day.
pub(crate) const TODAY_ICON: &[u8] = icon!(
    r#"<rect x="1.5" y="3" width="13" height="11.5"/><path d="M1.5 6.5h13M5 1.5v3M11 1.5v3"/><rect x="6" y="9" width="4" height="3"/>"#
);

pub(crate) const INBOX_ICON: &[u8] =
    icon!(r#"<path d="M1.5 9.5 3.5 2.5h9l2 7V14h-13z"/><path d="M1.5 9.5h4l1 2h3l1-2h4"/>"#);

pub(crate) const SCHEDULED_ICON: &[u8] = icon!(
    r#"<rect x="1.5" y="3" width="13" height="11.5"/><path d="M1.5 6.5h13M5 1.5v3M11 1.5v3M4.5 9.5h2M9.5 9.5h2M4.5 12h2"/>"#
);

pub(crate) struct PanelState {
    /// The panel is open over the list, where it does not fit beside it.
    pub overlay: bool,
    /// On the panel itself, to know whether the focus is in it.
    pub focus: FocusHandle,
    /// The button that opens it.
    pub button: FocusHandle,
    /// The fixed lists, in the order of `TaskList::ALL`.
    lists: [FocusHandle; 4],
    pub scroll: ScrollHandle,
    /// "New group".
    new_button: FocusHandle,
    /// The row of each group and the button of its menu.
    groups: HashMap<GroupId, GroupFocus>,
    /// The group whose menu is open.
    pub menu: Option<GroupId>,
    menu_focus: FocusHandle,
    /// New subgroup, rename, move into or out of a group, and delete.
    pub(crate) menu_items: [FocusHandle; 4],
    /// Where the button of the open menu was drawn.
    more_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// Where the open menu was drawn: it may reach beyond the panel.
    menu_bounds: Rc<Cell<Bounds<Pixels>>>,
    edit: Option<GroupEdit>,
    /// The group that is asked about before it is deleted.
    deleting: Option<GroupId>,
    cancel: FocusHandle,
    _left: [Subscription; 2],
}

#[derive(Clone)]
pub(crate) struct GroupFocus {
    pub row: FocusHandle,
    more: FocusHandle,
}

#[derive(Clone, Copy, PartialEq)]
enum Target {
    /// A new group under `parent`.
    New(Option<GroupId>),
    Rename(GroupId),
}

/// Where a group can go without the pointer: into the one above it, or out of its parent.
#[derive(Clone, Copy)]
enum Nesting {
    Into(GroupId),
    OutOf(GroupId),
}

/// The row where the name of a group is written.
struct GroupEdit {
    target: Target,
    input: Entity<InputState>,
    /// Why the name was refused.
    error: Option<&'static str>,
    _subscription: Subscription,
}

impl PanelState {
    pub fn new(window: &mut Window, cx: &mut Context<AppView>) -> Self {
        let focus = cx.focus_handle();
        // Tab or a click took the focus somewhere else: nothing is left covering it.
        let left = cx.on_focus_out(&focus, window, |this, _, window, cx| {
            // Leaving the window is not leaving the panel, where a name may be half written.
            if this.panel.overlay && window.is_window_active() {
                this.close_panel(cx);
            }
        });
        let menu_focus = cx.focus_handle();
        let menu_left = cx.on_focus_out(&menu_focus, window, |this, _, window, cx| {
            // A press on its button closes it there.
            if window.is_window_active() && !this.pressing_more(window) {
                this.close_menu(cx);
            }
        });
        Self {
            overlay: false,
            focus,
            button: cx.focus_handle().tab_stop(true),
            lists: std::array::from_fn(|_| cx.focus_handle()),
            scroll: ScrollHandle::default(),
            new_button: cx.focus_handle().tab_stop(true),
            groups: HashMap::new(),
            menu: None,
            menu_focus,
            menu_items: std::array::from_fn(|_| cx.focus_handle()),
            more_bounds: Rc::default(),
            menu_bounds: Rc::default(),
            edit: None,
            deleting: None,
            cancel: cx.focus_handle().tab_stop(true),
            _left: [left, menu_left],
        }
    }
}

pub(crate) fn group_row_id(id: GroupId) -> ElementId {
    ElementId::Name(format!("group-{id}").into())
}

pub(crate) fn group_more_id(id: GroupId) -> ElementId {
    ElementId::Name(format!("group-more-{id}").into())
}

pub(crate) fn group_chevron_id(id: GroupId) -> ElementId {
    ElementId::Name(format!("group-chevron-{id}").into())
}

impl AppView {
    fn open_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panel.overlay = true;
        let current = TaskList::ALL.iter().position(|&list| list == self.list());
        self.panel.lists[current.unwrap_or(0)].focus(window, cx);
        cx.notify();
    }

    /// The focus goes back to the button that opened it, when the screen is drawn.
    pub(crate) fn close_panel(&mut self, cx: &mut Context<Self>) {
        self.panel.overlay = false;
        self.reset_panel();
        cx.notify();
    }

    /// Drops the menu, the name being written and the question, without moving the focus.
    pub(crate) fn reset_panel(&mut self) {
        self.panel.menu = None;
        self.panel.edit = None;
        self.panel.deleting = None;
    }

    /// Esc on what the panel has open, the innermost first. `false` if it had nothing.
    pub(crate) fn escape_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.panel.menu.is_some() {
            self.leave_menu(window, cx);
        } else if self
            .panel
            .edit
            .as_ref()
            // Elsewhere, Esc is for what has the focus, and what was written stays.
            .is_some_and(|edit| edit.input.focus_handle(cx).is_focused(window))
        {
            self.cancel_edit(window, cx);
        } else if self.panel.deleting.is_some() {
            self.cancel_delete_group(window, cx);
        } else if self.panel.overlay {
            self.close_panel(cx);
        } else {
            return false;
        }
        true
    }

    pub(crate) fn is_deleting(&self) -> bool {
        self.panel.deleting.is_some()
    }

    pub(crate) fn group_focus(&mut self, id: GroupId, cx: &mut Context<Self>) -> GroupFocus {
        self.panel
            .groups
            .entry(id)
            .or_insert_with(|| GroupFocus {
                row: cx.focus_handle().tab_stop(true),
                more: cx.focus_handle().tab_stop(true),
            })
            .clone()
    }

    fn focus_group(&mut self, id: GroupId, window: &mut Window, cx: &mut Context<Self>) {
        self.group_focus(id, cx).row.focus(window, cx);
        cx.notify();
    }

    /// The groups right under `parent`, in order.
    fn children(&self, parent: Option<GroupId>) -> Vec<GroupId> {
        self.session
            .groups()
            .iter()
            .filter(|group| group.parent == parent)
            .map(|group| group.id)
            .collect()
    }

    /// The groups the tree shows, from top to bottom.
    fn shown_groups(&self) -> Vec<GroupId> {
        let mut shown = Vec::new();
        for top in self.children(None) {
            shown.push(top);
            if self.session.is_expanded(top) {
                shown.extend(self.children(Some(top)));
            }
        }
        shown
    }

    fn set_expanded(
        &mut self,
        id: GroupId,
        expanded: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.session.set_expanded(id, expanded);
        // A name being written under it goes out of sight.
        let hidden = !expanded
            && self
                .panel
                .edit
                .as_ref()
                .is_some_and(|edit| match edit.target {
                    Target::New(parent) => parent == Some(id),
                    Target::Rename(child) => {
                        self.session.group(child).and_then(|group| group.parent) == Some(id)
                    }
                });
        if hidden {
            self.panel.edit = None;
            self.focus_group(id, window, cx);
        }
        cx.notify();
    }

    fn key_on_group(
        &mut self,
        id: GroupId,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let modifiers = &event.keystroke.modifiers;
        if (key == "f10" && modifiers.shift) || (key == "menu" && !modifiers.modified()) {
            cx.stop_propagation();
            self.open_menu(id, window, cx);
            return;
        }
        if modifiers.alt && !modifiers.control && !modifiers.shift && !modifiers.platform {
            if matches!(key, "up" | "down") {
                cx.stop_propagation();
                self.move_group_by(id, key == "down", cx);
            } else if matches!(key, "left" | "right") {
                cx.stop_propagation();
                let out = key == "left";
                if self
                    .nesting(id)
                    .is_some_and(|to| matches!(to, Nesting::OutOf(_)) == out)
                {
                    self.renest(id, window, cx);
                }
            }
            return;
        }
        if modifiers.modified() {
            return;
        }
        let shown = self.shown_groups();
        let Some(at) = shown.iter().position(|&other| other == id) else {
            return;
        };
        let children = self.children(Some(id));
        let expanded = self.session.is_expanded(id);
        let parent = self.session.group(id).and_then(|group| group.parent);
        let target = match key {
            "up" => at.checked_sub(1).map(|at| shown[at]),
            "down" => shown.get(at + 1).copied(),
            "left" if expanded && !children.is_empty() => {
                self.set_expanded(id, false, window, cx);
                None
            }
            "left" => parent,
            "right" if !expanded && !children.is_empty() => {
                self.set_expanded(id, true, window, cx);
                None
            }
            "right" => children.first().copied(),
            "f2" => {
                self.start_edit(Target::Rename(id), window, cx);
                None
            }
            _ => return,
        };
        cx.stop_propagation();
        if let Some(target) = target {
            self.focus_group(target, window, cx);
        }
    }

    /// Among its siblings. The focus stays on it, and where it is now is announced.
    fn move_group_by(&mut self, id: GroupId, down: bool, cx: &mut Context<Self>) {
        let Some(group) = self.session.group(id).cloned() else {
            return;
        };
        let siblings = self.children(group.parent);
        let Some(at) = siblings.iter().position(|&other| other == id) else {
            return;
        };
        let to = if down { at + 1 } else { at.wrapping_sub(1) };
        if to >= siblings.len() {
            return;
        }
        if self.session.move_group(id, group.parent, to) {
            self.announce_move(&group.name, to, siblings.len());
        }
        self.changed(cx);
        cx.notify();
    }

    /// A subgroup can only go out, and a group without subgroups under the one above it.
    fn nesting(&self, id: GroupId) -> Option<Nesting> {
        if let Some(parent) = self.session.group(id)?.parent {
            return Some(Nesting::OutOf(parent));
        }
        if !self.children(Some(id)).is_empty() {
            return None;
        }
        let tops = self.children(None);
        let at = tops.iter().position(|&other| other == id)?;
        at.checked_sub(1).map(|above| Nesting::Into(tops[above]))
    }

    /// Into the group above, at its end, or out of its parent, right after it.
    fn renest(&mut self, id: GroupId, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(to), Some(group)) = (self.nesting(id), self.session.group(id).cloned()) else {
            return;
        };
        let (parent, index) = match to {
            Nesting::Into(above) => (Some(above), self.children(Some(above)).len()),
            Nesting::OutOf(parent) => {
                let tops = self.children(None);
                let after = tops.iter().position(|&top| top == parent);
                (None, after.map_or(tops.len(), |at| at + 1))
            }
        };
        if self.session.move_group(id, parent, index) {
            if let Some(parent) = parent {
                self.session.set_expanded(parent, true);
                self.motions.unfold_at_once(FoldKey::Group(parent));
            }
            self.announce_move(&group.name, index, self.children(parent).len());
        }
        self.focus_group(id, window, cx);
        self.changed(cx);
    }

    /// The items the menu of a group has, by their place in `menu_items`.
    fn menu_shown(&self, id: GroupId) -> Vec<usize> {
        let nested = self
            .session
            .group(id)
            .is_some_and(|group| group.parent.is_some());
        [
            (!nested).then_some(0),
            Some(1),
            self.nesting(id).map(|_| 2),
            Some(3),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    fn open_menu(&mut self, id: GroupId, window: &mut Window, cx: &mut Context<Self>) {
        self.panel.menu = Some(id);
        let first = self.menu_shown(id)[0];
        self.panel.menu_items[first].focus(window, cx);
        cx.notify();
    }

    pub(crate) fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.panel.menu.take().is_some() {
            cx.notify();
        }
    }

    /// Closes the menu and gives the focus back to its group.
    fn leave_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.panel.menu.take() {
            self.focus_group(id, window, cx);
        }
    }

    fn pressing_more(&self, window: &Window) -> bool {
        !window.last_input_was_keyboard()
            && self
                .panel
                .more_bounds
                .get()
                .contains(&window.mouse_position())
    }

    fn toggle_menu(&mut self, id: GroupId, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel.menu == Some(id) {
            self.leave_menu(window, cx);
        } else {
            self.open_menu(id, window, cx);
        }
    }

    fn key_in_group_menu(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let Some(id) = self.panel.menu else { return };
        let items: Vec<&FocusHandle> = self
            .menu_shown(id)
            .into_iter()
            .map(|at| &self.panel.menu_items[at])
            .collect();
        let count = items.len();
        let at = items.iter().position(|item| item.is_focused(window));
        let next = match event.keystroke.key.as_str() {
            "down" => at.map_or(0, |at| (at + 1) % count),
            "up" => at.map_or(count - 1, |at| (at + count - 1) % count),
            "home" => 0,
            "end" => count - 1,
            "escape" | "tab" => {
                cx.stop_propagation();
                self.leave_menu(window, cx);
                return;
            }
            _ => return,
        };
        let next = items[next].clone();
        cx.stop_propagation();
        next.focus(window, cx);
        cx.notify();
    }

    /// The row to write the name of a new group, at the top level.
    pub(crate) fn begin_group_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_edit(Target::New(None), window, cx);
    }

    fn start_edit(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        let name = match target {
            Target::New(_) => String::new(),
            Target::Rename(id) => self
                .session
                .group(id)
                .map(|group| group.name.clone())
                .unwrap_or_default(),
        };
        // A new subgroup is written under its parent, which has to be open.
        if let Target::New(Some(parent)) = target {
            self.session.set_expanded(parent, true);
            self.motions.unfold_at_once(FoldKey::Group(parent));
        }
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name));
        let subscription =
            cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => this.commit_edit(window, cx),
                InputEvent::Change => {
                    if let Some(edit) = &mut this.panel.edit
                        && edit.error.take().is_some()
                    {
                        cx.notify();
                    }
                }
                _ => {}
            });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.panel.menu = None;
        self.panel.deleting = None;
        self.panel.edit = Some(GroupEdit {
            target,
            input,
            error: None,
            _subscription: subscription,
        });
        cx.notify();
    }

    fn commit_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = &self.panel.edit else { return };
        let target = edit.target;
        let name = edit.input.read(cx).value();
        let done = match target {
            Target::New(parent) => self.session.add_group(&name, parent),
            Target::Rename(id) => self.session.rename_group(id, &name).map(|()| id),
        };
        let l = self.session.language();
        let refused = match done {
            Ok(id) => {
                self.panel.edit = None;
                self.focus_group(id, window, cx);
                None
            }
            Err(GroupError::EmptyName) => Some(text::group_name_empty(l)),
            Err(GroupError::DuplicateName) => Some(text::group_name_taken(l)),
            // The notice says why.
            Err(_) => {
                self.cancel_edit(window, cx);
                None
            }
        };
        if let Some(edit) = &mut self.panel.edit {
            edit.error = refused;
        }
        self.changed(cx);
        cx.notify();
    }

    fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.panel.edit.take() else {
            return;
        };
        match edit.target {
            Target::Rename(id) | Target::New(Some(id)) => self.focus_group(id, window, cx),
            Target::New(None) => self.panel.new_button.focus(window, cx),
        }
        cx.notify();
    }

    fn ask_delete_group(&mut self, id: GroupId, window: &mut Window, cx: &mut Context<Self>) {
        self.panel.menu = None;
        self.panel.edit = None;
        self.panel.deleting = Some(id);
        // On the answer that loses nothing.
        self.panel.cancel.focus(window, cx);
        cx.notify();
    }

    fn cancel_delete_group(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.panel.deleting.take() {
            self.focus_group(id, window, cx);
        }
    }

    fn confirm_delete_group(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.panel.deleting.take() else {
            return;
        };
        let Some(parent) = self.session.group(id).map(|group| group.parent) else {
            return;
        };
        let siblings = self.children(parent);
        let place = siblings.iter().position(|&other| other == id);
        let next = place
            .and_then(|place| {
                siblings
                    .get(place + 1)
                    .or_else(|| place.checked_sub(1).and_then(|i| siblings.get(i)))
                    .copied()
            })
            .or(parent);
        // Seeing what is gone: its tasks are in the inbox now.
        let seen = match self.list() {
            TaskList::Group(seen) => {
                seen == id
                    || self
                        .session
                        .group(seen)
                        .is_some_and(|group| group.parent == Some(id))
            }
            _ => false,
        };
        let deleted = self.session.delete_group(id);
        self.changed(cx);
        if !deleted {
            self.focus_group(id, window, cx);
            return;
        }
        if seen {
            self.go_to(Section::Tasks(TaskList::Inbox), cx);
        }
        match next {
            Some(next) => self.focus_group(next, window, cx),
            None => self.panel.new_button.focus(window, cx),
        }
        cx.notify();
    }

    fn choose_list(&mut self, list: TaskList, cx: &mut Context<Self>) {
        self.close_panel(cx);
        self.go_to(Section::Tasks(list), cx);
    }

    /// `at` is its place in the tree as drawn.
    /// Before drawing: how far the menu of a group has come in, or gone.
    pub(crate) fn sync_menu_motion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let menu = self.panel.menu;
        // The menu of another group comes in as a new one.
        if menu.is_some() && menu != self.motions.menu_of {
            self.motions.menu = Default::default();
            self.motions.menu.appear(false, window, cx);
        }
        self.motions.menu_of = menu.or(self.motions.menu_of);
        self.motions
            .menu
            .toward(menu.is_some(), transitions::CLOSE, window, cx);
    }

    /// Which groups change place. Those that arrive or leave have their own movement.
    fn sync_group_rows(&mut self, cx: &mut Context<Self>) {
        let live: Vec<((), GroupId)> = self.shown_groups().into_iter().map(|id| ((), id)).collect();
        let now = cx.background_executor().now();
        let still = transitions::still(cx) || self.drag.is_some();
        let epoch = cx.global::<Epoch>().0;
        let rows = &mut self.motions.groups;
        rows.update(epoch, &live, now, still, |_, _| Duration::ZERO);
        for item in rows.items() {
            item.height.set(NAV_ITEM_HEIGHT);
        }
    }
}
