// SPDX-License-Identifier: GPL-3.0-or-later

//! The fixed lists of the tasks: Today, Inbox, Scheduled and All. The header and, where
//! there is one, the field to write a new task stay; the list scrolls under them.

use gpui_kit::base::Popup;
use gpui_kit::component::{
    Icon, IconName, StyledExt as _,
    input::{Input, InputState},
    scroll::{Scrollbar, ScrollbarAxis},
};
use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, AnyElement, App, ClipboardItem, Context, Div, ElementId, Entity, Focusable as _, Hsla,
    KeyDownEvent, Point, Role, SharedString, TestSupportExt as _, Window, canvas, div, px,
    relative,
};
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use open_productivity_core::dates::Date;
use open_productivity_core::{Group, GroupId, Language, Task, TaskId, task_lists};

use crate::app::view::AppView;
use crate::components::controls::chip::{Chip, ChipLook};
use crate::components::controls::disclosure::Disclosure;
use crate::components::controls::framed_field_focus;
use crate::components::parts::{breakable_name, display, follow, grid_cell, label_text, title};
use crate::design::scale::*;
use crate::design::theme::{self, Palette, color};
use crate::design::ticks::{self, Ticker};
use crate::design::transitions;
use crate::screens::layout;
use crate::screens::tasks::controls::{RowDetail, RowFocus, TaskRow};
use crate::screens::tasks::drag::{DragSource, Dragged, Mark};
use crate::screens::tasks::motions::FoldKey;
use crate::screens::tasks::move_picker;
use crate::screens::tasks::rows::merge;
use crate::state::{Section, TaskList};
use crate::text;

pub(crate) fn row_id(id: TaskId) -> ElementId {
    ElementId::Name(format!("task-{id}").into())
}

/// The box of a row, which completes the task without opening it.
pub(crate) fn box_id(id: TaskId) -> ElementId {
    ElementId::Name(format!("check-{id}").into())
}

/// What a row that leaves is painted with: what it was last drawn with.
pub(crate) struct Face {
    title: SharedString,
    detail: RowDetail,
    completed: bool,
}

/// The part of a list a row is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Part {
    Overdue,
    Today,
    /// A later day of Scheduled.
    Day(Date),
    /// The pending of Inbox, and a group's own.
    Pending,
    /// Those of a subgroup, in the list of its group.
    Subgroup(GroupId),
    /// Those of the inbox (`None`) or of a group, in All.
    Section(Option<GroupId>),
    Completed,
}

/// The tasks of a list, part by part, in the order they are shown. Empty parts are left out,
/// but not those of the subgroups.
fn parts<'a>(
    tasks: &'a [Task],
    groups: &'a [Group],
    list: TaskList,
    today: Date,
) -> Vec<(Part, Vec<&'a Task>)> {
    let done = || {
        tasks
            .iter()
            .filter(|task| task.completed_at.is_some())
            .collect()
    };
    let mut parts: Vec<(Part, Vec<&Task>)> = match list {
        TaskList::Today => {
            let found = task_lists::today_list(tasks, today);
            vec![
                (Part::Overdue, found.overdue),
                (Part::Today, found.today),
                (Part::Completed, found.completed_today),
            ]
        }
        TaskList::Inbox => vec![
            (Part::Pending, task_lists::inbox(tasks)),
            (
                Part::Completed,
                tasks
                    .iter()
                    .filter(|task| task.completed_at.is_some() && task.group.is_none())
                    .collect(),
            ),
        ],
        TaskList::All => task_lists::all_by_group(tasks, groups)
            .into_iter()
            .map(|(group, tasks)| (Part::Section(group.map(|group| group.id)), tasks))
            .chain([(Part::Completed, done())])
            .collect(),
        TaskList::Scheduled => {
            let mut overdue = Vec::new();
            let mut days = Vec::new();
            for (date, mut day) in task_lists::scheduled(tasks, today) {
                if date < today {
                    overdue.append(&mut day);
                } else if date == today {
                    days.push((Part::Today, day));
                } else {
                    days.push((Part::Day(date), day));
                }
            }
            days.insert(0, (Part::Overdue, overdue));
            days
        }
        TaskList::Group(id) => {
            let found = task_lists::group_list(tasks, groups, id);
            let inside: Vec<Option<GroupId>> = std::iter::once(id)
                .chain(found.subgroups.iter().map(|(group, _)| group.id))
                .map(Some)
                .collect();
            let completed = tasks
                .iter()
                .filter(|task| task.completed_at.is_some() && inside.contains(&task.group))
                .collect();
            std::iter::once((Part::Pending, found.tasks))
                .chain(
                    found
                        .subgroups
                        .into_iter()
                        .map(|(group, tasks)| (Part::Subgroup(group.id), tasks)),
                )
                .chain([(Part::Completed, completed)])
                .collect()
        }
    };
    parts.retain(|(part, tasks)| !tasks.is_empty() || matches!(part, Part::Subgroup(_)));
    parts
}

/// How many pending tasks a list has: the number beside its name.
pub(crate) fn pending_in(tasks: &[Task], groups: &[Group], list: TaskList, today: Date) -> usize {
    parts(tasks, groups, list, today)
        .iter()
        .filter(|(part, _)| *part != Part::Completed)
        .map(|(_, tasks)| tasks.len())
        .sum()
}

impl AppView {
    /// The list on screen; Today while the tasks are not shown.
    pub(crate) fn list(&self) -> TaskList {
        match self.session.section {
            Section::Tasks(list) => list,
            Section::Home | Section::Settings => TaskList::Today,
        }
    }

