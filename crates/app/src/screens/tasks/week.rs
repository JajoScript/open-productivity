// SPDX-License-Identifier: GPL-3.0-or-later

//! The week view of a list: a first column with the late tasks and those with no date, one
//! above the other, then a column for each day from today, as many as fit. A task is given a
//! date by moving it to a day, and loses it by moving it to the column of no date. It is the
//! common board; what is here is which zones there are, the bar over them, and what a drop
//! does.

use std::rc::Rc;

use gpui_kit::component::{IconName, StyledExt as _};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, FontWeight, Role, TestSupportExt as _, Window, div, px};
use jiff::Span;

use open_productivity_core::TaskId;
use open_productivity_core::dates::Date;
use open_productivity_core::days::days as deal_days;

use crate::app::view::AppView;
use crate::components::controls::chip::Chip;
use crate::components::controls::icon_button::IconButton;
use crate::components::parts::label_text;
use crate::design::scale::*;
use crate::design::theme::{self, color};
use crate::screens::layout;
use crate::screens::tasks::board::{BoardSpec, Look, Zone};
use crate::screens::tasks::eisenhower::{Dated, RowAt, row_of};
use crate::screens::tasks::list::{Part, board_tasks};
use crate::state::TaskList;
use crate::text;

const MAX_DAYS: usize = 7;
/// How far the bar can go; a day this far is long after anyone's plans.
const MAX_OFFSET: i64 = 36_500;
const OVERDUE: usize = 0;
const UNDATED: usize = 1;
const FIRST_DAY: usize = 2;

/// How many days fit in `w`, with the first column counting as one.
pub(crate) fn days_that_fit(w: f32) -> usize {
    ((w / WEEK_DAY_MIN_WIDTH) as usize)
        .saturating_sub(1)
        .clamp(1, MAX_DAYS)
}

fn after(day: Date, days: i64) -> Date {
    day.checked_add(Span::new().days(days)).unwrap_or(day)
}

impl AppView {
    /// The first day in view.
    fn week_first(&self, today: Date) -> Date {
        after(today, self.week_offset)
    }

    /// The tasks of the list on screen, zone by zone: late, with no date, and each day.
    pub(crate) fn week_rows(&self, list: TaskList) -> Vec<(Part, TaskId)> {
        let today = self.today();
        let tasks = board_tasks(self.session.tasks(), self.session.groups(), list, today);
        let plan = deal_days(tasks, today, self.week_first(today), self.week_days);
        [plan.overdue, plan.undated]
            .into_iter()
            .chain(plan.days.into_iter().map(|(_, tasks)| tasks))
            .enumerate()
            .flat_map(|(zone, tasks)| {
                tasks
                    .into_iter()
                    .map(move |task| (Part::Zone(zone as u8), task.id))
            })
            .collect()
    }

    /// Moves the range by `by` days, never to before today, and says the range it has now.
    fn go_week(&mut self, by: i64, cx: &mut Context<Self>) {
        self.week_offset = (self.week_offset + by).clamp(0, MAX_OFFSET);
        let (l, today) = (self.session.language(), self.today());
        let first = self.week_first(today);
        let last = after(first, self.week_days as i64 - 1);
        self.announcement = text::week_range(l, first, last).into();
        cx.notify();
    }

    fn week_today(&mut self, cx: &mut Context<Self>) {
        let by = -self.week_offset;
        self.go_week(by, cx);
    }

