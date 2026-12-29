// SPDX-License-Identifier: GPL-3.0-or-later

//! Drawing the box to search the tasks.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use gpui_kit::base::{Button as Pressable, FocusTrapElement as _};
use gpui_kit::component::{
    Icon, IconName, StyledExt as _,
    input::{Escape, Input, MoveDown, MoveUp},
    live_region::LiveRegion,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Focusable as _, FontWeight, HighlightStyle, MouseDownEvent, Role,
    SharedString, StrikethroughStyle, StyledText, TestSupportExt as _, UnderlineStyle, WeakEntity,
    Window, div, list, px, relative,
};

use open_productivity_core::{Task, TaskId};

use super::Item;
use crate::app::view::AppView;
use crate::components::controls::button::{Action, Kind};
use crate::components::controls::framed_field_focus;
use crate::components::controls::icon_button::IconButton;
use crate::components::parts::label_text;
use crate::design::scale::*;
use crate::design::theme::{self, Palette, color};
use crate::design::ticks::check_square;
use crate::design::transitions;
use crate::screens::notices::painted;
use crate::screens::tasks::list::paste_in_one_line;
use crate::state::TaskList;
use crate::state::cause::Cause;
use crate::text;

/// What a result says, made when the results are found and not each time they are drawn.
pub(crate) struct Row {
    title: String,
    completed: bool,
    title_marks: Vec<Range<usize>>,
    /// Where it matched besides the title, as "Nota: …" with the marks in that text.
    context: Option<(String, Vec<Range<usize>>)>,
    /// Its group and its date, at the right.
    whereabouts: String,
    /// What a screen reader says of it.
    name: String,
}

impl AppView {
    /// The rows for the results, from what the tasks are now.
    pub(super) fn search_rows(&self) -> Vec<Row> {
        let l = self.session.language();
        let today = self.today();
        let tasks: HashMap<TaskId, &Task> = self
            .session
            .tasks()
            .iter()
            .map(|task| (task.id, task))
            .collect();
        self.search
            .hits
            .iter()
            .filter_map(|hit| {
                let task = tasks.get(&hit.task)?;
                let place = match task.group {
                    Some(group) => self.group_path(group),
                    None => text::list_title(l, TaskList::Inbox).to_string(),
                };
                // A completed task says when, the others when they are due.
                let when = match task.completed_at {
                    Some(at) => completed_on(at).map(|date| date.to_string()),
                    None => task
                        .due
                        .map(|due| text::due_short(l, due.date, due.time, today)),
                };
                let whereabouts = match when {
                    Some(when) => format!("{place} · {when}"),
                    None => place,
                };
                let context = hit.context.as_ref().map(|found| {
                    let prefix = format!("{}: ", text::search_place(l, found.place));
                    let marks = found
                        .marks
                        .iter()
                        .map(|m| m.start + prefix.len()..m.end + prefix.len())
                        .collect();
                    (format!("{prefix}{}", found.snippet), marks)
                });
                let name = text::search_result_name(
                    l,
                    &task.title,
                    hit.completed,
                    context.as_ref().map(|(said, _)| said.as_str()),
                    &whereabouts,
                );
                Some(Row {
                    title: task.title.clone(),
                    completed: hit.completed,
                    title_marks: hit.title.clone(),
                    context,
                    whereabouts,
                    name,
                })
            })
            .collect()
    }