    /// "Cocina" under Hogar is "Hogar › Cocina"; empty if there is no such group.
    pub(crate) fn group_path(&self, id: GroupId) -> String {
        let Some(group) = self.session.group(id) else {
            return String::new();
        };
        match group.parent.and_then(|parent| self.session.group(parent)) {
            Some(parent) => text::group_path(&parent.name, &group.name),
            None => group.name.clone(),
        }
    }

    /// The name of a list or of a group, as its title says it.
    pub(crate) fn view_name(&self, list: TaskList) -> String {
        match list {
            TaskList::Group(id) => self
                .session
                .group(id)
                .map(|group| group.name.clone())
                .unwrap_or_default(),
            _ => text::list_title(self.session.language(), list).to_string(),
        }
    }

    /// What is kept of a list that is left.
    pub(crate) fn reset_list(&mut self, cx: &mut Context<Self>) {
        self.completed_open = false;
        self.overdue_open = false;
        self.rows.clear();
        self.task_reveal = None;
        self.task_scroll.set_offset(Point::default());
        self.reschedule.update(cx, |menu, cx| menu.close(cx));
        self.panel.overlay = false;
        self.picker.open = None;
        self.motions.reset();
        self.reschedule.update(cx, |menu, _| menu.forget_motion());
        self.announcement = SharedString::default();
    }

    /// Whether the rows of a part are shown: some parts open and close.
    fn part_open(&self, part: Part) -> bool {
        match part {
            Part::Completed => self.completed_open,
            Part::Overdue => self.list() != TaskList::Today || self.overdue_open,
            Part::Today | Part::Day(_) | Part::Pending | Part::Subgroup(_) | Part::Section(_) => {
                true
            }
        }
    }

    /// The rows on screen, in order. The tasks of a part that is closed are not among them.
    pub(crate) fn shown_rows(&self) -> Vec<(Part, TaskId)> {
        if !matches!(self.session.section, Section::Tasks(_)) {
            return Vec::new();
        }
        parts(
            self.session.tasks(),
            self.session.groups(),
            self.list(),
            self.today(),
        )
        .into_iter()
        .filter(|(part, _)| self.part_open(*part))
        .flat_map(|(part, tasks)| tasks.into_iter().map(move |task| (part, task.id)))
        .collect()
    }

    pub(crate) fn row_focus(&mut self, id: TaskId, cx: &mut Context<Self>) -> RowFocus {
        self.task_focus
            .entry(id)
            .or_insert_with(|| RowFocus::new(cx))
            .clone()
    }

    /// When the row with the focus left the list, or its part of it, whatever the reason
    /// (completed, deleted, another date, midnight), the focus goes to the row that takes its
    /// place: the next of its part, or the one before. Failing that, the task itself where it
    /// is now, any row around, or the field.
    pub(crate) fn follow_rows(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.shown_rows();
        let before = std::mem::replace(&mut self.rows, shown.clone());
        // Whether the focus was on the box of a row or on the rest of it.
        let focused = before.iter().enumerate().find_map(|(place, (group, id))| {
            let row = self.task_focus.get(id)?;
            let on_box = row.check.is_focused(window);
            (on_box || row.body.is_focused(window)).then_some((place, *group, *id, on_box))
        });
        let Some((place, group, id, on_box)) = focused else {
            self.drop_dead_focus(&shown, window, cx);
            return;
        };
        if shown.contains(&(group, id)) {
            return;
        }
        let around = before[place + 1..]
            .iter()
            .chain(before[..place].iter().rev());
        let same_part = around
            .clone()
            .find(|(part, other)| *part == group && shown.contains(&(group, *other)));
        let next = same_part
            .map(|(_, other)| *other)
            .or_else(|| shown.iter().any(|(_, other)| *other == id).then_some(id))
            .or_else(|| {
                around
                    .map(|(_, other)| *other)
                    .find(|other| shown.iter().any(|(_, shown)| shown == other))
            });
        match next {
            Some(next) => {
                let row = self.row_focus(next, cx);
                if on_box { row.check } else { row.body }.focus(window, cx);
            }
            None => self.focus_row(None, window, cx),
        }
    }

    /// Another list may not draw what had the focus, and Tab goes nowhere from there.
    fn drop_dead_focus(
        &mut self,
        shown: &[(Part, TaskId)],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The list of groups was put away with the focus in it.
        if self.picker.open.is_none() && self.picker.focus.contains_focused(window, cx) {
            window.blur(cx);
        }
        if !matches!(self.session.section, Section::Tasks(_)) {
            return;
        }
        let row = self.task_focus.iter().any(|(id, row)| {
            (row.check.is_focused(window) || row.body.is_focused(window))
                && !shown.iter().any(|(_, shown)| shown == id)
        });
        let field = self.list() == TaskList::Scheduled
            && self.task_input.focus_handle(cx).is_focused(window);
        let button =
            self.list() != TaskList::Today && self.reschedule.read(cx).has_focus(window, cx);
        if row || field || button {
            window.blur(cx);
        }
    }

    /// The row of the task, if it is on screen; else the field where tasks are written, and
    /// in a list without one, its first row.
    pub(crate) fn focus_row(
        &mut self,
        id: Option<TaskId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shown = self.shown_rows();
        let has_field = self.list() != TaskList::Scheduled;
        let row = id
            .filter(|id| shown.iter().any(|(_, other)| other == id))
            .or_else(|| {
                (!has_field)
                    .then(|| shown.first().map(|(_, id)| *id))
                    .flatten()
            });
        match row {
            Some(id) => self.row_focus(id, cx).body.focus(window, cx),
            None if has_field => self
                .task_input
                .update(cx, |input, cx| input.focus(window, cx)),
            None => window.blur(cx),
        }
    }

