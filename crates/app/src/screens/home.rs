// SPDX-License-Identifier: GPL-3.0-or-later

use gpui_kit::StyleRefinement;
use gpui_kit::component::{IconName, StyledExt as _};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, FontWeight, Role, TestSupportExt as _, WeakEntity, Window, div, px,
    relative,
};

use open_productivity_core::Language;
use open_productivity_core::dates::Date;
use open_productivity_core::task_lists::{self, Summary};

use crate::app::panel::show;
use crate::app::view::AppView;
use crate::components::controls::button::{Action, Kind};
use crate::components::parts::{breakable, breakable_name, grid_cell, scrolling};
use crate::components::squares::{self, Bar};
use crate::components::widget::{Edge, Widget};
use crate::design::cells::day_axis_x;
use crate::design::fonts;
use crate::design::lettering::{self, Lettering};
use crate::design::scale::*;
use crate::design::theme::{self, color};
use crate::screens::layout::{self, AXIS_HEIGHT};
use crate::state::{Section, TaskList};
use crate::text;

/// The hours written under the day field.
pub const AXIS_HOURS: [u8; 6] = [6, 9, 12, 15, 18, 21];

/// The clock and the date, in the first cell of the top row.
#[derive(Clone, PartialEq)]
pub struct ClockProps {
    pub language: Language,
    pub time: String,
    pub weekday: String,
    pub date: String,
    /// The whole date in one phrase, for a screen reader.
    pub date_label: String,
    pub clock_h: f32,
    pub stacked: bool,
}

pub fn build_clock(
    props: &ClockProps,
    _: &WeakEntity<AppView>,
    _: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let p = theme::palette(cx);
    let rule = color(p.rule);
    let date = div()
        .id("date")
        .test_support()
        .aria_label(props.date_label.clone())
        .text_size(px(TEXT_DATE))
        .line_height(relative(1.2))
        .font_weight(FontWeight::SEMIBOLD)
        .child(props.weekday.clone())
        .child(div().child(props.date.clone()));
    div()
        .size_full()
        .when(!props.stacked, |this| this.border_r_1())
        .border_color(rule)
        // The sides are what the size of the clock is measured with.
        .px(px(layout::CLOCK_PAD_X))
        .pt(px(layout::CLOCK_PAD_TOP))
        .pb(px(layout::CLOCK_PAD_BOTTOM))
        .map(|this| {
            if props.stacked {
                this.h_flex().items_end().justify_between()
            } else {
                this.v_flex().justify_between()
            }
        })
        .child(div().id("clock").test_support().children(Lettering::new(
            &props.time,
            lettering::CLOCK,
            px(props.clock_h),
            color(p.ink),
            props.time.clone(),
        )))
        .child(date)
        .into_any_element()
}

/// The hours under the field, each on the edge of the column it belongs to.
#[derive(Clone, PartialEq)]
pub struct AxisProps {
    pub field_w: f32,
}

pub fn build_axis(
    props: &AxisProps,
    _: &WeakEntity<AppView>,
    _: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let p = theme::palette(cx);
    div()
        .relative()
        .size_full()
        .border_t_1()
        .border_color(color(p.rule))
        .text_size(px(TEXT_SECONDARY))
        .text_color(color(p.ink_soft))
        .children(AXIS_HOURS.map(|hour| {
            div()
                .id(("hour", usize::from(hour)))
                .test_support()
                .absolute()
                .top_0()
                .h_full()
                .left(px(day_axis_x(props.field_w, f32::from(hour))))
                .pl(px(INLINE_GAP))
                .flex()
                .items_center()
                .font_features(fonts::tnum())
                // The first hour sits on the border of the clock cell.
                .when(hour != AXIS_HOURS[0], |this| {
                    this.border_l_1().border_color(color(p.rule))
                })
                .child(format!("{hour:02}"))
        }))
        .into_any_element()
}

/// What the widget of the pending tasks shows. `summary` is `None` when the tasks could not
/// be read.
#[derive(Clone, PartialEq)]
pub struct PendingProps {
    pub language: Language,
    pub today: Date,
    pub summary: Option<Summary>,
    pub lay: layout::Widgets,
}

