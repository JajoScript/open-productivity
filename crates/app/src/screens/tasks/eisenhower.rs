// SPDX-License-Identifier: GPL-3.0-or-later

//! The Eisenhower view of a list: its pending tasks in four quadrants, by urgent and
//! important, on the common board.

use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::{AnyElement, Context, Window};

use open_productivity_core::{GroupId, Progress, Quadrant, Task, TaskId, quadrants};

use crate::app::view::AppView;
use crate::screens::tasks::board::{BoardRow, BoardSpec, Look, Zone};
use crate::screens::tasks::controls::row::RowDetail;
use crate::screens::tasks::list::{Part, board_tasks};
use crate::state::TaskList;
use crate::text;

/// The part of the board that each quadrant is.
pub(crate) fn part_of(quadrant: Quadrant) -> Part {
    Part::Zone(quadrant.index() as u8)
}

impl AppView {
    /// The path of each group, for the rows that say where a task is.
    pub(crate) fn group_paths(&self) -> HashMap<GroupId, String> {
        self.session
            .groups()
            .iter()
            .map(|group| (group.id, self.group_path(group.id)))
            .collect()
    }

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
        let paths = self.group_paths();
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
                    said_name: None,
                    note: note.into(),
                    look: Look::Plain,
                    accepts: true,
                    drop_label: text::drop_here(l, note),
                    rows: tasks
                        .into_iter()
                        .map(|task| {
                            let at = RowAt {
                                list,
                                today,
                                first_weekday,
                                language: l,
                                dated: Dated::Whole,
                                marks: false,
                                progress: true,
                            };
                            row_of(task, &paths, &at)
                        })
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
                stacked: 0,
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

/// How a row says when a task is due.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dated {
    /// The day and the time, as the list says it.
    Whole,
    /// Only the time: the column is the day.
    TimeOnly,
}

/// What a row is drawn for.
pub(crate) struct RowAt {
    pub list: TaskList,
    pub today: open_productivity_core::dates::Date,
    pub first_weekday: open_productivity_core::Weekday,
    pub language: open_productivity_core::Language,
    pub dated: Dated,
    /// Whether the row shows the marks urgent and important: not where the zone says them.
    pub marks: bool,
    /// Whether the row says that the task is in progress: not where the column says it.
    pub progress: bool,
}

/// What a row of the board says of a task.
pub(crate) fn row_of(task: &Task, paths: &HashMap<GroupId, String>, at: &RowAt) -> BoardRow {
    let RowAt {
        list,
        today,
        first_weekday,
        language: l,
        ..
    } = *at;
    let in_progress = at.progress && task.progress == Progress::Doing;
    let due = task.due.map(|due| {
        let said = text::due_short(l, due.date, due.time, today);
        (said, due.date < today)
    });
    let shown_due = match at.dated {
        Dated::Whole => due.clone(),
        Dated::TimeOnly => task
            .due
            .and_then(|due| due.time)
            .map(|time| (text::time_of_day(l, time), false)),
    };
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
            due: shown_due.map(|(said, past)| (said.into(), past)),
            steps: steps
                .map(|(done, count)| (done * 1000 + count, format!("{done}/{count}").into())),
            repeats: summary.map(Into::into),
            doing: in_progress.then(|| text::doing(l).into()),
            urgent: (at.marks && task.urgent).then(|| text::urgent(l).into()),
            important: (at.marks && task.important).then(|| text::important(l).into()),
        },
    }
}