    pub(crate) fn add_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let list = self.list();
        // Scheduled has no field.
        if list == TaskList::Scheduled {
            return;
        }
        let typed = self.task_input.read(cx).value();
        let date = (list == TaskList::Today).then(|| self.today());
        let group = match list {
            TaskList::Group(id) => Some(id),
            _ => None,
        };
        if let Some(id) = self.session.add_task_in(&typed, group, date) {
            self.task_input
                .update(cx, |input, cx| input.set_value("", window, cx));
            // The new one is brought into view.
            self.task_reveal = self.shown_rows().iter().position(|(_, other)| *other == id);
        }
        self.changed(cx);
        cx.notify();
    }

    /// Moves every pending overdue task to `date`.
    pub(crate) fn reschedule_overdue(
        &mut self,
        date: Date,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ids: Vec<TaskId> = task_lists::today_list(self.session.tasks(), self.today())
            .overdue
            .iter()
            .map(|task| task.id)
            .collect();
        self.session.reschedule(&ids, date);
        self.changed(cx);
        cx.notify();
        // The button that had the focus is gone with the last overdue one.
        let none_left = task_lists::today_list(self.session.tasks(), self.today())
            .overdue
            .is_empty();
        if none_left {
            self.focus_row(ids.first().copied(), window, cx);
        }
    }

    /// The keys of a row besides those of its controls.
    fn key_on_task(
        &mut self,
        id: TaskId,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Over the row, the list of groups has keys of its own.
        if self.picker.open.is_some() {
            return;
        }
        let key = event.keystroke.key.as_str();
        let m = &event.keystroke.modifiers;
        if key == "m" && m.control && m.shift && !m.alt && !m.platform {
            cx.stop_propagation();
            self.open_picker(id, move_picker::From::Row, window, cx);
        } else if matches!(key, "up" | "down") && m.alt && !m.control && !m.shift && !m.platform {
            cx.stop_propagation();
            self.move_task_by(id, key == "down", cx);
        }
    }

    /// Up or down among the pending tasks of its group or of the inbox, in the lists that
    /// are ordered by hand. The focus goes with it, and where it is now is announced.
    fn move_task_by(&mut self, id: TaskId, down: bool, cx: &mut Context<Self>) {
        if !matches!(self.list(), TaskList::Inbox | TaskList::Group(_)) {
            return;
        }
        let rows = self.shown_rows();
        let Some(&(part, _)) = rows.iter().find(|(_, other)| *other == id) else {
            return;
        };
        if part == Part::Completed {
            return;
        }
        let among: Vec<TaskId> = rows
            .iter()
            .filter(|(other, _)| *other == part)
            .map(|(_, id)| *id)
            .collect();
        let Some(at) = among.iter().position(|&other| other == id) else {
            return;
        };
        let to = if down { at + 1 } else { at.wrapping_sub(1) };
        if to >= among.len() {
            return;
        }
        let Some(task) = self.session.tasks().iter().find(|task| task.id == id) else {
            return;
        };
        let (group, name) = (task.group, task.title.clone());
        if self.session.move_task(&id, group, Some(to)) {
            self.announce_move(&name, to, among.len());
        }
        self.changed(cx);
        cx.notify();
    }

    pub(crate) fn announce_move(&mut self, name: &str, at: usize, count: usize) {
        self.announcement = text::moved_to(self.session.language(), name, at + 1, count).into();
    }

    /// Completes the task or takes the completion back.
    pub(crate) fn toggle_task(&mut self, id: TaskId, window: &mut Window, cx: &mut Context<Self>) {
        // A number written and not confirmed goes with the task that is completed.
        self.commit_repeat(window, cx);
        let Some(task) = self.session.tasks().iter().find(|task| task.id == id) else {
            return;
        };
        let completed = task.completed_at.is_some();
        let now = (self.time)().zoned();
        self.session.set_task_completed(&id, !completed, &now);
        self.changed(cx);
        cx.notify();
    }

    /// `w` is the width right of the sidebar.
    pub(crate) fn tasks_screen(
        &mut self,
        list: TaskList,
        w: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let l = self.session.language();
        let p = theme::palette(cx);
        let rule = color(p.rule);
        let fixed = layout::panel_fixed(w);
        if fixed {
            self.panel.overlay = false;
            // Beside the list the panel needs no button: the focus would go with it.
            if self.panel.button.is_focused(window) {
                window.blur(cx);
            }
        } else if !self.panel.overlay && self.panel.focus.contains_focused(window, cx) {
            // What had the focus is put away with the panel.
            self.panel.button.focus(window, cx);
        }
        if !fixed && !self.panel.overlay {
            // Nothing is left open where it cannot be seen.
            self.reset_panel();
        }
        let beside = layout::detail_beside(w);
        let arrived = self
            .motions
            .detail
            .appear(self.detail.is_some(), window, cx);
        self.motions.panel.appear(self.panel.overlay, window, cx);
        let shown = self.picker.open.is_some();
        self.motions.picker.appear(shown, window, cx);
        let detail = self.detail_panel(beside, arrived, window, cx);
        let shown_beside = beside && detail.is_some();
        let list_w = w - if fixed { PANEL_WIDTH } else { 0. };
        let lay = layout::tasks(if shown_beside {
            list_w - DETAIL_WIDTH
        } else {
            list_w
        });
        let panel = (fixed || self.panel.overlay).then(|| self.task_panel(!fixed, window, cx));
        let today = self.today();
        let pending = pending_in(self.session.tasks(), self.session.groups(), list, today);
        let title = self.view_name(list);
        let parent = match list {
            TaskList::Group(id) => self
                .session
                .group(id)
                .and_then(|group| group.parent)
                .and_then(|id| self.session.group(id))
                .map(|parent| (parent.id, parent.name.clone())),
            _ => None,
        };
        let crumb = parent.map(|(id, name)| {
            let app = cx.weak_entity();
            Chip::new("tasks-parent", format!("{name} ›"))
                .look(ChipLook::Plain)
                .on_press(move |_, cx| {
                    app.update(cx, |this, cx| {
                        this.go_to(Section::Tasks(TaskList::Group(id)), cx)
                    })
                    .ok();
                })
        });
        let unknown = self.session.tasks_unknown();
        let settings = self.date_settings();
        self.reschedule
            .update(cx, |menu, cx| menu.set(settings, window, cx));

        let lists_button = (!fixed).then(|| self.lists_button(cx));
        let header = div()
            .id("tasks-header")
            .test_support()
            .flex_none()
            .h_flex()
            .items_end()
            .justify_between()
            .gap(px(BLOCK_GAP))
            .px(px(lay.pad_x))
            .pt(px(lay.head_pad_top))
            .pb(px(lay.head_pad_bottom))
            .border_b_1()
            .border_color(rule)
            .children(lists_button)
            .child(
                div()
                    .flex_1()
                    .v_flex()
                    .items_start()
                    .min_w_0()
                    .gap(px(INLINE_GAP))
                    .children(crumb)
                    .child(
                        display(lay.title_px, 1.)
                            .id("tasks-title")
                            .test_support()
                            .role(Role::Heading)
                            .aria_label(title.clone())
                            .max_w_full()
                            .child(breakable_name(&title)),
                    )
                    .children((!matches!(list, TaskList::Group(_))).then(|| {
                        let note = text::list_note(l, list, today);
                        div()
                            .id("tasks-note")
                            .test_support()
                            .role(Role::Label)
                            .aria_label(note.clone())
                            .text_size(px(TEXT))
                            .line_height(relative(1.4))
                            .text_color(color(p.ink_soft))
                            .child(note)
                    })),
            )
            .when(!unknown, |this| {
                let said = text::pending_with_shortcut(l, pending, list);
                this.child(
                    label_text(p)
                        .id("tasks-count")
                        .test_support()
                        .role(Role::Label)
                        .aria_label(said.clone())
                        .flex_none()
                        .child(said),
                )
            });

        let field =
            (list != TaskList::Scheduled).then(|| self.new_task_field(list, &lay, window, cx));

        // With the detail in its place, what changes in the list is not seen.
        let hidden = detail.is_some() && !beside;
        let body = if unknown {
            self.motions.tasks = Default::default();
            unknown_tasks(l, p, &lay)
        } else {
            self.task_lists(list, &lay, hidden, window, cx)
        };
        let scroll = self.task_scroll.clone();
        let rows = div()
            .id("tasks-list")
            .test_support()
            .flex_1()
            .min_h_0()
            .relative()
            .child(self.marks.measure(Mark::ListView))
            .child(
                div()
                    .id("tasks-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    .child(body),
            )
            .child(
                div().absolute().inset_0().child(
                    Scrollbar::new(&scroll)
                        .id("tasks-bar")
                        .axis(ScrollbarAxis::Vertical)
                        .viewport_from_layout(),
                ),
            );

        let screen = div()
            .id("tasks")
            .test_support()
            .size_full()
            .relative()
            .h_flex()
            // Below the list and the detail, so Esc closes it from either.
            .on_key_down(cx.listener(Self::escape_tasks));
        let (beside_list, over) = if fixed { (panel, None) } else { (None, panel) };
        let screen = screen.children(beside_list);
        let list_part = div()
            .v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(header)
            .children(field)
            .child(rows);
        match detail {
            // It takes the place of the list.
            Some(detail) if !beside => {
                screen.child(div().flex_1().min_w_0().h_full().child(detail))
            }
            detail => screen.child(list_part).children(detail),
        }
        .children(over)
        .into_any_element()
    }

    /// Where a new task is written. In Today it says, and does, that it is for today.
    fn new_task_field(
        &mut self,
        list: TaskList,
        lay: &layout::Tasks,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let l = self.session.language();
        let p = theme::palette(cx);
        let asked: SharedString = match list {
            TaskList::Today => text::add_task_today(l).into(),
            TaskList::Group(_) => text::add_task_in(l, &self.view_name(list)).into(),
            _ => text::add_task(l).into(),
        };
        if self.field_for != asked {
            self.field_for = asked.clone();
            self.task_input.update(cx, |input, cx| {
                input.set_placeholder(asked.clone(), window, cx)
            });
        }
        // Its border is always the wide one, so the focus needs a line of its own.
        let writing = self.task_input.focus_handle(cx).is_focused(window);
        div()
            .flex_none()
            .bg(color(p.sheet))
            .px(px(lay.pad_x))
            .py(px(lay.field_pad_y))
            .border_b_1()
            .border_color(color(p.rule))
            .child(
                div()
                    .id("task-field")
                    .test_support()
                    .relative()
                    .h_flex()
                    .items_center()
                    .h(px(FIELD_HEIGHT))
                    .gap(px(LABEL_GAP))
                    .px(px(ROW_PAD))
                    .border_2()
                    .border_color(color(p.ink))
                    .child(Icon::new(IconName::Plus).size(px(ICON)).flex_none())
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&self.task_input)
                                .id("task-new")
                                .aria_label(asked)
                                .appearance(false)
                                .on_paste(paste_in_one_line(self.task_input.clone())),
                        ),
                    )
                    .when(lay.hint, |this| {
                        this.child(label_text(p).flex_none().child(text::add_task_hint(l)))
                    })
                    .when(writing, |this| this.child(framed_field_focus(color(p.ink)))),
            )
    }

    fn task_lists(
        &mut self,
        list: TaskList,
        lay: &layout::Tasks,
        hidden: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let l = self.session.language();
        let p = theme::palette(cx);
        let today = self.today();
        let tasks = self.session.tasks().to_vec();
        let all_groups = self.session.groups().to_vec();
        self.task_focus
            .retain(|id, _| tasks.iter().any(|task| task.id == *id));
        let parts = parts(&tasks, &all_groups, list, today);
        // The group each row is in, where no title or heading says it.
        let paths: HashMap<GroupId, String> = all_groups
            .iter()
            .map(|group| (group.id, self.group_path(group.id)))
            .collect();
        // Inbox and All with no task at all, and Today and Scheduled with none of theirs.
        let empty = match list {
            TaskList::Today => Some((text::nothing_today_title(l), text::nothing_today_body(l))),
            TaskList::Scheduled => Some((
                text::nothing_scheduled_title(l),
                text::nothing_scheduled_body(l),
            )),
            TaskList::Inbox | TaskList::All => {
                Some((text::no_tasks_title(l), text::no_tasks_body(l)))
            }
            TaskList::Group(_) => {
                Some((text::no_group_tasks_title(l), text::no_group_tasks_body(l)))
            }
        };
        // What was drawn before, to see what arrives, leaves or changes place.
        let mut rows = std::mem::take(&mut self.motions.tasks);
        let now = cx.background_executor().now();
        let live: Vec<(Part, TaskId)> = parts
            .iter()
            .flat_map(|(part, tasks)| tasks.iter().map(|task| (*part, task.id)))
            .collect();
        let still = hidden || transitions::still(cx) || self.drag.is_some();
        let epoch = cx.global::<ticks::Epoch>().0;
        rows.update(epoch, &live, now, still, |id, face| {
            // Completed now, and not when it was drawn: the box is seen filling first.
            let ticked = face.is_some_and(|face| !face.completed)
                && tasks
                    .iter()
                    .any(|task| task.id == *id && task.completed_at.is_some());
            if ticked {
                transitions::STAGGER + transitions::TICK
            } else {
                Duration::ZERO
            }
        });
        // Those of a closed part, never painted or out of view are not waited for.
        rows.forget_leaving(|item| {
            !self.part_open(item.part) || item.face.is_none() || item.out_of_view(&self.task_scroll)
        });
        let going = rows.items().iter().any(|item| item.leaving());
        if parts.is_empty()
            && !going
            && let Some((said, body)) = empty
        {
            self.motions.tasks = rows;
            return no_tasks(said, body, p, lay);
        }

        // The rows on screen, in order: what the arrows walk along.
        let on_screen = self.shown_rows();
        let shown: Vec<RowFocus> = on_screen
            .iter()
            .map(|&(_, id)| self.row_focus(id, cx))
            .collect();
        let reveal = self.task_reveal.take();
        let added = reveal.and_then(|place| on_screen.get(place).map(|&(_, id)| id));
        // The row that the list of groups hangs from.
        let picking = self
            .picker
            .open
            .as_ref()
            .filter(|picker| picker.from == move_picker::From::Row)
            .map(|picker| picker.task);
        let mut popup = picking.and_then(|_| self.picker_popup(cx));
        let open_id = self.detail_id();
        let marks = self.marks.clone();
        let dragged = self.dragged();
        let mut place = 0;
        let first_weekday = self.session.first_weekday();
        // What a screen reader says of a row and what is drawn under its title.
        let describe = |part: Part, task: &Task| {
            let completed = task.completed_at.is_some();
            let due = task.due.and_then(|due| {
                // A completed task is not late.
                let past = due.date < today && !completed;
                // The list, or the heading over the row, already says the day.
                let said_above = match list {
                    TaskList::Today => due.date == today,
                    TaskList::Scheduled => !matches!(part, Part::Overdue),
                    TaskList::Inbox | TaskList::All | TaskList::Group(_) => false,
                };
                let said = if said_above {
                    text::time_of_day(l, due.time?)
                } else {
                    text::due_short(l, due.date, due.time, today)
                };
                Some((said, past))
            });
            // All says it in its headings, except for the completed.
            let says_group = matches!(list, TaskList::Today | TaskList::Scheduled)
                || (list == TaskList::All && part == Part::Completed);
            let place_name = task
                .group
                .filter(|_| says_group)
                .and_then(|id| paths.get(&id));
            let steps = (!task.subtasks.is_empty()).then(|| {
                let done = task.subtasks.iter().filter(|s| s.completed_at.is_some());
                (done.count(), task.subtasks.len())
            });
            // A completed one keeps its rule, but only the pending one is going to come back.
            let summary = task
                .recurrence
                .as_ref()
                .filter(|_| !completed)
                .map(|rule| text::repeat_summary(l, rule, first_weekday));
            let name = text::task_row_name(
                l,
                &task.title,
                place_name.map(String::as_str),
                due.as_ref().map(|(said, past)| (said.as_str(), *past)),
                steps,
                (task.urgent, task.important),
                summary.as_deref(),
            );
            let detail = RowDetail {
                place: place_name.map(|name| name.clone().into()),
                due: due.map(|(said, past)| (said.into(), past)),
                steps: steps
                    .map(|(done, count)| (done * 1000 + count, format!("{done}/{count}").into())),
                repeats: summary.map(Into::into),
                urgent: task.urgent.then(|| text::urgent(l).into()),
                important: task.important.then(|| text::important(l).into()),
            };
            (name, detail)
        };
        let task_scroll = self.task_scroll.clone();
        let mut row = |part: Part,
                       task: &Task,
                       moving: bool,
                       was_moving: &Rc<Cell<bool>>,
                       wanted: &Rc<Cell<bool>>,
                       window: &mut Window,
                       cx: &mut Context<Self>| {
            let id = task.id;
            let (follows, drawn) = follow(("task-follow", place), &task_scroll, window, cx);
            let app = cx.weak_entity();
            let opener = app.clone();
            let completed = task.completed_at.is_some();
            let (name, detail) = describe(part, task);
            let face = Face {
                title: task.title.clone().into(),
                detail: detail.clone(),
                completed,
            };
            let previous = place.checked_sub(1).map(|i| shown[i].clone());
            let next = shown.get(place + 1).cloned();
            let new = reveal == Some(place);
            let scroll = task_scroll.clone();
            let focus = shown[place].clone();
            // While it moves, and as it stops, what is wanted in view is kept there: the row
            // that was added, and the one the keyboard is on.
            let keep = was_moving.replace(moving) || moving;
            if !keep {
                wanted.set(false);
            }
            if new {
                wanted.set(true);
            }
            let on_it = window.last_input_was_keyboard()
                && (focus.body.is_focused(window) || focus.check.is_focused(window));
            let follow_it = new || keep && (wanted.get() || on_it);
            place += 1;
            let element = div()
                .id(("task-item", place - 1))
                .role(Role::ListItem)
                .track_focus(&follows)
                .relative()
                .flex_none()
                .border_b_1()
                .border_color(color(p.rule))
                .child(marks.measure(Mark::Row(part, id)))
                .child(
                    canvas(
                        move |bounds, window, _| {
                            drawn.set(bounds);
                            let below = bounds.bottom() - scroll.bounds().bottom();
                            if follow_it && below > px(0.) {
                                let mut at = scroll.offset();
                                at.y -= below;
                                scroll.set_offset(at);
                                window.refresh();
                            }
                        },
                        |_, (), _, _| {},
                    )
                    .absolute()
                    .size_full(),
                )
                .on_key_down(cx.listener(move |this, event, window, cx| {
                    this.key_on_task(id, event, window, cx)
                }))
                .child({
                    let drag = (!completed).then(|| DragSource {
                        app: app.clone(),
                        item: Dragged::Task(id),
                        title: task.title.clone().into(),
                    });
                    let task_row = TaskRow::new(
                        row_id(id),
                        box_id(id),
                        name,
                        text::complete_task(l, &task.title),
                        breakable_name(&task.title),
                        completed,
                        focus,
                    )
                    .neighbours(previous, next)
                    .detail(detail)
                    .open(open_id == Some(id))
                    .drag(drag, dragged == Some(Dragged::Task(id)))
                    .on_open(move |window, cx| {
                        opener
                            .update(cx, |this, cx| this.open_detail(id, window, cx))
                            .ok();
                    })
                    .on_press(move |window, cx| {
                        app.update(cx, |this, cx| this.toggle_task(id, window, cx))
                            .ok();
                    });
                    match popup.take_if(|_| picking == Some(id)) {
                        Some(popup) => Popup::new("move-popup", task_row)
                            .anchor(Anchor::TopRight)
                            .offset(px(HAIR_GAP))
                            .w_full()
                            .content(popup)
                            .into_any_element(),
                        None => task_row.into_any_element(),
                    }
                });
            (element, face)
        };

        let mut body = div()
            .relative()
            .v_flex()
            .child(self.marks.measure(Mark::Body))
            .px(px(lay.pad_x))
            // The headings of Scheduled bring their own space.
            .when(list != TaskList::Scheduled, |this| {
                this.pt(px(lay.list_pad_top))
            })
            .pb(px(lay.list_pad_bottom));
        // The parts there are, and those with rows still leaving them.
        let mut left: Vec<Part> = rows.items().iter().map(|item| item.part).collect();
        left.dedup();
        let current: Vec<Part> = parts.iter().map(|(part, _)| *part).collect();
        let mut items_of: HashMap<Part, Vec<usize>> = HashMap::new();
        for (at, item) in rows.items().iter().enumerate() {
            items_of.entry(item.part).or_default().push(at);
        }
        let mut live_parts = 0;
        for (position, part) in merge(&left, &current).into_iter().enumerate() {
            let items = items_of.remove(&part).unwrap_or_default();
            let listed = parts.iter().find(|(other, _)| *other == part);
            let tasks: &[&Task] = listed.map_or(&[], |(_, tasks)| tasks);
            let count = tasks.len();
            // Only rows that leave are left: what heads them has no names or presses.
            let gone = listed.is_none();
            let index = live_parts;
            live_parts += usize::from(!gone);
            let open = self.part_open(part);
            if gone && !open {
                continue;
            }
            let turned = match FoldKey::of(part) {
                Some(key) => self.motions.fold(key, open, window, cx).0,
                None => 1.,
            };
            // Apart from the part before it.
            let apart = position > 0;
            let label = match part {
                Part::Completed if gone => Some(("tasks-completed", String::new())),
                Part::Overdue if gone && list == TaskList::Today => {
                    Some(("tasks-overdue", String::new()))
                }
                Part::Completed => {
                    let app = cx.weak_entity();
                    body = body.child(
                        div()
                            .flex_none()
                            .when(apart, |this| this.mt(px(PANEL_PAD)))
                            .child(
                                Disclosure::new(
                                    "tasks-completed-toggle",
                                    text::completed_toggle(l, count),
                                    text::completed(l),
                                    count,
                                    open,
                                )
                                .turned(turned)
                                // At the start of the list the edge of the field is just
                                // over it.
                                .ruled_above(apart)
                                .on_press(move |_, cx| {
                                    app.update(cx, |this, cx| {
                                        this.completed_open = !this.completed_open;
                                        cx.notify();
                                    })
                                    .ok();
                                }),
                            ),
                    );
                    Some(("tasks-completed", text::completed_tasks(l).to_string()))
                }
                Part::Overdue if list == TaskList::Today => {
                    let app = cx.weak_entity();
                    body = body.child(
                        div()
                            .flex_none()
                            .h_flex()
                            .items_center()
                            .gap(px(CONTROL_GAP))
                            .border_b_1()
                            .border_color(color(p.rule))
                            .child(
                                div().flex_1().min_w_0().child(
                                    Disclosure::new(
                                        "tasks-overdue-toggle",
                                        text::overdue_toggle(l, count),
                                        text::overdue(l),
                                        count,
                                        open,
                                    )
                                    .turned(turned)
                                    .unruled()
                                    .alarm()
                                    .on_press(move |_, cx| {
                                        app.update(cx, |this, cx| {
                                            this.overdue_open = !this.overdue_open;
                                            cx.notify();
                                        })
                                        .ok();
                                    }),
                                ),
                            )
                            .child(self.reschedule.clone()),
                    );
                    Some(("tasks-overdue", text::overdue_tasks(l).to_string()))
                }
                Part::Pending => Some(("tasks-pending", text::pending_tasks(l).to_string())),
                Part::Today if list == TaskList::Today => {
                    if apart {
                        body = body.child(div().flex_none().h(px(ITEM_GAP)));
                    }
                    Some(("tasks-today", text::pending_tasks(l).to_string()))
                }
                Part::Overdue
                | Part::Today
                | Part::Day(_)
                | Part::Subgroup(_)
                | Part::Section(_) => {
                    let (said, aside) = match part {
                        Part::Overdue => {
                            (text::overdue(l).to_string(), text::tasks_count(l, count))
                        }
                        Part::Today => (
                            text::today_shortcut(l).to_string(),
                            text::date_short(l, today),
                        ),
                        Part::Day(date) if today.tomorrow().ok() == Some(date) => {
                            (text::tomorrow(l).to_string(), text::date_short(l, date))
                        }
                        Part::Day(date) => (text::date_short(l, date), String::new()),
                        Part::Subgroup(id) => {
                            (self.view_name(TaskList::Group(id)), count.to_string())
                        }
                        Part::Section(Some(id)) => (self.group_path(id), count.to_string()),
                        Part::Section(None) => (
                            text::list_title(l, TaskList::Inbox).to_string(),
                            count.to_string(),
                        ),
                        Part::Pending | Part::Completed => Default::default(),
                    };
                    let name = if aside.is_empty() {
                        said.clone()
                    } else {
                        format!("{said}, {aside}")
                    };
                    let overdue = part == Part::Overdue;
                    let heading = div()
                        .relative()
                        .flex_none()
                        .h_flex()
                        .items_end()
                        .gap(px(CONTROL_GAP))
                        .mt(px(BLOCK_GAP))
                        .pl(px(INLINE_GAP))
                        .pb(px(INLINE_GAP))
                        .border_b_1()
                        .border_color(color(p.ink))
                        .child(
                            title(TEXT)
                                .when(overdue, |this| this.text_color(color(p.error)))
                                .child(said),
                        );
                    let counted =
                        matches!(part, Part::Overdue | Part::Subgroup(_) | Part::Section(_));
                    let aside = if counted {
                        let key = format!("heading-{part:?}");
                        Ticker::new(key, count, aside).into_any_element()
                    } else {
                        aside.into_any_element()
                    };
                    // A group that was deleted has no name left to head its rows with.
                    let nameless = matches!(
                        part,
                        Part::Subgroup(id) | Part::Section(Some(id))
                            if !all_groups.iter().any(|group| group.id == id)
                    );
                    let heading = if gone {
                        heading
                            .debug_selector(|| "heading-leaving".into())
                            .into_any_element()
                    } else {
                        heading
                            .child(label_text(p).flex_none().child(aside))
                            .id(("tasks-day", index))
                            .test_support()
                            .role(Role::Heading)
                            .aria_label(name.clone())
                            .child(self.marks.measure(Mark::Heading(part)))
                            .into_any_element()
                    };
                    if !nameless {
                        body = body.child(heading);
                    }
                    Some(("tasks-day-list", text::tasks_of(l, &name)))
                }
            };
            let Some((id, said)) = label.filter(|_| turned > 0.) else {
                continue;
            };
            let id: ElementId = if id == "tasks-day-list" {
                (id, index).into()
            } else {
                id.into()
            };
            let list = if open {
                let by_id: HashMap<TaskId, &Task> =
                    tasks.iter().map(|&task| (task.id, task)).collect();
                let mut drawn_rows = Vec::new();
                for &at in &items {
                    let item = &rows.items()[at];
                    let id = item.key;
                    // The one to be seen is not hurried.
                    let wanted = item.wanted.get() || added == Some(id);
                    if !wanted && item.out_of_view(&task_scroll) {
                        item.hurry();
                    }
                    let look = item.look(now);
                    if look.moving {
                        window.request_animation_frame();
                    }
                    let (drawn_row, face) = if item.leaving() {
                        let Some(face) = &item.face else { continue };
                        let ghost = leaving_row(id, face, look.check, color(p.rule), cx);
                        (ghost, None)
                    } else {
                        let Some(task) = by_id.get(&id) else { continue };
                        let moving = look.moving || turned < 1.;
                        let (element, face) = row(
                            part,
                            task,
                            moving,
                            &item.was_moving,
                            &item.wanted,
                            window,
                            cx,
                        );
                        (element.into_any_element(), Some(face))
                    };
                    drawn_rows.push(item.frame(look, drawn_row));
                    if face.is_some() {
                        rows.items_mut()[at].face = face;
                    }
                }
                let list = div().relative().v_flex();
                if gone {
                    list.children(drawn_rows).into_any_element()
                } else {
                    list.id(id)
                        .test_support()
                        .role(Role::List)
                        .aria_label(said)
                        .child(self.marks.measure(Mark::List(part)))
                        // No rule above the first row: what is over it has its own.
                        .children(drawn_rows)
                        .into_any_element()
                }
            } else {
                // A part that is closing keeps no focus, names or presses.
                let mut closing = Vec::new();
                for &task in tasks {
                    let (name, detail) = describe(part, task);
                    let row = TaskRow::new(
                        row_id(task.id),
                        box_id(task.id),
                        name,
                        SharedString::default(),
                        breakable_name(&task.title),
                        task.completed_at.is_some(),
                        self.row_focus(task.id, cx),
                    )
                    .detail(detail)
                    .inert();
                    let item = div().flex_none().border_b_1().border_color(color(p.rule));
                    closing.push(item.child(row));
                }
                div()
                    .debug_selector(|| "part-leaving".into())
                    .v_flex()
                    .children(closing)
                    .into_any_element()
            };
            body = body.child(match FoldKey::of(part) {
                Some(key) => self
                    .motions
                    .fold(key, open, window, cx)
                    .1
                    .frame(turned, list)
                    .into_any_element(),
                None => list,
            });
        }
        self.motions.tasks = rows;
        body
    }
}