pub fn build_pending(
    props: &PendingProps,
    app: &WeakEntity<AppView>,
    _: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let (l, lay) = (props.language, props.lay);
    let p = theme::palette(cx);
    let widget = Widget::new("pending", text::pending_title(l))
        .pad(lay.pad)
        .text_below(lay.text_below)
        .edge(if lay.stacked {
            Edge::Bottom
        } else {
            Edge::Right
        });
    let Some(found) = props.summary else {
        return widget.message(text::tasks_unknown(l)).into_any_element();
    };
    let week: usize = found.next_days.iter().sum();
    let bars: Vec<Bar> = found
        .next_days
        .iter()
        .enumerate()
        .map(|(i, &count)| Bar {
            label: text::column_name(l, props.today, i).into(),
            count,
            now: i == 0,
        })
        .collect();
    let said = text::pending_chart_said(l, props.today, &found.next_days);
    let app = app.clone();
    let widget = widget
        .number(found.pending.to_string(), lay.number_px)
        .chart(squares::columns(
            p,
            "pending-chart",
            &bars,
            lay.columns,
            said,
        ))
        .link(text::see_all(l), move |_, cx| {
            app.update(cx, |this, cx| this.show_all_tasks(cx)).ok();
        });
    if found.pending == 0 {
        widget.line(text::pending_none(l))
    } else {
        widget
            .line(text::pending_next_days(l, week))
            .line(text::pending_rest(
                l,
                found.later,
                found.undated,
                found.overdue.total,
            ))
    }
    .into_any_element()
}

/// What the widget of the overdue tasks shows.
#[derive(Clone, PartialEq)]
pub struct OverdueProps {
    pub language: Language,
    pub summary: Option<Summary>,
    pub lay: layout::Widgets,
}

pub fn build_overdue(
    props: &OverdueProps,
    app: &WeakEntity<AppView>,
    _: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let (l, lay) = (props.language, props.lay);
    let p = theme::palette(cx);
    let widget = Widget::new("overdue", text::overdue_title(l)).pad(lay.pad);
    let Some(found) = props.summary else {
        return widget.message(text::tasks_unknown(l)).into_any_element();
    };
    let overdue = found.overdue;
    let (Some(oldest), true) = (overdue.oldest, overdue.total > 0) else {
        return widget
            .number("0", lay.number_px)
            .line(text::overdue_none(l))
            .into_any_element();
    };
    let ages = [overdue.since_yesterday, overdue.week, overdue.older];
    let lines = [
        squares::Line {
            label: text::overdue_since_yesterday(l).into(),
            count: ages[0],
        },
        squares::Line {
            label: text::overdue_week(l).into(),
            count: ages[1],
        },
        squares::Line {
            label: text::overdue_older(l).into(),
            count: ages[2],
        },
    ];
    let said = text::overdue_chart_said(l, ages);
    let app = app.clone();
    widget
        .icon(IconName::TriangleAlert)
        .alert(true)
        .number(overdue.total.to_string(), lay.number_px)
        .line(text::overdue_oldest(l, oldest, lay.short))
        .chart(squares::rows(
            p,
            "overdue-chart",
            &lines,
            lay.row_room,
            color(p.error),
            said,
        ))
        .link(text::see_overdue(l), move |_, cx| {
            app.update(cx, |this, cx| this.show_overdue_tasks(cx)).ok();
        })
        .into_any_element()
}

impl AppView {
    /// "See all" of the pending widget.
    pub(crate) fn show_all_tasks(&mut self, cx: &mut Context<Self>) {
        self.go_to(Section::Tasks(TaskList::All), cx);
    }

    /// "See overdue": Today, with its group of overdue tasks open even if it was closed.
    pub(crate) fn show_overdue_tasks(&mut self, cx: &mut Context<Self>) {
        self.go_to(Section::Tasks(TaskList::Today), cx);
        self.overdue_open = true;
        cx.notify();
    }

    /// The counts of Home. They are worked out again only when the tasks were read again or
    /// the day changed, not on every frame of the field.
    fn home_summary(&mut self) -> Option<Summary> {
        if self.session.tasks_unknown() {
            return None;
        }
        let key = (self.session.tasks_revision(), self.moment.minute().0);
        if self.summary.as_ref().map(|(k, _)| *k) != Some(key) {
            let found = task_lists::summary(self.session.tasks(), key.1);
            self.summary = Some((key, found));
        }
        self.summary.as_ref().map(|(_, found)| *found)
    }