    pub(crate) fn search_box(
        &mut self,
        window_size: (f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let arrived = self.motions.search.appear(self.search.open, window, cx);
        if !self.search.open {
            return None;
        }
        let l = self.session.language();
        let p = theme::palette(cx);
        let (ink, rule, sheet) = (color(p.ink), color(p.rule), color(p.sheet));
        let empty = self.search.query.trim().is_empty();
        let writing = self.search.input.focus_handle(cx).is_focused(window);
        let found = self.search.hits.len();

        // How much room there is: the box takes what it needs and the results scroll.
        let room = (window_size.1 - crate::screens::layout::TITLE_BAR).max(0.);
        let top = (room * 0.1).clamp(MENU_MARGIN, QUICK_TOP);
        let width = QUICK_WIDTH.min((window_size.0 - 2. * MARGIN_NARROW).max(0.));
        let height = (room - top - MARGIN_NARROW).max(0.);

        let app = cx.weak_entity();
        let close = {
            let app = app.clone();
            move |window: &mut Window, cx: &mut App| {
                app.update(cx, |this, cx| this.close_search(window, cx))
                    .ok();
            }
        };
        let header = div()
            .h_flex()
            .flex_none()
            .items_center()
            .h(px(HEADER_HEIGHT))
            .pl(px(PANEL_PAD))
            .pr(px(CONTROL_GAP))
            .border_b_1()
            .border_color(rule)
            .child(
                crate::components::parts::title(TEXT)
                    .id("search-heading")
                    .test_support()
                    .role(Role::Heading)
                    .flex_1()
                    .child(text::search_title(l)),
            )
            .child(
                IconButton::new("search-close", text::search_close(l), IconName::Close)
                    .on_press(close),
            );

        let clear = {
            let app = app.clone();
            IconButton::new("search-clear", text::search_clear(l), IconName::Close)
                .size(CHIP_HEIGHT)
                .on_press(move |window, cx| {
                    app.update(cx, |this, cx| this.search_clear(window, cx))
                        .ok();
                })
        };
        let field = div()
            .id("search-field")
            .test_support()
            .relative()
            .h_flex()
            .items_center()
            .gap(px(CONTROL_GAP))
            .h(px(FIELD_HEIGHT))
            .px(px(ROW_PAD))
            .border_2()
            .border_color(ink)
            .bg(sheet)
            .child(Icon::new(IconName::Search).size(px(ICON)).flex_none())
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.search.input)
                        .id("search-line")
                        .aria_label(text::search_field_label(l))
                        .appearance(false)
                        .on_paste(paste_in_one_line(self.search.input.clone())),
                ),
            )
            .when(!empty, |this| this.child(clear))
            .when(writing, |this| this.child(framed_field_focus(ink)));
        let field = div()
            .flex_none()
            .px(px(PANEL_PAD))
            .pt(px(PANEL_PAD))
            .pb(px(ITEM_GAP))
            .child(field);

        let read = self.search_task();
        let titled = !read.title.trim().is_empty();
        let (below, hint): (AnyElement, &'static str) = if empty {
            (
                div()
                    .px(px(PANEL_PAD))
                    .pb(px(PANEL_PAD))
                    .child(
                        label_text(p)
                            .id("search-help")
                            .test_support()
                            .aria_label(text::search_help(l))
                            .child(text::search_help(l)),
                    )
                    .into_any_element(),
                text::search_help_hint(l),
            )
        } else if found == 0 {
            let said = text::search_none(l, self.search.query.trim());
            // Why it could not be saved is told where the person is looking.
            let failed = self
                .session
                .notices()
                .iter()
                .find(|notice| matches!(notice.cause, Cause::TaskNotSaved(_)))
                .map(|notice| {
                    painted(notice, l, p)
                        .id("search-error")
                        .test_support()
                        .aria_label(SharedString::from(notice.text(l)))
                });
            let create = {
                let app = app.clone();
                Action::new(
                    "search-create",
                    Kind::Primary,
                    text::search_create(l, &read.title),
                )
                .hint("Enter")
                .on_press(move |window, cx| {
                    app.update(cx, |this, cx| this.create_from_search(window, cx))
                        .ok();
                })
            };
            (
                div()
                    .v_flex()
                    .items_start()
                    .gap(px(ITEM_GAP))
                    .px(px(PANEL_PAD))
                    .pb(px(PANEL_PAD))
                    .children(failed)
                    .child(
                        div()
                            .id("search-none")
                            .test_support()
                            .aria_label(SharedString::from(said.clone()))
                            .child(said),
                    )
                    .children(titled.then_some(create))
                    .into_any_element(),
                text::search_create_hint(l),
            )
        } else {
            (
                self.result_list(room, top, cx),
                text::search_results_hint(l),
            )
        };

        let footer = div()
            .flex_none()
            .h(px(SEARCH_FOOTER))
            .px(px(PANEL_PAD))
            .h_flex()
            .items_center()
            .border_t_1()
            .border_color(rule)
            .child(
                label_text(p)
                    .id("search-hint")
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .child(hint),
            );

        let dialog = div()
            .id("search")
            .test_support()
            .role(Role::Dialog)
            .aria_label(text::search_title(l))
            .focus_trap("search", &self.search.trap)
            .w(px(width))
            .max_h(px(height))
            .v_flex()
            .overflow_hidden()
            .bg(sheet)
            .border_1()
            .border_color(ink)
            .text_color(ink)
            .text_size(px(TEXT))
            .occlude()
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                cx.stop_propagation();
                this.close_search(window, cx);
            }))
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                cx.stop_propagation();
                this.walk_search(-1, cx);
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                cx.stop_propagation();
                this.walk_search(1, cx);
            }))
            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, window, cx| {
                this.close_search(window, cx);
            }))
            .child(header)
            .child(field)
            .child(below)
            .child(footer);
        let dialog = transitions::arrive(dialog, arrived, 0., -transitions::SHIFT_PANEL);

        let status = self.search_status();
        Some(
            div()
                .id("search-backdrop")
                .test_support()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .v_flex()
                .items_center()
                .pt(px(top))
                // It dims what is behind in both themes: the dark ink of the light one.
                .bg(color(theme::LIGHT.ink).opacity(0.5 * arrived))
                .occlude()
                .child(dialog)
                .child(
                    LiveRegion::new("search-status", status)
                        .absolute()
                        .size_0()
                        .overflow_hidden(),
                )
                .into_any_element(),
        )
    }

    /// What a screen reader is told: how many results there are, when that changes.
    pub(crate) fn search_status(&self) -> SharedString {
        let l = self.session.language();
        let found = self.search.hits.len();
        if self.search.query.trim().is_empty() {
            SharedString::default()
        } else if found == 0 {
            text::search_none(l, self.search.query.trim()).into()
        } else {
            text::search_count(l, found).into()
        }
    }

    /// The results, under their headings, drawing only the rows in sight.
    fn result_list(&mut self, room: f32, top: f32, cx: &mut Context<Self>) -> AnyElement {
        let l = self.session.language();
        let p = theme::palette(cx);
        let stale = (self.search.revision, l, self.today());
        if self.search.rows_for != Some(stale) {
            self.search.rows = Rc::new(self.search_rows());
            self.search.rows_for = Some(stale);
        }
        let rows = self.search.rows.clone();
        let items = Rc::new(self.search.items.clone());
        let chosen = self.search.chosen;

        let content: f32 = items
            .iter()
            .map(|item| match item {
                Item::Heading { .. } => SEARCH_HEADING,
                Item::Result(at) => match rows.get(*at) {
                    Some(Row {
                        context: Some(_), ..
                    }) => SEARCH_ROW_TALL,
                    _ => SEARCH_ROW,
                },
            })
            .sum();
        let chrome = HEADER_HEIGHT + FIELD_HEIGHT + PANEL_PAD + ITEM_GAP + SEARCH_FOOTER;
        let room_left = (room - top - MARGIN_NARROW - chrome).max(SEARCH_ROW);
        let shown = content.min(SEARCH_LIST_HEIGHT).min(room_left);

        let app = cx.weak_entity();
        let names = (text::search_pending(l), text::search_completed(l));
        let results = list(self.search.list.clone(), move |index, _, _| {
            match items[index] {
                Item::Heading { completed, count } => {
                    let name = if completed { names.1 } else { names.0 };
                    heading(index, name, count, p)
                }
                Item::Result(at) => match rows.get(at) {
                    Some(row) => result_row(row, at, at == chosen, app.clone(), p),
                    None => div().into_any_element(),
                },
            }
        })
        .size_full();
        div()
            .id("search-results")
            .test_support()
            .role(Role::ListBox)
            .aria_label(text::search_results_label(l))
            .flex_none()
            .h(px(shown))
            .child(results)
            .into_any_element()
    }
}