/// A task only painted, on its way out.
fn leaving_row(
    id: TaskId,
    face: &Face,
    ticking: Option<(f32, f32)>,
    rule: Hsla,
    cx: &mut App,
) -> AnyElement {
    let row = TaskRow::new(
        row_id(id),
        box_id(id),
        SharedString::default(),
        SharedString::default(),
        breakable_name(&face.title),
        face.completed || ticking.is_some(),
        RowFocus::new(cx),
    )
    .detail(face.detail.clone())
    .ticking(ticking)
    .inert();
    div()
        .debug_selector(move || format!("leaving-{id}"))
        .flex_none()
        .border_b_1()
        .border_color(rule)
        .child(row)
        .into_any_element()
}

/// What the list shows with nothing to show: an invitation on the empty grid.
fn no_tasks(said: &'static str, body: &'static str, p: Palette, lay: &layout::Tasks) -> Div {
    notice_cell(p, lay).child(
        card(p)
            .id("tasks-empty")
            .test_support()
            .role(Role::Label)
            .aria_label(format!("{said}. {body}"))
            .child(title(TEXT_SECTION).child(said))
            .child(
                div()
                    .text_size(px(TEXT))
                    .line_height(relative(1.4))
                    .text_color(color(p.ink_soft))
                    .child(body),
            ),
    )
}

