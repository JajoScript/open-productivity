// SPDX-License-Identifier: GPL-3.0-or-later

//! The Eisenhower view of a list: its pending tasks in four quadrants, by urgent and
//! important, on the common board.

use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::{AnyElement, Context, Window};

use open_productivity_core::{GroupId, Progress, Quadrant, Task, TaskId, quadrants};

use crate::app::view::AppView;
use crate::screens::tasks::board::{BoardRow, BoardSpec, Zone};
use crate::screens::tasks::controls::row::RowDetail;
use crate::screens::tasks::list::{Part, board_tasks};
use crate::state::TaskList;
use crate::text;

/// The part of the board that each quadrant is.
pub(crate) fn part_of(quadrant: Quadrant) -> Part {
    Part::Zone(quadrant.index() as u8)
}

impl AppView {
    /// The pending tasks of the list in the quadrants, in the order of `Quadrant::ALL`.
    pub(crate) fn quadrant_rows(&self, list: TaskList) -> Vec<(Part, TaskId)> {
        let tasks = board_tasks(
            self.session.tasks(),
            self.session.groups(),
            list,
            self.today(),
        );
        quadrants(tasks)
            .into_iter()
            .zip(Quadrant::ALL)
            .flat_map(|(tasks, quadrant)| {
                tasks
                    .into_iter()
                    .map(move |task| (part_of(quadrant), task.id))
            })
            .collect()
    }

    /// `w` is the width the board has.
    pub(crate) fn eisenhower(
        &mut self,
        list: TaskList,
        w: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let l = self.session.language();
        let today = self.today();
        let tasks = self.session.tasks().to_vec();
        let groups = self.session.groups().to_vec();
        self.task_focus
            .retain(|id, _| tasks.iter().any(|task| task.id == *id));
        let paths: HashMap<GroupId, String> = groups
            .iter()
            .map(|group| (group.id, self.group_path(group.id)))
            .collect();
        let first_weekday = self.session.first_weekday();
        let dealt = quadrants(board_tasks(&tasks, &groups, list, today));
        let zones = dealt
            .into_iter()
            .zip(Quadrant::ALL)
            .map(|(tasks, quadrant)| {
                let name = text::quadrant_name(l, quadrant);
                let note = text::quadrant_note(l, quadrant);
                Zone {
                    name: name.into(),
                    note: note.into(),
                    drop_label: text::drop_here(l, note),
                    rows: tasks
                        .into_iter()
                        .map(|task| row_of(task, list, &paths, today, first_weekday, l, true))
                        .collect(),
                }
            })
            .collect();
        let on_drop = Rc::new(
            |this: &mut AppView,
             id,
             zone: usize,
             window: &mut Window,
             cx: &mut Context<AppView>| {
                if let Some(quadrant) = Quadrant::ALL.get(zone) {
                    this.mark_in(id, *quadrant, window, cx);
                }
            },
        );
        self.draw_board(
            BoardSpec {
                name: text::board_name(l, &self.view_name(list), self.session.task_view(list)),
                zones,
                // Under the width of a list, one above the other.
                columns: if w < crate::design::scale::LIST_MIN_WIDTH {
                    1
                } else {
                    2
                },
                on_drop,
            },
            window,
            cx,
        )
    }

    /// Gives the task the marks of the quadrant. The notice says it, and can undo it.
    fn mark_in(
        &mut self,
        id: TaskId,
        quadrant: Quadrant,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        let (urgent, important) = quadrant.marks();
        self.session.mark_task(&id, urgent, important);
    }
}

/// What a row of the board says of a task. A zone says what the board is sorted by: with
/// `by_marks` the quadrant says the marks, else (columns of progress) it says the progress
/// and the row says the marks.
pub(crate) fn row_of(
    task: &Task,
    list: TaskList,
    paths: &HashMap<GroupId, String>,
    today: open_productivity_core::dates::Date,
    first_weekday: open_productivity_core::Weekday,
    l: open_productivity_core::Language,
    by_marks: bool,
) -> BoardRow {
    let in_progress = by_marks && task.progress == Progress::Doing;
    let due = task.due.map(|due| {
        let said = text::due_short(l, due.date, due.time, today);
        (said, due.date < today)
    });
    // Where it is, unless the list is that place.
    let place = match task.group {
        Some(group) if list == TaskList::Group(group) => None,
        Some(group) => paths.get(&group).cloned(),
        None if list == TaskList::Inbox => None,
        None => Some(text::list_title(l, TaskList::Inbox).to_string()),
    };
    let steps = (!task.subtasks.is_empty()).then(|| {
        let done = task.subtasks.iter().filter(|s| s.completed_at.is_some());
        (done.count(), task.subtasks.len())
    });
    let summary = task
        .recurrence
        .as_ref()
        .map(|rule| text::repeat_summary(l, rule, first_weekday));
    let said = text::task_row_name(
        l,
        &task.title,
        place.as_deref(),
        due.as_ref().map(|(said, past)| (said.as_str(), *past)),
        steps,
        (task.urgent, task.important),
        summary.as_deref(),
    );
    let said = if in_progress {
        text::and_in_progress(l, said)
    } else {
        said
    };
    BoardRow {
        id: task.id,
        completed: false,
        said,
        title: task.title.clone(),
        detail: RowDetail {
            place: place.map(Into::into),
            due: due.map(|(said, past)| (said.into(), past)),
            steps: steps
                .map(|(done, count)| (done * 1000 + count, format!("{done}/{count}").into())),
            repeats: summary.map(Into::into),
            doing: in_progress.then(|| text::doing(l).into()),
            urgent: (!by_marks && task.urgent).then(|| text::urgent(l).into()),
            important: (!by_marks && task.important).then(|| text::important(l).into()),
        },
    }
}
