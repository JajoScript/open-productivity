// SPDX-License-Identifier: GPL-3.0-or-later

//! The fixed lists of the tasks: Today, Inbox, Scheduled and All. The header and, where
//! there is one, the field to write a new task stay; the list scrolls under them.

mod draw;
mod empty;

pub(crate) use empty::EmptyState;

use gpui_kit::component::input::InputState;
use gpui_kit::{
    App, ClipboardItem, Context, ElementId, Entity, Focusable as _, KeyDownEvent, Point,
    SharedString, Window,
};

use open_productivity_core::dates::Date;
use open_productivity_core::{Group, GroupId, Task, TaskId, TaskView, task_lists};

use crate::app::view::AppView;
use crate::screens::tasks::controls::row::{RowDetail, RowFocus};
use crate::screens::tasks::move_picker;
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
    /// A zone of the board of another view, in the order the board has them.
    Zone(u8),
}

/// The pending tasks of a list, which every view of it shows: the parts of the list but
/// the completed ones, one after the other.
pub(crate) fn board_tasks<'a>(
    tasks: &'a [Task],
    groups: &'a [Group],
    list: TaskList,
    today: Date,
) -> Vec<&'a Task> {
    parts(tasks, groups, list, today)
        .into_iter()
        .filter(|(part, _)| *part != Part::Completed)
        .flat_map(|(_, tasks)| tasks)
        .collect()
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
        self.board.forget();
        self.view_menu.open = false;
        self.reschedule.update(cx, |menu, _| menu.forget_motion());
        self.announcement = SharedString::default();
    }

    /// Whether the rows of a part are shown: some parts open and close.
    fn part_open(&self, part: Part) -> bool {
        match part {
            Part::Completed => self.completed_open,
            Part::Overdue => self.list() != TaskList::Today || self.overdue_open,
            Part::Today
            | Part::Day(_)
            | Part::Pending
            | Part::Subgroup(_)
            | Part::Section(_)
            | Part::Zone(_) => true,
        }
    }

    /// The rows on screen, in order. The tasks of a part that is closed are not among them.
    pub(crate) fn shown_rows(&self) -> Vec<(Part, TaskId)> {
        let Section::Tasks(list) = self.session.section else {
            return Vec::new();
        };
        match self.session.task_view(list) {
            TaskView::Eisenhower => return self.quadrant_rows(list),
            TaskView::Week => return self.week_rows(list),
            TaskView::Kanban => return self.column_rows(list),
            TaskView::List => {}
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

    /// The part of `list` that has the task, whether it is shown or closed.
    pub(crate) fn list_has(&self, list: TaskList, id: TaskId) -> Option<Part> {
        parts(
            self.session.tasks(),
            self.session.groups(),
            list,
            self.today(),
        )
        .into_iter()
        .find(|(_, tasks)| tasks.iter().any(|task| task.id == id))
        .map(|(part, _)| part)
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
        // Moved to another zone of the board, it is the task that keeps the focus.
        let moved_on = matches!(group, Part::Zone(_))
            .then(|| shown.iter().any(|(_, other)| *other == id).then_some(id))
            .flatten();
        let next = moved_on
            .or_else(|| same_part.map(|(_, other)| *other))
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