    /// `w` × `h` is the area right of the sidebar.
    pub(crate) fn home_screen(
        &mut self,
        w: f32,
        h: f32,
        name: &str,
        root: &std::path::Path,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let l = self.session.language();
        let p = theme::palette(cx);
        let rule = color(p.rule);
        let lay = layout::home(w, h);
        let wide = layout::widgets(w, h, lay.top_h);

        let clock = show(
            &self.clock,
            StyleRefinement::default()
                .w(px(lay.clock_w))
                .h(px(lay.clock_cell_h))
                .flex_none(),
            window,
        );
        let field = div()
            .id("day-field")
            .test_support()
            .role(Role::Image)
            .aria_label(text::day_field_label(l))
            .flex_none()
            .w(px(lay.field_w))
            .h(px(lay.field_h))
            .child(self.field.clone());
        let axis = show(
            &self.axis,
            StyleRefinement::default()
                .w(px(lay.field_w))
                .h(px(AXIS_HEIGHT + 1.))
                .flex_none(),
            window,
        );
        let top = div()
            .flex_none()
            .border_b_1()
            .border_color(rule)
            .map(|this| {
                if lay.stacked {
                    this.v_flex()
                } else {
                    this.h_flex()
                }
            })
            .child(clock)
            .child(
                div()
                    .v_flex()
                    .flex_none()
                    .w(px(lay.field_w))
                    .child(field)
                    .child(axis),
            );

        let summary = self.home_summary();
        let today = self.moment.minute().0;
        self.pending.update(cx, |panel, cx| {
            panel.set(
                PendingProps {
                    language: l,
                    today,
                    summary,
                    lay: wide,
                },
                cx,
            )
        });
        self.overdue.update(cx, |panel, cx| {
            panel.set(
                OverdueProps {
                    language: l,
                    summary,
                    lay: wide,
                },
                cx,
            )
        });
        let widgets = div()
            .flex_none()
            .border_b_1()
            .border_color(rule)
            .map(|this| {
                if wide.stacked {
                    this.v_flex()
                } else {
                    this.h_flex()
                }
            })
            .child(show(
                &self.pending,
                StyleRefinement::default()
                    .w(px(wide.pending_w))
                    .h(px(wide.h))
                    .flex_none(),
                window,
            ))
            .child(show(
                &self.overdue,
                StyleRefinement::default()
                    .w(px(wide.overdue_w))
                    .h(px(wide.h))
                    .flex_none(),
                window,
            ));

        let app = cx.weak_entity();
        let footer = div()
            .id("workspace")
            .test_support()
            .flex_none()
            .border_t_1()
            .border_color(rule)
            .bg(color(p.paper))
            .px(px(wide.pad))
            .py(px(ROW_PAD))
            .gap(px(ITEM_GAP))
            .map(|this| {
                if wide.footer_stacked {
                    this.v_flex().items_start()
                } else {
                    this.h_flex().items_center().justify_between()
                }
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .v_flex()
                    .child(
                        div()
                            .id("workspace-title")
                            .test_support()
                            .font_family(fonts::BODY)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(TEXT))
                            .child(breakable_name(name)),
                    )
                    .child(
                        div()
                            .id("workspace-path")
                            .test_support()
                            .aria_label(root.display().to_string())
                            .text_size(px(TEXT_SECONDARY))
                            .text_color(color(p.ink_soft))
                            .font_family(fonts::BODY)
                            .child(breakable(&root.display().to_string())),
                    ),
            )
            .child(
                Action::new("change", Kind::Secondary, text::change_workspace(l)).on_press(
                    move |_, cx| {
                        app.update(cx, |this, cx| this.leave_workspace(cx)).ok();
                    },
                ),
            );
        let rest = grid_cell(p)
            .id("home-grid")
            .test_support()
            .flex_1()
            .min_w_0()
            .min_h(px(0.));

        scrolling(
            "home",
            div()
                .v_flex()
                .min_h_full()
                .child(top)
                .child(widgets)
                .child(rest)
                .child(footer),
        )
        .into_any_element()
    }
}
