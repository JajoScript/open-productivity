// SPDX-License-Identifier: GPL-3.0-or-later

//! The inbox of the tasks: the field where they are written, the pending ones and, closed,
//! the completed ones. The header and the field stay; the list scrolls under them.

use gpui_kit::component::{
    Icon, IconName, StyledExt as _,
    input::{Input, InputState},
    scroll::{Scrollbar, ScrollbarAxis},
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClipboardItem, Context, Div, ElementId, Entity, Focusable as _, Role,
    TestSupportExt as _, Window, canvas, div, px, relative,
};

use open_productivity_core::{Language, Task, TaskId};

use super::AppView;
use super::controls::{Disclosure, RowDetail, RowFocus, TaskRow, framed_field_focus};
use super::layout;
use super::parts::{breakable_name, display, follow, grid_cell, label_text, title};
use super::scale::*;
use crate::text;
use crate::theme::{self, Palette, color};

pub(super) fn row_id(id: TaskId) -> ElementId {
    ElementId::Name(format!("task-{id}").into())
}

/// The box of a row, which completes the task without opening it.
pub(super) fn box_id(id: TaskId) -> ElementId {
    ElementId::Name(format!("check-{id}").into())
}

impl AppView {
    pub(super) fn add_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.task_input.read(cx).value();
        if self.session.add_task(&typed) {
            self.task_input
                .update(cx, |input, cx| input.set_value("", window, cx));
            // The new one is the last of the pending: it is brought into view.
            self.task_reveal = self.pending_count().checked_sub(1);
        }
        self.changed(cx);
        cx.notify();
    }

    pub(super) fn pending_count(&self) -> usize {
        self.session
            .tasks()
            .iter()
            .filter(|task| task.completed_at.is_none())
            .count()
    }

    /// The tasks of one of the two parts of the list, in order.
    pub(super) fn part(&self, completed: bool) -> Vec<TaskId> {
        self.session
            .tasks()
            .iter()
            .filter(|task| task.completed_at.is_some() == completed)
            .map(|task| task.id)
            .collect()
    }

    /// Completes the task or takes the completion back. If its row had the focus, it goes to
    /// the row that takes its place, or the one before, or the field.
    pub(super) fn toggle_task(&mut self, id: TaskId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(task) = self.session.tasks().iter().find(|task| task.id == id) else {
            return;
        };
        let completed = task.completed_at.is_some();
        // Whether the focus was on the box of the row or on the rest of it.
        let had_focus = self.task_focus.get(&id).and_then(|row| {
            let on_box = row.check.is_focused(window);
            (on_box || row.body.is_focused(window)).then_some(on_box)
        });
        let place = self.part(completed).iter().position(|&other| other == id);

        self.session.set_task_completed(&id, !completed);
        self.changed(cx);
        cx.notify();

        let part = self.part(completed);
        let Some(on_box) = had_focus.filter(|_| !part.contains(&id)) else {
            return;
        };
        let shown = !completed || self.completed_open;
        let next = place
            .and_then(|place| part.get(place).or(part.last()))
            .filter(|_| shown)
            // Else the task itself, if the part it went to is on screen.
            .or_else(|| (completed || self.completed_open).then_some(&id));
        match next.and_then(|next| self.task_focus.get(next)) {
            Some(row) if on_box => row.check.focus(window, cx),
            Some(row) => row.body.focus(window, cx),
            None => self
                .task_input
                .update(cx, |input, cx| input.focus(window, cx)),
        }
    }

    /// `w` is the width right of the sidebar.
    pub(super) fn tasks_screen(
        &mut self,
        w: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let l = self.session.language();
        let p = theme::palette(cx);
        let rule = color(p.rule);
        let beside = layout::detail_beside(w);
        let detail = self.detail_panel(beside, window, cx);
        let shown_beside = beside && detail.is_some();
        let lay = layout::tasks(if shown_beside { w - DETAIL_WIDTH } else { w });
        let pending = self.pending_count();
        let unknown = self.session.tasks_unknown();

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
            .child(
                div()
                    .v_flex()
                    .items_start()
                    .min_w_0()
                    .gap(px(INLINE_GAP))
                    .child(
                        display(lay.title_px, 1.)
                            .id("tasks-title")
                            .test_support()
                            .role(Role::Heading)
                            .aria_label(text::inbox_title(l))
                            .child(text::inbox_title(l)),
                    )
                    .child(
                        div()
                            .text_size(px(TEXT))
                            .line_height(relative(1.4))
                            .text_color(color(p.ink_soft))
                            .child(text::inbox_note(l)),
                    ),
            )
            .when(!unknown, |this| {
                this.child(
                    label_text(p)
                        .id("tasks-count")
                        .test_support()
                        .role(Role::Label)
                        .aria_label(text::pending_count(l, pending))
                        .flex_none()
                        .child(text::pending_count(l, pending)),
                )
            });

        // Its border is always the wide one, so the focus needs a line of its own.
        let writing = self.task_input.focus_handle(cx).is_focused(window);
        let field = div()
            .flex_none()
            .bg(color(p.sheet))
            .px(px(lay.pad_x))
            .py(px(lay.field_pad_y))
            .border_b_1()
            .border_color(rule)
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
                                .aria_label(text::add_task(l))
                                .appearance(false)
                                .on_paste(paste_in_one_line(self.task_input.clone())),
                        ),
                    )
                    .when(lay.hint, |this| {
                        this.child(label_text(p).flex_none().child(text::add_task_hint(l)))
                    })
                    .when(writing, |this| this.child(framed_field_focus(color(p.ink)))),
            );

        let body = if unknown {
            unknown_tasks(l, p, &lay)
        } else if self.session.tasks().is_empty() {
            no_tasks(l, p, &lay)
        } else {
            self.task_lists(&lay, window, cx)
        };
        let scroll = self.task_scroll.clone();
        let list = div()
            .id("tasks-list")
            .test_support()
            .flex_1()
            .min_h_0()
            .relative()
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
            // Below the list and the detail, so Esc closes it from either.
            .on_key_down(cx.listener(Self::escape_detail));
        let list_part = div()
            .v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(header)
            .child(field)
            .child(list);
        match detail {
            // It takes the place of the list.
            Some(detail) if !beside => screen.child(detail),
            detail => screen.h_flex().child(list_part).children(detail),
        }
        .into_any_element()
    }

    fn task_lists(
        &mut self,
        lay: &layout::Tasks,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let l = self.session.language();
        let p = theme::palette(cx);
        let tasks = self.session.tasks().to_vec();
        self.task_focus
            .retain(|id, _| tasks.iter().any(|task| task.id == *id));
        for task in &tasks {
            self.task_focus
                .entry(task.id)
                .or_insert_with(|| RowFocus::new(cx));
        }
        let (done, pending): (Vec<Task>, Vec<Task>) = tasks
            .into_iter()
            .partition(|task| task.completed_at.is_some());
        let done_count = done.len();
        let open = self.completed_open;

        // The rows on screen, in order: what the arrows walk along.
        let shown: Vec<RowFocus> = pending
            .iter()
            .chain(done.iter().filter(|_| open))
            .map(|task| self.task_focus[&task.id].clone())
            .collect();
        let reveal = self.task_reveal.take();
        let today = self.today();
        let open_id = self.detail_id();
        let mut place = 0;
        let mut row = |task: &Task, window: &mut Window, cx: &mut Context<Self>| {
            let id = task.id;
            let (follows, drawn) = follow(("task-follow", place), &self.task_scroll, window, cx);
            let app = cx.weak_entity();
            let opener = app.clone();
            let completed = task.completed_at.is_some();
            let due = task.due.map(|due| {
                (
                    text::due_short(l, due.date, due.time, today),
                    // A completed task is not late.
                    due.date < today && !completed,
                )
            });
            let name = text::task_row_name(
                l,
                &task.title,
                due.as_ref().map(|(said, past)| (said.as_str(), *past)),
                task.urgent,
                task.important,
            );
            let detail = RowDetail {
                due: due.map(|(said, past)| (said.into(), past)),
                urgent: task.urgent.then(|| text::urgent(l).into()),
                important: task.important.then(|| text::important(l).into()),
            };
            let previous = place.checked_sub(1).map(|i| shown[i].clone());
            let next = shown.get(place + 1).cloned();
            let new = reveal == Some(place);
            let scroll = self.task_scroll.clone();
            place += 1;
            div()
                .id(("task-item", place - 1))
                .role(Role::ListItem)
                .track_focus(&follows)
                .relative()
                .flex_none()
                .border_b_1()
                .border_color(color(p.rule))
                .child(
                    canvas(
                        move |bounds, window, _| {
                            drawn.set(bounds);
                            let below = bounds.bottom() - scroll.bounds().bottom();
                            if new && below > px(0.) {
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
                .child(
                    TaskRow::new(
                        row_id(id),
                        box_id(id),
                        name,
                        text::complete_task(l, &task.title),
                        breakable_name(&task.title),
                        completed,
                        shown[place - 1].clone(),
                    )
                    .neighbours(previous, next)
                    .detail(detail)
                    .open(open_id == Some(id))
                    .on_open(move |window, cx| {
                        opener
                            .update(cx, |this, cx| this.open_detail(id, window, cx))
                            .ok();
                    })
                    .on_press(move |window, cx| {
                        app.update(cx, |this, cx| this.toggle_task(id, window, cx))
                            .ok();
                    }),
                )
        };

        let mut body = div()
            .v_flex()
            .px(px(lay.pad_x))
            .pt(px(lay.list_pad_top))
            .pb(px(lay.list_pad_bottom));
        if !pending.is_empty() {
            let rows: Vec<_> = pending.iter().map(|t| row(t, window, cx)).collect();
            body = body.child(
                div()
                    .id("tasks-pending")
                    .test_support()
                    .role(Role::List)
                    .aria_label(text::pending_tasks(l))
                    .v_flex()
                    // No rule above the first row: the edge of the field is just over it.
                    .children(rows),
            );
        }
        if done_count > 0 {
            let app = cx.weak_entity();
            body = body.child(
                div()
                    .flex_none()
                    .when(!pending.is_empty(), |this| this.mt(px(PANEL_PAD)))
                    .child(
                        Disclosure::new(
                            "tasks-completed-toggle",
                            text::completed_toggle(l, done_count),
                            text::completed(l),
                            done_count,
                            open,
                        )
                        // At the start of the list the edge of the field is just over it.
                        .ruled_above(!pending.is_empty())
                        .on_press(move |_, cx| {
                            app.update(cx, |this, cx| {
                                this.completed_open = !this.completed_open;
                                cx.notify();
                            })
                            .ok();
                        }),
                    ),
            );
            if open {
                let rows: Vec<_> = done.iter().map(|t| row(t, window, cx)).collect();
                body = body.child(
                    div()
                        .id("tasks-completed")
                        .test_support()
                        .role(Role::List)
                        .aria_label(text::completed_tasks(l))
                        .v_flex()
                        .children(rows),
                );
            }
        }
        body
    }
}

/// What the list shows with nothing to show: an invitation on the empty grid.
fn no_tasks(l: Language, p: Palette, lay: &layout::Tasks) -> Div {
    notice_cell(p, lay).child(
        card(p)
            .id("tasks-empty")
            .test_support()
            .child(title(TEXT_SECTION).child(text::no_tasks_title(l)))
            .child(
                div()
                    .text_size(px(TEXT))
                    .line_height(relative(1.4))
                    .text_color(color(p.ink_soft))
                    .child(text::no_tasks_body(l)),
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
fn paste_in_one_line(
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