/// What the list shows when the tasks could not be read; the notice says why.
fn unknown_tasks(l: Language, p: Palette, lay: &layout::Tasks) -> Div {
    notice_cell(p, lay).child(
        card(p)
            .id("tasks-unknown")
            .test_support()
            .role(Role::Label)
            .aria_label(text::tasks_unknown(l))
            .child(title(TEXT_SECTION).child(text::tasks_unknown(l))),
    )
}

fn notice_cell(p: Palette, lay: &layout::Tasks) -> Div {
    grid_cell(p)
        .v_flex()
        .min_h_full()
        .items_center()
        .justify_center()
        .px(px(lay.pad_x))
        .py(px(PANEL_PAD))
}

fn card(p: Palette) -> Div {
    div()
        .relative()
        .v_flex()
        .gap(px(INLINE_GAP))
        .w_full()
        .max_w(px(CARD_WIDTH))
        .px(px(PANEL_PAD))
        .py(px(PANEL_PAD))
        .bg(color(p.paper))
        .border_1()
        .border_color(color(p.rule))
}

/// The field takes a single line and the library drops the breaks, which would join the
/// words around them: a pasted text with any of them is put in one line first.
pub(crate) fn paste_in_one_line(
    input: Entity<InputState>,
) -> impl Fn(&ClipboardItem, &mut Window, &mut App) -> bool {
    move |clipboard, window, cx| {
        let Some(pasted) = clipboard.text().filter(|text| text.contains(BREAKS)) else {
            return false;
        };
        input.update(cx, |input, cx| input.replace(one_line(&pasted), window, cx));
        true
    }
}

const BREAKS: [char; 3] = ['\n', '\r', '\t'];

/// Each run of line breaks, returns and tabs becomes one space.
fn one_line(text: &str) -> String {
    let mut line = String::with_capacity(text.len());
    let mut broken = false;
    for c in text.chars() {
        if !BREAKS.contains(&c) {
            line.push(c);
        } else if !broken {
            line.push(' ');
        }
        broken = BREAKS.contains(&c);
    }
    line
}

#[cfg(test)]
mod tests {
    use super::one_line;

    #[test]
    fn each_run_of_breaks_and_tabs_becomes_one_space() {
        for (text, line) in [
            ("comprar pan\nllamar\r\nfin", "comprar pan llamar fin"),
            ("a\t\tb\r\r\n\n\tc", "a b c"),
            ("\na\n", " a "),
            ("a  b", "a  b"),
            ("", ""),
        ] {
            assert_eq!(one_line(text), line, "{text:?}");
        }
    }
}
