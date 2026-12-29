// SPDX-License-Identifier: GPL-3.0-or-later

//! Where a task goes: a list with the inbox and the groups, filtered as one writes. It opens
//! from the field of the detail, or over a row with Ctrl+Shift+M.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::base::Button as Pressable;
use gpui_kit::component::{
    Icon, IconName, StyledExt as _,
    input::{Escape, Input, InputEvent, InputState, MoveDown, MoveUp},
    live_region::LiveRegion,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Bounds, Context, Entity, FocusHandle, MouseDownEvent, Pixels, Role, ScrollHandle,
    SharedString, Subscription, TestSupportExt as _, Window, div, px, relative,
};

use open_productivity_core::{GroupId, TaskId};

use crate::app::view::AppView;
use crate::design::scale::*;
use crate::design::theme::{self, color};
use crate::design::transitions;
use crate::screens::tasks::task_panel::{GROUP_ICON, INBOX_ICON, SUBGROUP_ICON};
use crate::state::TaskList;
use crate::text;

/// What opened the list.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum From {
    Detail,
    Row,
}

pub(crate) struct MovePicker {
    pub task: TaskId,
    pub from: From,
    input: Entity<InputState>,
    /// The highlighted one, among those the filter leaves.
    chosen: usize,
    scroll: ScrollHandle,
    _subscription: Subscription,
}

pub(crate) struct PickerState {
    pub open: Option<MovePicker>,
    pub focus: FocusHandle,
    /// The field of the detail, which opens it, and where it was drawn.
    pub field: FocusHandle,
    pub field_bounds: Rc<Cell<Bounds<Pixels>>>,
    _left: Subscription,
}

impl PickerState {
    pub fn new(window: &mut Window, cx: &mut Context<AppView>) -> Self {
        let focus = cx.focus_handle();
        let field_bounds: Rc<Cell<Bounds<Pixels>>> = Rc::default();
        let left = cx.on_focus_out(&focus, window, |this, _, window, cx| {
            // A press on the field closes it there.
            let pressing = !window.last_input_was_keyboard()
                && this
                    .picker
                    .field_bounds
                    .get()
                    .contains(&window.mouse_position());
            // Also said when the window is left, with everything still in use.
            if window.is_window_active() && !pressing {
                this.close_picker(cx);
            }
        });
        Self {
            open: None,
            focus,
            field: cx.focus_handle().tab_stop(true),
            field_bounds,
            _left: left,
        }
    }
}

/// A place a task can be in.
#[derive(Clone)]
struct Place {
    group: Option<GroupId>,
    name: SharedString,
    icon: &'static [u8],
}

/// Lower case and without accents, to compare what is written with a name.
fn fold(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            // A decomposed accent.
            '\u{300}'..='\u{36f}' => '\0',
            _ => c,
        })
        .filter(|&c| c != '\0')
        .collect()
}

impl AppView {
    fn current_group(&self, task: TaskId) -> Option<GroupId> {
        self.session
            .tasks()
            .iter()
            .find(|other| other.id == task)
            .and_then(|task| task.group)
    }

    /// The inbox and the groups in the order of the tree, those the filter leaves. Where the
    /// task is stays, whatever is written.
    fn places(&self, task: TaskId, typed: &str) -> Vec<Place> {
        let l = self.session.language();
        let current = self.current_group(task);
        let groups = self.session.groups();
        let mut places = vec![Place {
            group: None,
            name: text::list_title(l, TaskList::Inbox).into(),
            icon: INBOX_ICON,
        }];
        for top in groups.iter().filter(|group| group.parent.is_none()) {
            let under = groups.iter().filter(|group| group.parent == Some(top.id));
            for group in std::iter::once(top).chain(under) {
                places.push(Place {
                    group: Some(group.id),
                    name: self.group_path(group.id).into(),
                    icon: if group.parent.is_some() {
                        SUBGROUP_ICON
                    } else {
                        GROUP_ICON
                    },
                });
            }
        }
        let typed = fold(typed.trim());
        places.retain(|place| place.group == current || fold(&place.name).contains(&typed));
        places
    }