    /// `w` is the width the view has.
    pub(crate) fn week(
        &mut self,
        list: TaskList,
        w: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let l = self.session.language();
        let p = theme::palette(cx);
        let today = self.today();
        let count = days_that_fit(w);
        self.week_days = count;
        let first = self.week_first(today);
        let tasks = self.session.tasks().to_vec();
        let groups = self.session.groups().to_vec();
        self.task_focus
            .retain(|id, _| tasks.iter().any(|task| task.id == *id));
        let paths = self.group_paths();
        let plan = deal_days(
            board_tasks(&tasks, &groups, list, today),
            today,
            first,
            count,
        );
        let (before, beyond) = (plan.before, plan.after);
        let at = |dated| RowAt {
            list,
            today,
            first_weekday: self.session.first_weekday(),
            language: l,
            dated,
            marks: true,
            progress: true,
        };
        let rows = |tasks: &[&open_productivity_core::Task], dated| {
            tasks
                .iter()
                .map(|task| row_of(task, &paths, &at(dated)))
                .collect::<Vec<_>>()
        };
        let mut zones = vec![
            Zone {
                name: text::overdue(l).into(),
                said_name: None,
                note: String::new(),
                look: Look::Late,
                // Late is where a task is, not where it goes.
                accepts: false,
                drop_label: String::new(),
                rows: rows(&plan.overdue, Dated::Whole),
            },
            Zone {
                name: text::week_undated(l).into(),
                said_name: None,
                note: String::new(),
                look: Look::Plain,
                accepts: true,
                drop_label: text::week_drop_undated(l),
                rows: rows(&plan.undated, Dated::Whole),
            },
        ];
        let dates: Vec<Date> = plan.days.iter().map(|(date, _)| *date).collect();
        for (date, tasks) in &plan.days {
            let name = text::week_day_name(l, *date);
            zones.push(Zone {
                said_name: Some(text::week_day_said(l, *date)),
                note: text::week_day_note(l, *date, today),
                look: if *date == today {
                    Look::Today
                } else {
                    Look::Plain
                },
                accepts: true,
                drop_label: text::drop_on_day(l, &name),
                rows: rows(tasks, Dated::TimeOnly),
                name,
            });
        }
        let last = dates.last().copied().unwrap_or(first);
        let on_drop = Rc::new(
            move |this: &mut AppView,
                  id,
                  zone: usize,
                  _window: &mut Window,
                  _cx: &mut Context<AppView>| {
                match zone {
                    OVERDUE => {}
                    UNDATED => {
                        this.session.move_task_to_day(&id, None);
                    }
                    zone => {
                        if let Some(day) = zone.checked_sub(FIRST_DAY).and_then(|i| dates.get(i)) {
                            this.session.move_task_to_day(&id, Some(*day));
                        }
                    }
                }
            },
        );

        let step = count as i64;
        let pad_x = layout::tasks(w).pad_x;
        let nav = |this: &mut Self, by: i64, cx: &mut Context<Self>| this.go_week(by, cx);
        let (back, forward, home) = (cx.weak_entity(), cx.weak_entity(), cx.weak_entity());
        let range = text::week_range(l, first, last);
        let outside = text::week_outside(l, before, beyond);
        let bar = div()
            .id("week-bar")
            .test_support()
            .role(Role::Group)
            .aria_label(text::week_bar(l))
            .flex_none()
            .h_flex()
            .items_center()
            .gap(px(CONTROL_GAP))
            .px(px(pad_x))
            .py(px(ROW_PAD))
            .border_b_1()
            .border_color(color(p.rule))
            .child(
                IconButton::new(
                    "week-previous",
                    text::week_previous(l),
                    IconName::ChevronLeft,
                )
                .framed()
                .size(CHIP_HEIGHT)
                .on_press(move |_, cx| {
                    back.update(cx, |this, cx| nav(this, -step, cx)).ok();
                }),
            )
            .child(
                Chip::new("week-today", text::week_today(l)).on_press(move |_, cx| {
                    home.update(cx, |this, cx| this.week_today(cx)).ok();
                }),
            )
            .child(
                IconButton::new("week-next", text::week_next(l), IconName::ChevronRight)
                    .framed()
                    .size(CHIP_HEIGHT)
                    .on_press(move |_, cx| {
                        forward.update(cx, |this, cx| nav(this, step, cx)).ok();
                    }),
            )
            .child(
                div()
                    .id("week-range")
                    .test_support()
                    .role(Role::Label)
                    .aria_label(range.clone())
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(TEXT))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(range),
            )
            .children(outside.map(|(shown, said)| {
                label_text(p)
                    .id("week-outside")
                    .test_support()
                    .role(Role::Label)
                    .aria_label(said)
                    .flex_none()
                    .child(shown)
            }));

        let board = self.draw_board(
            BoardSpec {
                name: text::board_name(l, &self.view_name(list), self.session.task_view(list)),
                zones,
                columns: 1,
                stacked: 2,
                on_drop,
            },
            window,
            cx,
        );
        div()
            .size_full()
            .v_flex()
            .items_stretch()
            .child(bar)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    // An absolute box gives the zones a height to share.
                    .child(div().absolute().inset_0().child(board)),
            )
            .into_any_element()
    }
}