/// "Pendientes" and how many there are.
fn heading(index: usize, name: &'static str, count: usize, p: Palette) -> AnyElement {
    div()
        .id(("search-heading-row", index))
        .test_support()
        .aria_label(SharedString::from(format!("{name}, {count}")))
        .h_flex()
        .items_end()
        .justify_between()
        .h(px(SEARCH_HEADING))
        .pb(px(LABEL_GAP))
        .px(px(PANEL_PAD))
        .text_size(px(TEXT_SECONDARY))
        .text_color(color(p.ink_soft))
        .child(name)
        .child(count.to_string())
        .into_any_element()
}

fn result_row(row: &Row, at: usize, on: bool, app: WeakEntity<AppView>, p: Palette) -> AnyElement {
    let (ink, paper) = (color(p.ink), color(p.paper));
    let text_color = if on { paper } else { ink };
    let soft = if on { paper } else { color(p.ink_soft) };
    let mark = HighlightStyle {
        background_color: Some(color(p.rule).opacity(0.4)),
        underline: Some(UnderlineStyle {
            thickness: px(1.),
            color: None,
            wavy: false,
        }),
        ..Default::default()
    };
    let first = div()
        .h_flex()
        .items_center()
        .gap(px(CONTROL_GAP))
        .h(px(SEARCH_ROW))
        .child(check_square(
            CHECK_ROW,
            row.completed,
            None,
            text_color,
            text_color,
            if on { ink } else { paper },
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_left()
                .font_weight(if row.completed {
                    FontWeight::NORMAL
                } else {
                    FontWeight::BOLD
                })
                .child(marked(&row.title, &row.title_marks, row.completed, mark)),
        )
        .child(
            div()
                .flex_none()
                .max_w(relative(0.45))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(TEXT_SECONDARY))
                .font_weight(FontWeight::NORMAL)
                .text_color(soft)
                .child(row.whereabouts.clone()),
        );
    let second = row.context.as_ref().map(|(said, marks)| {
        div()
            .h(px(SEARCH_ROW_TALL - SEARCH_ROW))
            .pl(px(CHECK_ROW + CONTROL_GAP))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_left()
            .text_size(px(TEXT_SECONDARY))
            .font_weight(FontWeight::NORMAL)
            .text_color(soft)
            .child(marked(said, marks, false, mark))
    });
    Pressable::new(("search-result", at))
        .accessibility_label(SharedString::from(row.name.clone()))
        .role(Role::ListBoxOption)
        .aria_selected(on)
        .tab_stop(false)
        .on_click(move |_, window, cx| {
            app.update(cx, |this, cx| this.open_found(at, window, cx))
                .ok();
        })
        .w_full()
        .h(px(if second.is_some() {
            SEARCH_ROW_TALL
        } else {
            SEARCH_ROW
        }))
        .flex_none()
        .px(px(PANEL_PAD))
        .cursor_pointer()
        .text_color(text_color)
        .when(on, |this| this.bg(ink))
        .child(
            div()
                .v_flex()
                .w_full()
                .min_w_0()
                .justify_start()
                .child(first)
                .children(second),
        )
        .into_any_element()
}

/// The text with its marks highlighted, and struck through if the task is completed.
fn marked(text: &str, marks: &[Range<usize>], struck: bool, mark: HighlightStyle) -> StyledText {
    let strikethrough = struck.then_some(StrikethroughStyle {
        thickness: px(1.),
        color: None,
    });
    let plain = HighlightStyle {
        strikethrough,
        ..Default::default()
    };
    let marked = HighlightStyle {
        strikethrough,
        ..mark
    };
    let mut highlights: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
    let mut at = 0;
    for m in marks {
        if m.start > at && struck {
            highlights.push((at..m.start, plain));
        }
        highlights.push((m.clone(), marked));
        at = m.end;
    }
    if at < text.len() && struck {
        highlights.push((at..text.len(), plain));
    }
    StyledText::new(text.to_string()).with_highlights(highlights)
}

/// The day a task was completed, by the clock of this computer.
fn completed_on(millis: i64) -> Option<jiff::civil::Date> {
    let at = jiff::Timestamp::from_millisecond(millis).ok()?;
    Some(jiff::tz::TimeZone::system().to_datetime(at).date())
}
