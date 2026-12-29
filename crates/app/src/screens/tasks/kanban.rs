// SPDX-License-Identifier: GPL-3.0-or-later

//! The Kanban view of a list: its tasks in To do, In progress and Done, on the common board.
//! A task is moved from one column to another by dragging or with Alt and the arrows.

use std::rc::Rc;

use gpui_kit::{AnyElement, Context, Window};

use open_productivity_core::board::board;
use open_productivity_core::dates::Date;
use open_productivity_core::{Column, Group, Task, TaskId};

use crate::app::view::AppView;
use crate::screens::tasks::board::{BoardRow, BoardSpec, Look, Zone};
use crate::screens::tasks::controls::row::RowDetail;
use crate::screens::tasks::eisenhower::{Dated, RowAt, row_of};
use crate::screens::tasks::list::{Part, board_tasks};
use crate::state::TaskList;
use crate::text;

/// The columns of the board, in the order they are drawn.
pub(crate) const COLUMNS: [Column; 3] = [Column::Todo, Column::Doing, Column::Done];

/// Whether a completed task belongs to the list, as the pending ones that it was in would:
/// Today and Scheduled are by date, so what is completed there is what had one.
fn belongs(task: &Task, groups: &[Group], list: TaskList, today: Date) -> bool {
    match list {
        TaskList::Today => task.due.is_some_and(|due| due.date <= today),
        TaskList::Scheduled => task.due.is_some(),
        TaskList::Inbox => task.group.is_none(),
        TaskList::All => true,
        TaskList::Group(id) => task.group.is_some_and(|group| {
            group == id
                || groups
                    .iter()
                    .any(|other| other.id == group && other.parent == Some(id))
        }),
    }
}

/// The tasks of the list in each column, by id and in the order of `COLUMNS`.
pub(crate) fn columns_of(
    tasks: &[Task],
    groups: &[Group],
    list: TaskList,
    today: Date,
) -> [Vec<TaskId>; 3] {
    // The pending ones as the list orders them, and the completed ones of the list.
    let mut scoped: Vec<Task> = board_tasks(tasks, groups, list, today)
        .into_iter()
        .cloned()
        .collect();
    scoped.extend(
        tasks
            .iter()
            .filter(|task| task.completed_at.is_some() && belongs(task, groups, list, today))
            .cloned(),
    );
    let dealt = board(&scoped, today);
    let ids = |tasks: Vec<&Task>| tasks.into_iter().map(|task| task.id).collect();
    [ids(dealt.todo), ids(dealt.doing), ids(dealt.done)]
}

/// The part of the board that each column is.
pub(crate) fn part_of(column: usize) -> Part {
    Part::Zone(column as u8)
}

impl AppView {
    /// The tasks of the list in the columns, in reading order.
    pub(crate) fn column_rows(&self, list: TaskList) -> Vec<(Part, TaskId)> {
        let columns = columns_of(
            self.session.tasks(),
            self.session.groups(),
            list,
            self.today(),
        );
        columns
            .into_iter()
            .enumerate()
            .flat_map(|(at, ids)| ids.into_iter().map(move |id| (part_of(at), id)))
            .collect()
    }

    pub(crate) fn kanban(
        &mut self,
        list: TaskList,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let l = self.session.language();
        let today = self.today();
        let tasks = self.session.tasks().to_vec();
        let groups = self.session.groups().to_vec();
        self.task_focus
            .retain(|id, _| tasks.iter().any(|task| task.id == *id));
        let paths = self.group_paths();
        let first_weekday = self.session.first_weekday();
        let at = RowAt {
            list,
            today,
            first_weekday,
            language: l,
            dated: Dated::Whole,
            marks: true,
            progress: false,
        };
        let zones = columns_of(&tasks, &groups, list, today)
            .into_iter()
            .zip(COLUMNS)
            .map(|(ids, column)| {
                let name = text::progress_column(l, column);
                let rows = ids
                    .into_iter()
                    .filter_map(|id| tasks.iter().find(|task| task.id == id))
                    .map(|task| {
                        if task.completed_at.is_some() {
                            done_row(task, l)
                        } else {
                            row_of(task, &paths, &at)
                        }
                    })
                    .collect();
                Zone {
                    name: name.into(),
                    said_name: None,
                    look: Look::Plain,
                    accepts: true,
                    note: if column == Column::Done {
                        text::done_days(l).into()
                    } else {
                        String::new()
                    },
                    drop_label: text::drop_here(l, name),
                    rows,
                }
            })
            .collect();
        let on_drop = Rc::new(
            |this: &mut AppView,
             id,
             zone: usize,
             window: &mut Window,
             cx: &mut Context<AppView>| {
                if let Some(column) = COLUMNS.get(zone) {
                    this.move_to_column(id, *column, window, cx);
                }
            },
        );
        self.draw_board(
            BoardSpec {
                name: text::board_name(l, &self.view_name(list), self.session.task_view(list)),
                zones,
                // Three, also in a narrow window: each one scrolls on its own.
                columns: COLUMNS.len(),
                stacked: 0,
                on_drop,
            },
            window,
            cx,
        )
    }

    /// Puts the task in the column. The notice says it, and can undo it.
    pub(crate) fn move_to_column(
        &mut self,
        id: TaskId,
        column: Column,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A number written and not confirmed goes with the task that is moved.
        self.commit_repeat(window, cx);
        let now = (self.time)().zoned();
        self.session.move_task_to(&id, column, &now);
    }

    /// The progress of a pending task, from its detail. What is written in the fields is
    /// saved first, so that nothing of it is lost when they show what is stored.
    pub(crate) fn set_progress(
        &mut self,
        id: TaskId,
        column: Column,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.task(id).is_none() {
            return;
        }
        self.flush_detail(window, cx);
        let now = (self.time)().zoned();
        self.session.move_task_to(&id, column, &now);
        self.changed(cx);
        cx.notify();
    }
}

/// A completed task says little: it is struck out, and the box reopens it.
fn done_row(task: &Task, l: open_productivity_core::Language) -> BoardRow {
    BoardRow {
        id: task.id,
        completed: true,
        said: text::task_row_name(l, &task.title, None, None, None, (false, false), None),
        title: task.title.clone(),
        detail: RowDetail::default(),
    }
}
