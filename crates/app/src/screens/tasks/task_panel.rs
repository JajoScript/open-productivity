// SPDX-License-Identifier: GPL-3.0-or-later

//! The panel of the tasks: the fixed lists and, under them, the groups as a tree. It stays
//! beside the list where there is room, and opens over it where there is not. Groups are
//! made, renamed and deleted here.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::base::POPUP_PRIORITY;
use gpui_kit::component::{
    Icon, IconName, StyledExt as _,
    input::{Escape, Input, InputEvent, InputState},
    scroll::{Scrollbar, ScrollbarAxis},
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, Context, Div, ElementId, Entity, FocusHandle, Focusable as _,
    FontWeight, KeyDownEvent, MouseDownEvent, Pixels, Role, ScrollHandle, SharedString,
    Subscription, TestSupportExt as _, Window, anchored, canvas, deferred, div, point, px,
    relative,
};

use open_productivity_core::{Group, GroupError, GroupId};

use crate::app::view::AppView;
use crate::components::controls::chip::{Chip, ChipLook};
use crate::components::controls::icon_button::IconButton;
use crate::components::controls::menu::MenuItem;
use crate::components::controls::nav::NavItem;
use crate::components::controls::{OnPress, framed_field_focus};
use crate::components::parts::{follow, label_text};
use crate::design::fonts;
use crate::design::scale::*;
use crate::design::theme::{self, color};
use crate::design::ticks::Epoch;
use crate::design::transitions;
use crate::screens::tasks::controls::{GroupRow, OnKey, leaving_subgroup};
use crate::screens::tasks::drag::{DragSource, Dragged, Mark};
use crate::screens::tasks::list::pending_in;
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
const TODAY_ICON: &[u8] = icon!(
    r#"<rect x="1.5" y="3" width="13" height="11.5"/><path d="M1.5 6.5h13M5 1.5v3M11 1.5v3"/><rect x="6" y="9" width="4" height="3"/>"#
);
pub(crate) const INBOX_ICON: &[u8] =
    icon!(r#"<path d="M1.5 9.5 3.5 2.5h9l2 7V14h-13z"/><path d="M1.5 9.5h4l1 2h3l1-2h4"/>"#);
const SCHEDULED_ICON: &[u8] = icon!(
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

fn list_item(list: TaskList) -> (&'static str, &'static [u8]) {
    match list {
        TaskList::Today => ("nav-today", TODAY_ICON),
        TaskList::Inbox => ("nav-inbox", INBOX_ICON),
        TaskList::Scheduled => ("nav-scheduled", SCHEDULED_ICON),
        TaskList::All => ("nav-all", LINES_ICON),
        TaskList::Group(_) => unreachable!("not one of the fixed lists"),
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

    /// The button in the header of a list, where the panel is not beside it.
    pub(crate) fn lists_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let l = self.session.language();
        let app = cx.weak_entity();
        div()
            .flex_none()
            .child(
                Chip::new("lists", text::lists_button(l))
                    .icon(Icon::default().data(LINES_ICON))
                    .expanded(self.panel.overlay)
                    .focus(self.panel.button.clone())
                    .on_press(move |window, cx| {
                        app.update(cx, |this, cx| this.open_panel(window, cx)).ok();
                    }),
            )
            .into_any_element()
    }

    /// `over` the list, instead of beside it.
    pub(crate) fn task_panel(
        &mut self,
        over: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let l = self.session.language();
        let p = theme::palette(cx);
        let today = self.today();
        let unknown = self.session.tasks_unknown();
        let rule = color(p.rule);

        let close = over.then(|| {
            let app = cx.weak_entity();
            IconButton::new("panel-close", text::close_lists(l), IconName::Close).on_press(
                move |_, cx| {
                    app.update(cx, |this, cx| this.close_panel(cx)).ok();
                },
            )
        });
        let header = div()
            .flex_none()
            .h(px(HEADER_HEIGHT))
            .h_flex()
            .items_center()
            .justify_between()
            .pl(px(ITEM_GAP))
            .pr(px(INLINE_GAP))
            .border_b_1()
            .border_color(rule)
            .child(
                div()
                    .id("panel-title")
                    .test_support()
                    .role(Role::Heading)
                    .aria_label(text::nav_tasks(l))
                    .font_family(fonts::DISPLAY)
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_size(px(TEXT))
                    .child(text::nav_tasks(l)),
            )
            .children(close);

        let into = self.drop_into();
        let lists = TaskList::ALL
            .into_iter()
            .zip(self.panel.lists.clone())
            .map(|(list, focus)| {
                let (id, icon) = list_item(list);
                let pending = (!unknown)
                    .then(|| pending_in(self.session.tasks(), self.session.groups(), list, today));
                let app = cx.weak_entity();
                let item = NavItem::new(
                    id,
                    text::list_title(l, list),
                    Icon::default().data(icon),
                    self.session.section == Section::Tasks(list),
                    false,
                )
                .named(text::list_name(l, list, pending))
                .count(pending)
                .focus(focus)
                .target(list == TaskList::Inbox && into == Some(None))
                .on_press(move |_, cx| {
                    app.update(cx, |this, cx| this.choose_list(list, cx)).ok();
                });
                div()
                    .relative()
                    .flex_none()
                    .w_full()
                    .children((list == TaskList::Inbox).then(|| self.marks.measure(Mark::Inbox)))
                    .child(item)
            })
            .collect::<Vec<_>>();

        let heading = {
            let app = cx.weak_entity();
            div()
                .flex_none()
                .h_flex()
                .items_center()
                .justify_between()
                .h(px(NAV_ITEM_HEIGHT))
                .mt(px(ITEM_GAP))
                .pl(px(ITEM_GAP))
                .pr(px(INLINE_GAP))
                .border_t_1()
                .border_color(rule)
                .child(
                    div()
                        .id("groups-title")
                        .test_support()
                        .role(Role::Heading)
                        .aria_label(text::groups_title(l))
                        .text_size(px(TEXT))
                        .font_weight(FontWeight::BOLD)
                        .child(text::groups_title(l)),
                )
                .child(
                    IconButton::new("group-new", text::new_group(l), IconName::Plus)
                        .size(SMALL_BUTTON)
                        .focus(self.panel.new_button.clone())
                        .on_press(move |window, cx| {
                            app.update(cx, |this, cx| {
                                this.start_edit(Target::New(None), window, cx)
                            })
                            .ok();
                        }),
                )
        };

        let tree = self.group_tree(window, cx);
        let body = div()
            .v_flex()
            .py(px(CONTROL_GAP))
            .child(
                div()
                    .id("panel-lists")
                    .role(Role::Tree)
                    .aria_label(text::lists_button(l))
                    .v_flex()
                    .children(lists),
            )
            .child(heading)
            .child(
                div()
                    .id("panel-groups")
                    .test_support()
                    .role(Role::Tree)
                    .aria_label(text::groups_title(l))
                    .v_flex()
                    .children(tree),
            );
        let question = self.delete_group_question(cx);

        let scroll = self.panel.scroll.clone();
        let arrived = match over {
            true => self.motions.panel.appear(true, window, cx),
            false => 1.,
        };
        let leaving_menu = self.leaving_menu(cx);
        div()
            .id("task-panel")
            .test_support()
            .role(Role::Navigation)
            .aria_label(text::lists_and_groups(l))
            .track_focus(&self.panel.focus)
            .v_flex()
            .flex_none()
            .h_full()
            .min_h_0()
            .bg(color(p.paper))
            .text_color(color(p.ink))
            .map(|this| {
                if over {
                    this.absolute()
                        .top_0()
                        .left_0()
                        .w(px(PANEL_OVERLAY_WIDTH))
                        .border_1()
                        .border_color(color(p.ink))
                        // What is under it is not pressed through it.
                        .occlude()
                        .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, _, cx| {
                            // Pressing in the menu is not pressing outside.
                            let in_menu = this.panel.menu.is_some()
                                && this.panel.menu_bounds.get().contains(&event.position);
                            if !in_menu {
                                this.close_panel(cx);
                            }
                        }))
                } else {
                    this.w(px(PANEL_WIDTH)).border_r_1().border_color(rule)
                }
            })
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(self.marks.measure(Mark::PanelView))
                    .child(
                        div()
                            .id("panel-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&scroll)
                            .child(body),
                    )
                    .child(
                        div().absolute().inset_0().child(
                            Scrollbar::new(&scroll)
                                .id("panel-bar")
                                .axis(ScrollbarAxis::Vertical)
                                .viewport_from_layout(),
                        ),
                    ),
            )
            .children(question)
            .children(leaving_menu)
            .map(|this| transitions::arrive(this, arrived, -transitions::SHIFT_PANEL, 0.))
            .into_any_element()
    }

    fn group_tree(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let groups: Vec<Group> = self.session.groups().to_vec();
        self.panel
            .groups
            .retain(|id, _| groups.iter().any(|group| group.id == *id));
        if self
            .panel
            .menu
            .or(self.panel.deleting)
            .is_some_and(|id| self.session.group(id).is_none())
        {
            self.panel.menu = None;
            self.panel.deleting = None;
        }
        let target = self.panel.edit.as_ref().map(|edit| edit.target);
        let mut rows = Vec::new();
        // The rows drawn so far, those inside a frame too: each follows the focus by its
        // number.
        let mut at_row = 0;
        let mut next = move || {
            at_row += 1;
            at_row - 1
        };
        let tops = self.children(None);
        self.sync_group_rows(cx);
        for (at, &top) in tops.iter().enumerate() {
            rows.push(if target == Some(Target::Rename(top)) {
                self.edit_row(false, next(), window, cx)
            } else {
                self.group_row(top, (at + 1, tops.len()), next(), window, cx)
            });
            let expanded = self.session.is_expanded(top);
            let key = FoldKey::Group(top);
            let turned = self.motions.fold(key, expanded, window, cx).0;
            if turned <= 0. {
                continue;
            }
            let children = self.children(Some(top));
            let mut under = Vec::new();
            for (at, &child) in children.iter().enumerate() {
                under.push(if !expanded {
                    self.leaving_row(child, cx)
                } else if target == Some(Target::Rename(child)) {
                    self.edit_row(true, next(), window, cx)
                } else {
                    self.group_row(child, (at + 1, children.len()), next(), window, cx)
                });
            }
            if expanded && target == Some(Target::New(Some(top))) {
                under.push(self.edit_row(true, next(), window, cx));
            }
            if !under.is_empty() {
                let fold = self.motions.fold(key, expanded, window, cx).1;
                let under = fold.frame(turned, div().v_flex().children(under));
                rows.push(under.into_any_element());
            }
        }
        if target == Some(Target::New(None)) {
            rows.push(self.edit_row(false, next(), window, cx));
        }
        rows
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

    fn leaving_row(&mut self, id: GroupId, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::palette(cx);
        let Some(name) = self.session.group(id).map(|group| group.name.clone()) else {
            return div().into_any_element();
        };
        let pending = (!self.session.tasks_unknown()).then(|| {
            pending_in(
                self.session.tasks(),
                self.session.groups(),
                TaskList::Group(id),
                self.today(),
            )
        });
        let icon = Icon::default().data(SUBGROUP_ICON);
        leaving_subgroup(name.into(), pending, icon, p)
            .debug_selector(|| "group-leaving".into())
            .into_any_element()
    }

    fn group_row(
        &mut self,
        id: GroupId,
        place: (usize, usize),
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let l = self.session.language();
        let Some(group) = self.session.group(id).cloned() else {
            return div().into_any_element();
        };
        let nested = group.parent.is_some();
        let pending = (!self.session.tasks_unknown()).then(|| {
            pending_in(
                self.session.tasks(),
                self.session.groups(),
                TaskList::Group(id),
                self.today(),
            )
        });
        let has_children = !self.children(Some(id)).is_empty();
        let expanded = has_children.then(|| self.session.is_expanded(id));
        let focus = self.group_focus(id, cx);
        let name: SharedString = group.name.clone().into();

        let app = cx.weak_entity();
        let on_open: OnPress = {
            let app = app.clone();
            Rc::new(move |_, cx| {
                app.update(cx, |this, cx| this.choose_list(TaskList::Group(id), cx))
                    .ok();
            })
        };
        let on_toggle: OnPress = {
            let app = app.clone();
            Rc::new(move |window, cx| {
                app.update(cx, |this, cx| {
                    let expanded = this.session.is_expanded(id);
                    this.set_expanded(id, !expanded, window, cx);
                })
                .ok();
            })
        };
        let on_key: OnKey = {
            let app = app.clone();
            Rc::new(move |event, window, cx| {
                app.update(cx, |this, cx| this.key_on_group(id, event, window, cx))
                    .ok();
            })
        };
        let on_more: OnPress = Rc::new(move |window, cx| {
            app.update(cx, |this, cx| this.toggle_menu(id, window, cx))
                .ok();
        });
        let menu_open = self.panel.menu == Some(id);
        let menu = menu_open.then(|| {
            let open = self.motions.menu.value();
            self.group_menu(id, nested, Some(open), cx)
        });
        let turned = self
            .motions
            .fold(FoldKey::Group(id), self.session.is_expanded(id), window, cx)
            .0;
        let row = GroupRow {
            turned,
            id: group_row_id(id),
            name: name.clone(),
            said: match pending {
                Some(count) => text::group_row_name(l, &name, count).into(),
                None => name.clone(),
            },
            count: pending,
            icon: Icon::default().data(if nested { SUBGROUP_ICON } else { GROUP_ICON }),
            nested,
            expanded,
            place,
            active: self.session.section == Section::Tasks(TaskList::Group(id)),
            focus: focus.row,
            on_open,
            on_toggle,
            on_key,
            chevron: (group_chevron_id(id), text::show_subgroups(l, &name).into()),
            menu_open,
            more: (
                group_more_id(id),
                text::group_actions(l, &name).into(),
                focus.more,
                on_more,
            ),
            more_bounds: self.panel.more_bounds.clone(),
            menu,
            drag: DragSource {
                app: cx.weak_entity(),
                item: Dragged::Group(id),
                title: name,
            },
            dragged: self.dragged() == Some(Dragged::Group(id)),
            target: self.drop_into() == Some(Some(id)),
        };
        let now = cx.background_executor().now();
        let offset = self
            .motions
            .groups
            .items()
            .iter()
            .find(|item| item.key == id && !item.leaving())
            .map_or(0., |item| {
                let look = item.look(now);
                if look.moving {
                    window.request_animation_frame();
                }
                look.offset
            });
        self.followed(at, window, cx)
            .when(offset != 0., |this| this.top(px(offset)))
            .child(self.marks.measure(Mark::Group(id)))
            .child(row)
            .into_any_element()
    }

    /// A box for the row at `at` that the panel scrolls to when the focus moves into it.
    fn followed(&self, at: usize, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (focus, drawn) = follow(("group-follow", at), &self.panel.scroll, window, cx);
        div().flex_none().relative().track_focus(&focus).child(
            canvas(move |bounds, _, _| drawn.set(bounds), |_, (), _, _| {})
                .absolute()
                .size_full(),
        )
    }

    fn edit_row(
        &mut self,
        nested: bool,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let l = self.session.language();
        let p = theme::palette(cx);
        let Some(edit) = &self.panel.edit else {
            return div().into_any_element();
        };
        let input = edit.input.clone();
        let error = edit.error;
        let writing = input.focus_handle(cx).is_focused(window);
        let icon = Icon::default().data(if nested { SUBGROUP_ICON } else { GROUP_ICON });
        let below = match error {
            Some(error) => div()
                .id("group-error")
                .test_support()
                .role(Role::Alert)
                .aria_label(error)
                .h_flex()
                .items_start()
                .gap(px(INLINE_GAP))
                .text_size(px(TEXT_SECONDARY))
                .text_color(color(p.error))
                .child(
                    Icon::new(IconName::TriangleAlert)
                        .size(px(ICON_SMALL))
                        .flex_none(),
                )
                .child(div().min_w_0().child(error))
                .into_any_element(),
            None => label_text(p)
                .child(text::group_name_hint(l))
                .into_any_element(),
        };
        let field = div()
            .id("group-field")
            .test_support()
            .relative()
            .h_flex()
            .items_center()
            .h(px(FIELD_HEIGHT))
            .gap(px(CONTROL_GAP))
            .px(px(CONTROL_GAP))
            .bg(color(p.sheet))
            .border_2()
            .border_color(color(p.ink))
            .child(icon.size(px(ICON)).flex_none())
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&input)
                        .id("group-name")
                        .aria_label(text::group_name_label(l))
                        .appearance(false),
                ),
            )
            .when(writing, |this| this.child(framed_field_focus(color(p.ink))));
        let indent = GROUP_INDENT + CHEVRON_WIDTH - CONTROL_GAP;
        self.followed(at, window, cx)
            .v_flex()
            .gap(px(LABEL_GAP))
            .py(px(LABEL_GAP))
            .pl(px(indent + if nested { SUBGROUP_INDENT } else { 0. }))
            .pr(px(ITEM_GAP))
            .text_size(px(TEXT))
            .line_height(relative(1.4))
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                cx.stop_propagation();
                this.cancel_edit(window, cx);
            }))
            .child(field)
            .child(below)
            .into_any_element()
    }

    /// The menu that was open, on its way out: painted where it was.
    fn leaving_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.motions.menu.value();
        if self.panel.menu.is_some() || open <= 0. {
            return None;
        }
        let group = self.session.group(self.motions.menu_of?)?;
        let menu = self.group_menu(group.id, group.parent.is_some(), None, cx);
        let button = self.panel.more_bounds.get();
        let corner = point(button.left(), button.bottom() + px(HAIR_GAP));
        let leaving =
            div()
                .debug_selector(|| "group-menu-leaving".into())
                .child(transitions::arrive(
                    div().child(menu),
                    open,
                    0.,
                    -transitions::SHIFT,
                ));
        Some(
            deferred(
                anchored()
                    .position(corner)
                    .snap_to_window_with_margin(px(MENU_MARGIN))
                    .child(leaving),
            )
            .with_priority(POPUP_PRIORITY)
            .into_any_element(),
        )
    }

    /// `open` is how far the menu has come in; without it, the menu is leaving and only
    /// painted: no names, focus or presses.
    fn group_menu(
        &self,
        id: GroupId,
        nested: bool,
        open: Option<f32>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let l = self.session.language();
        let p = theme::palette(cx);
        let app = cx.weak_entity();
        let item =
            |name: &'static str,
             label: SharedString,
             at: usize,
             icon: &'static [u8],
             act: fn(&mut AppView, GroupId, &mut Window, &mut Context<AppView>)| {
                let app = app.clone();
                MenuItem::new(
                    name,
                    label,
                    self.panel.menu_items[at].clone(),
                    move |window: &mut Window, cx: &mut App| {
                        app.update(cx, |this, cx| act(this, id, window, cx)).ok();
                    },
                )
                .icon(Icon::default().data(icon))
                .inert(open.is_none())
            };
        let bounds = self.panel.menu_bounds.clone();
        let nesting = self.nesting(id).map(|to| {
            let (name, label, hint, icon) = match to {
                Nesting::Into(above) => (
                    "group-menu-into",
                    text::move_into_group(l, &self.view_name(TaskList::Group(above))),
                    "Alt+→",
                    SUBGROUP_ICON,
                ),
                Nesting::OutOf(parent) => (
                    "group-menu-out",
                    text::move_out_of_group(l, &self.view_name(TaskList::Group(parent))),
                    "Alt+←",
                    GROUP_ICON,
                ),
            };
            item(name, label.into(), 2, icon, |this, id, window, cx| {
                this.panel.menu = None;
                this.renest(id, window, cx);
            })
            .hint(hint)
        });
        let menu = div()
            .w(px(GROUP_MENU_WIDTH))
            .v_flex()
            .py(px(LABEL_GAP))
            .bg(color(p.sheet))
            .border_1()
            .border_color(color(p.ink))
            .text_color(color(p.ink))
            .font_weight(FontWeight::NORMAL)
            .relative()
            .children((!nested).then(|| {
                item(
                    "group-menu-sub",
                    text::new_subgroup(l).into(),
                    0,
                    SUBGROUP_ICON,
                    |this, id, window, cx| this.start_edit(Target::New(Some(id)), window, cx),
                )
            }))
            .child(
                item(
                    "group-menu-rename",
                    text::rename(l).into(),
                    1,
                    RENAME_ICON,
                    |this, id, window, cx| this.start_edit(Target::Rename(id), window, cx),
                )
                .hint("F2"),
            )
            .children(nesting)
            .child(
                item(
                    "group-menu-delete",
                    text::delete_group(l).into(),
                    3,
                    TRASH_ICON,
                    |this, id, window, cx| this.ask_delete_group(id, window, cx),
                )
                .ruled(),
            );
        let Some(open) = open else {
            return menu.into_any_element();
        };
        transitions::arrive(menu, open, 0., -transitions::SHIFT)
            .id("group-menu")
            .test_support()
            .role(Role::Menu)
            .aria_label(self.view_name(TaskList::Group(id)))
            .track_focus(&self.panel.menu_focus)
            .occlude()
            .child(
                canvas(move |drawn, _, _| bounds.set(drawn), |_, (), _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            )
            .on_key_down(cx.listener(Self::key_in_group_menu))
            .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, _, cx| {
                if !this.panel.more_bounds.get().contains(&event.position) {
                    this.close_menu(cx);
                }
            }))
            .into_any_element()
    }

    /// The same shape as the question before deleting a task, at the foot of the panel.
    fn delete_group_question(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let id = self.panel.deleting?;
        let l = self.session.language();
        let p = theme::palette(cx);
        let group = self.session.group(id)?;
        let subgroups = self.children(Some(id));
        // All that the core moves to the inbox, the completed too.
        let tasks = self
            .session
            .tasks()
            .iter()
            .filter(|task| {
                task.group
                    .is_some_and(|group| group == id || subgroups.contains(&group))
            })
            .count();
        let question = text::delete_group_question(l, &group.name, subgroups.len(), tasks);
        let app = cx.weak_entity();
        let cancel = app.clone();
        Some(
            div()
                .id("group-confirm")
                .test_support()
                .role(Role::AlertDialog)
                .aria_label(question.clone())
                .flex_none()
                .v_flex()
                .gap(px(ITEM_GAP))
                .px(px(ITEM_GAP))
                .py(px(ITEM_GAP))
                .bg(color(p.sheet))
                .border_t_1()
                .border_color(color(p.ink))
                .child(div().text_size(px(TEXT)).font_bold().child(question))
                .child(
                    div()
                        .h_flex()
                        .flex_wrap()
                        .justify_end()
                        .gap(px(CONTROL_GAP))
                        .child(
                            Chip::new("group-cancel", text::cancel(l))
                                .focus(self.panel.cancel.clone())
                                .on_press(move |window, cx| {
                                    cancel
                                        .update(cx, |this, cx| this.cancel_delete_group(window, cx))
                                        .ok();
                                }),
                        )
                        .child(
                            Chip::new("group-delete", text::delete(l))
                                .look(ChipLook::Filled)
                                .on_press(move |window, cx| {
                                    app.update(cx, |this, cx| {
                                        this.confirm_delete_group(window, cx)
                                    })
                                    .ok();
                                }),
                        ),
                )
                .into_any_element(),
        )
    }
}