    pub(crate) fn open_picker(
        &mut self,
        task: TaskId,
        from: From,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let l = self.session.language();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(text::filter_groups(l)));
        let subscription =
            cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => this.choose_place(None, window, cx),
                InputEvent::Change => this.filter_changed(cx),
                _ => {}
            });
        input.update(cx, |input, cx| input.focus(window, cx));
        let current = self.current_group(task);
        let chosen = self
            .places(task, "")
            .iter()
            .position(|place| place.group == current)
            .unwrap_or(0);
        let scroll = ScrollHandle::default();
        scroll.scroll_to_item(chosen);
        self.picker.open = Some(MovePicker {
            task,
            from,
            input,
            chosen,
            scroll,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// Without moving the focus.
    pub(crate) fn close_picker(&mut self, cx: &mut Context<Self>) {
        if self.picker.open.take().is_some() {
            cx.notify();
        }
    }

    /// Closes it and gives the focus back to what opened it.
    fn leave_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picker) = self.picker.open.take() else {
            return;
        };
        match picker.from {
            From::Detail => self.picker.field.focus(window, cx),
            From::Row => self.focus_row(Some(picker.task), window, cx),
        }
        cx.notify();
    }

    fn filter_changed(&mut self, cx: &mut Context<Self>) {
        let Some(picker) = &self.picker.open else {
            return;
        };
        let typed = picker.input.read(cx).value();
        let current = self.current_group(picker.task);
        let places = self.places(picker.task, &typed);
        // The first that would move it; where it is, with nothing written.
        let found = places
            .iter()
            .position(|place| !typed.trim().is_empty() && place.group != current)
            .or_else(|| places.iter().position(|place| place.group == current));
        if let Some(picker) = &mut self.picker.open {
            picker.chosen = found.unwrap_or(0);
            picker.scroll.scroll_to_item(picker.chosen);
        }
        cx.notify();
    }

    fn walk_places(&mut self, by: isize, cx: &mut Context<Self>) {
        let Some(picker) = &self.picker.open else {
            return;
        };
        let typed = picker.input.read(cx).value();
        let count = self.places(picker.task, &typed).len() as isize;
        if let Some(picker) = &mut self.picker.open
            && count > 0
        {
            picker.chosen = (picker.chosen as isize + by).rem_euclid(count) as usize;
            picker.scroll.scroll_to_item(picker.chosen);
            cx.notify();
        }
    }

    /// Moves the task to the place at `at`, or to the highlighted one.
    fn choose_place(&mut self, at: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picker) = &self.picker.open else {
            return;
        };
        let task = picker.task;
        let typed = picker.input.read(cx).value();
        let Some(place) = self
            .places(task, &typed)
            .into_iter()
            .nth(at.unwrap_or(picker.chosen))
        else {
            return;
        };
        // Where it already is, moving would only take it to the end.
        if place.group != self.current_group(task) {
            self.session.move_task(&task, place.group, None);
            self.changed(cx);
        }
        // From a row, one that left the list hands the focus to the next one when drawn.
        match self.picker.open.take().map(|picker| picker.from) {
            Some(From::Row) => {
                if let Some(row) = self.task_focus.get(&task) {
                    row.body.clone().focus(window, cx);
                }
            }
            _ => self.picker.field.focus(window, cx),
        }
        cx.notify();
    }

    pub(crate) fn picker_popup(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let picker = self.picker.open.as_ref()?;
        let l = self.session.language();
        let p = theme::palette(cx);
        let typed = picker.input.read(cx).value();
        let current = self.current_group(picker.task);
        let places = self.places(picker.task, &typed);
        let said = places.get(picker.chosen).map(|place| place.name.clone());
        let options = places.into_iter().enumerate().map(|(at, place)| {
            let chosen = at == picker.chosen;
            let app = cx.weak_entity();
            let (ink, paper) = (color(p.ink), color(p.paper));
            let tint = if chosen {
                paper
            } else if place.group == current {
                color(p.ink_soft)
            } else {
                ink
            };
            Pressable::new(("move-option", at))
                .accessibility_label(place.name.clone())
                .role(Role::ListBoxOption)
                .aria_selected(chosen)
                .tab_stop(false)
                .on_click(move |_, window, cx| {
                    app.update(cx, |this, cx| this.choose_place(Some(at), window, cx))
                        .ok();
                })
                .w_full()
                .h(px(DAY_HEIGHT))
                .flex_none()
                .justify_start()
                .gap(px(CONTROL_GAP))
                .px(px(ITEM_GAP))
                .cursor_pointer()
                .text_color(tint)
                .when(chosen, |this| this.bg(ink))
                .child(Icon::default().data(place.icon).size(px(ICON)).flex_none())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_left()
                        .line_height(relative(1.4))
                        .child(place.name),
                )
        });
        let arrived = self.motions.picker.value();
        let picker_box = div();
        Some(
            transitions::arrive(picker_box, arrived, 0., -transitions::SHIFT)
                .id("move-picker")
                .test_support()
                .role(Role::Dialog)
                .aria_label(text::move_to_group(l))
                .track_focus(&self.picker.focus)
                .w(px(PICKER_WIDTH))
                .v_flex()
                .bg(color(p.sheet))
                .border_1()
                .border_color(color(p.ink))
                .text_color(color(p.ink))
                .text_size(px(TEXT))
                .occlude()
                .on_click(|_, _, cx| cx.stop_propagation())
                .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                    cx.stop_propagation();
                    this.leave_picker(window, cx);
                }))
                .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                    cx.stop_propagation();
                    this.walk_places(-1, cx);
                }))
                .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                    cx.stop_propagation();
                    this.walk_places(1, cx);
                }))
                .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    if !this.picker.field_bounds.get().contains(&event.position) {
                        this.close_picker(cx);
                    }
                }))
                .child(
                    div()
                        .flex_none()
                        .h_flex()
                        .items_center()
                        .gap(px(CONTROL_GAP))
                        .px(px(ROW_PAD))
                        .py(px(LABEL_GAP))
                        .border_b_1()
                        .border_color(color(p.rule))
                        .child(Icon::new(IconName::Search).size(px(ICON)).flex_none())
                        .child(
                            div().flex_1().min_w_0().child(
                                Input::new(&picker.input)
                                    .id("move-filter")
                                    .aria_label(text::filter_groups(l))
                                    .appearance(false),
                            ),
                        ),
                )
                .child(
                    div()
                        .id("move-options")
                        .role(Role::ListBox)
                        .aria_label(text::move_to_group(l))
                        .v_flex()
                        .py(px(LABEL_GAP))
                        .max_h(px(PICKER_LIST_HEIGHT))
                        .overflow_y_scroll()
                        .track_scroll(&picker.scroll)
                        .children(options),
                )
                .children(said.map(|said| {
                    LiveRegion::new("move-status", said)
                        .absolute()
                        .size_0()
                        .overflow_hidden()
                }))
                .child(
                    div()
                        .flex_none()
                        .px(px(ITEM_GAP))
                        .py(px(INLINE_GAP))
                        .border_t_1()
                        .border_color(color(p.rule))
                        .text_size(px(TEXT_SECONDARY))
                        .text_color(color(p.ink_soft))
                        .child(text::move_hint(l)),
                )
                .into_any_element(),
        )
    }
}
