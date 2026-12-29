// SPDX-License-Identifier: GPL-3.0-or-later

//! The steps of a task, in its detail: a box and a text for each, and the field where the next
//! one is written. A step is completed, renamed, moved and deleted here.

use std::cell::Cell;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::base::Button as Pressable;
use gpui_kit::component::{
    Icon, IconName, Sizable as _, Size, StyledExt as _,
    input::{
        Escape, IndentInline, Input, InputEvent, InputState, OutdentInline, Textarea, TextareaState,
    },
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AccessibleAction, AnyElement, App, Bounds, ClickEvent, Context, Entity, FocusHandle,
    Focusable as _, KeyDownEvent, KeyboardButton, MouseButton, Pixels, Role, ScrollHandle,
    SharedString, Subscription, TestSupportExt as _, Window, canvas, div, point, px,
};

use open_productivity_core::{Subtask, Task, TaskId};

use crate::app::view::AppView;
use crate::components::controls::checkbox::CheckBox;
use crate::components::controls::glyph::Glyph;
use crate::components::controls::icon_button::IconButton;
use crate::components::controls::{Line, focus_line, focus_visible};
use crate::components::parts::{breakable_name, label_text};
use crate::design::scale::*;
use crate::design::theme::{self, Palette, color};
use crate::design::ticks::{Epoch, Ticker, check_square};
use crate::design::transitions;
use crate::screens::tasks::drag::{DragSource, Dragged, Mark};
use crate::screens::tasks::list::paste_in_one_line;
use crate::screens::tasks::motions::StepFace;
use crate::screens::tasks::task_detail::{TaskDetail, one_line, redraw_on_new_width};
use crate::text;

/// What of the section has to be brought into view on the next frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reveal {
    Step(TaskId),
    Add,
}

/// What a step keeps while its detail is open.
struct StepFocus {
    /// Around the row: whether the focus is anywhere in it.
    row: FocusHandle,
    check: FocusHandle,
    text: FocusHandle,
    delete: FocusHandle,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    _followed: Subscription,
}

/// The text of a step being changed.
struct StepEdit {
    id: TaskId,
    field: Entity<TextareaState>,
    width: Rc<Cell<Pixels>>,
    _subscription: Subscription,
}

/// The state of the section. It goes with the detail.
pub(crate) struct Steps {
    /// Where the next step is written.
    add: Entity<InputState>,
    add_bounds: Rc<Cell<Bounds<Pixels>>>,
    focus: HashMap<TaskId, StepFocus>,
    edit: Option<StepEdit>,
    reveal: Rc<Cell<Option<Reveal>>>,
    _subscriptions: [Subscription; 2],
}

/// Scrolls so that `bounds` is inside what `scroll` shows.
fn bring_into_view(scroll: &ScrollHandle, bounds: Bounds<Pixels>, window: &mut Window) {
    let view = scroll.bounds();
    let by = if bounds.bottom() > view.bottom() {
        view.bottom() - bounds.bottom()
    } else if bounds.top() < view.top() {
        view.top() - bounds.top()
    } else {
        return;
    };
    let at = scroll.offset();
    scroll.set_offset(point(at.x, at.y + by));
    window.refresh();
}

/// Brings the row into view when the focus comes to it, as with Tab.
fn follow_focus(
    handle: &FocusHandle,
    scroll: ScrollHandle,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    window: &mut Window,
    cx: &mut App,
) -> Subscription {
    window.on_focus_in(handle, cx, move |window, _| {
        // A click is on what is already in view.
        if window.last_input_was_keyboard() {
            bring_into_view(&scroll, bounds.get(), window);
        }
    })
}

/// Keeps where the element is, and scrolls to it when it was asked for.
fn placed(
    what: Reveal,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    reveal: Rc<Cell<Option<Reveal>>>,
    scroll: ScrollHandle,
    moving: bool,
) -> impl IntoElement {
    canvas(
        move |drawn, window, _| {
            bounds.set(drawn);
            if reveal.get() == Some(what) {
                // While rows are moving it is not where it will end up.
                if !moving {
                    reveal.set(None);
                }
                bring_into_view(&scroll, drawn, window);
            }
        },
        |_, (), _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// A step only painted, on its way out.
fn leaving_step(id: TaskId, face: &StepFace, p: Palette) -> AnyElement {
    let ink = color(p.ink);
    let mark = check_square(CHECK_ROW, face.completed, None, ink, ink, color(p.paper));
    div()
        .debug_selector(move || format!("leaving-{id}"))
        .flex_none()
        .h_flex()
        .items_start()
        .gap(px(ROW_PAD - (CHECK_TARGET - CHECK_ROW) / 2.))
        .border_b_1()
        .border_color(color(p.rule_faint))
        .child(
            div()
                .flex_none()
                .h_flex()
                .items_center()
                .justify_center()
                .size(px(CHECK_TARGET))
                .ml(px(-(CHECK_TARGET - CHECK_ROW) / 2.))
                .mt(px((FIELD_HEIGHT - CHECK_TARGET) / 2.))
                .child(mark),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .min_h(px(FIELD_HEIGHT))
                .h_flex()
                .py(px(LABEL_GAP))
                .pr(px(BLOCK_GAP))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(TEXT))
                        .line_height(px(STEP_LINE))
                        .text_color(color(if face.completed { p.ink_soft } else { p.ink }))
                        .when(face.completed, |this| this.line_through())
                        .child(breakable_name(&face.title)),
                ),
        )
        // The room of the button to delete.
        .child(div().flex_none().w(px(SMALL_BUTTON)))
        .into_any_element()
}

fn step_id(part: &str, id: TaskId) -> gpui_kit::ElementId {
    gpui_kit::ElementId::Name(format!("step-{part}-{id}").into())
}

impl Steps {
    /// Whether the field for a new step has the focus and, if so, nothing is written in it.
    pub(crate) fn add_field_empty(&self, window: &Window, cx: &App) -> Option<bool> {
        use gpui_kit::Focusable as _;
        self.add
            .focus_handle(cx)
            .is_focused(window)
            .then(|| self.add.read(cx).value().is_empty())
    }
}

impl AppView {
    pub(crate) fn new_steps(
        &self,
        task: TaskId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Steps {
        let l = self.session.language();
        let add =
            cx.new(|cx| InputState::new(window, cx).placeholder(text::add_subtask(l).to_string()));
        let entered = cx.subscribe_in(&add, window, move |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) && this.detail_id() == Some(task) {
                this.add_step(window, cx);
            }
        });
        let changed = cx.observe(&add, |_, _, cx| cx.notify());
        Steps {
            add,
            add_bounds: Rc::default(),
            focus: HashMap::new(),
            edit: None,
            reveal: Rc::default(),
            _subscriptions: [entered, changed],
        }
    }

    fn open_task_of_detail(&self) -> Option<&Task> {
        self.task(self.detail_id()?)
    }

    /// Before drawing: every step of the task has its focus, and those gone do not.
    pub(crate) fn sync_steps(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<TaskId> = self
            .open_task_of_detail()
            .map(|task| task.subtasks.iter().map(|step| step.id).collect())
            .unwrap_or_default();
        let Some(detail) = &mut self.detail else {
            return;
        };
        let scroll = detail.scroll.clone();
        let steps = &mut detail.steps;
        steps.focus.retain(|id, _| ids.contains(id));
        if steps
            .edit
            .as_ref()
            .is_some_and(|edit| !ids.contains(&edit.id))
        {
            steps.edit = None;
        }
        for &id in &ids {
            steps.focus.entry(id).or_insert_with(|| {
                let row = cx.focus_handle();
                let bounds: Rc<Cell<Bounds<Pixels>>> = Rc::default();
                let followed = follow_focus(&row, scroll.clone(), bounds.clone(), window, cx);
                StepFocus {
                    row,
                    check: cx.focus_handle().tab_stop(true),
                    text: cx.focus_handle().tab_stop(true),
                    delete: cx.focus_handle().tab_stop(true),
                    bounds,
                    _followed: followed,
                }
            });
        }
    }

    /// Before drawing: which steps arrive, leave or change place.
    pub(crate) fn sync_step_rows(&mut self, cx: &mut Context<Self>) {
        let Some(task) = self.open_task_of_detail() else {
            return;
        };
        let live: Vec<((), TaskId)> = task.subtasks.iter().map(|step| ((), step.id)).collect();
        let faces: Vec<StepFace> = task
            .subtasks
            .iter()
            .map(|step| StepFace {
                title: step.title.clone().into(),
                completed: step.completed_at.is_some(),
            })
            .collect();
        let mut what = DefaultHasher::new();
        (cx.global::<Epoch>().0, task.id).hash(&mut what);
        let now = cx.background_executor().now();
        let still = transitions::still(cx) || self.drag.is_some();
        let Some(scroll) = self.detail.as_ref().map(|detail| detail.scroll.clone()) else {
            return;
        };
        let rows = &mut self.motions.steps;
        rows.update(what.finish(), &live, now, still, |_, _| Duration::ZERO);
        rows.forget_leaving(|item| item.face.is_none() || item.out_of_view(&scroll));
        let mut faces = faces.into_iter();
        for item in rows.items_mut().iter_mut().filter(|item| !item.leaving()) {
            item.face = faces.next();
        }
    }

    /// The focus on the text of the step.
    pub(crate) fn focus_step(&mut self, id: TaskId, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(focus) = self
            .detail
            .as_ref()
            .and_then(|detail| detail.steps.focus.get(&id))
        {
            focus.text.focus(window, cx);
        }
    }

    /// Saves what is written in the section and not confirmed yet.
    pub(crate) fn flush_steps(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_step(cx);
        self.add_step(window, cx);
    }

    /// Adds what the field has as a step of the task of the detail.
    fn add_step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(detail) = &self.detail else { return };
        let (task, field) = (detail.id, detail.steps.add.clone());
        if self.task(task).is_none() {
            return;
        }
        let typed = one_line(&field.read(cx).value());
        if self.session.add_subtask(&task, &typed).is_some() {
            field.update(cx, |field, cx| field.set_value("", window, cx));
            if let Some(detail) = &self.detail {
                detail.steps.reveal.set(Some(Reveal::Add));
            }
        }
        self.changed(cx);
        cx.notify();
    }

    fn toggle_step(&mut self, id: TaskId, cx: &mut Context<Self>) {
        let Some(step) = self
            .open_task_of_detail()
            .and_then(|task| task.subtasks.iter().find(|step| step.id == id))
        else {
            return;
        };
        let completed = step.completed_at.is_some();
        self.session.set_subtask_completed(&id, !completed);
        self.changed(cx);
        cx.notify();
    }

    fn edit_step(&mut self, id: TaskId, window: &mut Window, cx: &mut Context<Self>) {
        // One that could not be saved stays open: another would take its place.
        if !self.commit_step(cx) {
            return;
        }
        let Some(title) = self
            .open_task_of_detail()
            .and_then(|task| task.subtasks.iter().find(|step| step.id == id))
            .map(|step| step.title.clone())
        else {
            return;
        };
        let field = cx.new(|cx| {
            TextareaState::new(window, cx)
                // As many rows as it takes: all of the text is seen.
                .auto_grow(1, 100)
                .submit_on_enter(true)
        });
        // Written in, and not given as its value, to leave the cursor at the end.
        field.update(cx, |field, cx| {
            field.insert(title, window, cx);
            field.focus(window, cx);
        });
        let subscription =
            cx.subscribe_in(
                &field,
                window,
                move |this, _, event, window, cx| match event {
                    InputEvent::PressEnter { .. } => {
                        if this.commit_step(cx) {
                            this.focus_step(id, window, cx);
                        }
                    }
                    // Also said when the window is left, with the field still in use.
                    InputEvent::Blur if window.is_window_active() => {
                        this.commit_step(cx);
                    }
                    _ => {}
                },
            );
        if let Some(detail) = &mut self.detail {
            detail.steps.edit = Some(StepEdit {
                id,
                field,
                width: Rc::default(),
                _subscription: subscription,
            });
            detail.steps.reveal.set(Some(Reveal::Step(id)));
        }
        cx.notify();
    }

    /// Saves the text being changed, if there is one, and closes its field. An empty one
    /// leaves the step as it was. `false` if it could not be saved: the field stays, with
    /// what was written.
    fn commit_step(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(edit) = self
            .detail
            .as_ref()
            .and_then(|detail| detail.steps.edit.as_ref())
        else {
            return true;
        };
        let (id, typed) = (edit.id, one_line(&edit.field.read(cx).value()));
        let saved = self.session.rename_subtask(&id, &typed);
        if saved && let Some(detail) = &mut self.detail {
            detail.steps.edit = None;
        }
        self.changed(cx);
        cx.notify();
        saved
    }

    fn cancel_step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self
            .detail
            .as_mut()
            .and_then(|detail| detail.steps.edit.take())
        else {
            return;
        };
        self.focus_step(edit.id, window, cx);
        cx.notify();
    }

    /// Deletes the step. The focus goes to the next one, or the one before, or the field.
    pub(crate) fn delete_step(&mut self, id: TaskId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(steps) = self.open_task_of_detail().map(|task| &task.subtasks) else {
            return;
        };
        let Some(at) = steps.iter().position(|step| step.id == id) else {
            return;
        };
        let next = steps
            .get(at + 1)
            .or_else(|| at.checked_sub(1).and_then(|before| steps.get(before)))
            .map(|step| step.id);
        let deleted = self.session.delete_subtask(&id);
        self.changed(cx);
        cx.notify();
        if !deleted {
            return;
        }
        match next {
            Some(next) => self.focus_step(next, window, cx),
            None => {
                if let Some(detail) = &self.detail {
                    let add = detail.steps.add.clone();
                    add.update(cx, |add, cx| add.focus(window, cx));
                }
            }
        }
    }

    /// Moves the step to `index` among the others and says where it is now.
    pub(crate) fn move_step(&mut self, id: TaskId, index: usize, cx: &mut Context<Self>) {
        let Some(steps) = self.open_task_of_detail().map(|task| &task.subtasks) else {
            return;
        };
        let count = steps.len();
        let Some((at, name)) = steps
            .iter()
            .enumerate()
            .find(|(_, step)| step.id == id)
            .map(|(at, step)| (at, step.title.clone()))
        else {
            return;
        };
        if at != index && index < count && self.session.move_subtask(&id, index) {
            self.announce_move(&name, index, count);
            if let Some(detail) = &self.detail {
                detail.steps.reveal.set(Some(Reveal::Step(id)));
            }
        }
        self.changed(cx);
        cx.notify();
    }

    /// Supr deletes, the arrows go to the steps around and with Alt move the step.
    fn key_on_step(
        &mut self,
        id: TaskId,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(detail) = &self.detail else { return };
        // The field of the text has keys of its own.
        if detail.steps.edit.as_ref().is_some_and(|edit| edit.id == id) {
            return;
        }
        let key = event.keystroke.key.as_str();
        let m = &event.keystroke.modifiers;
        if key == "delete" && !m.modified() {
            cx.stop_propagation();
            self.delete_step(id, window, cx);
            return;
        }
        if !matches!(key, "up" | "down") || m.control || m.shift || m.platform {
            return;
        }
        cx.stop_propagation();
        let Some(steps) = self.open_task_of_detail().map(|task| &task.subtasks) else {
            return;
        };
        let Some(at) = steps.iter().position(|step| step.id == id) else {
            return;
        };
        let to = if key == "down" {
            at + 1
        } else {
            at.wrapping_sub(1)
        };
        let Some(other) = steps.get(to).map(|step| step.id) else {
            return;
        };
        if m.alt {
            self.move_step(id, to, cx);
            return;
        }
        let Some(detail) = &self.detail else { return };
        let (Some(from), Some(target)) =
            (detail.steps.focus.get(&id), detail.steps.focus.get(&other))
        else {
            return;
        };
        // On the same control of the other row.
        let handle = if from.check.is_focused(window) {
            &target.check
        } else if from.delete.is_focused(window) {
            &target.delete
        } else {
            &target.text
        };
        handle.focus(window, cx);
    }

    fn steps_moving(&self, cx: &App) -> bool {
        let now = cx.background_executor().now();
        let items = self.motions.steps.items();
        items.iter().any(|item| item.look(now).moving)
    }

    pub(crate) fn steps_section(
        &self,
        detail: &TaskDetail,
        task: &Task,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let l = self.session.language();
        let p = theme::palette(cx);
        let count = task.subtasks.len();
        let done = task
            .subtasks
            .iter()
            .filter(|step| step.completed_at.is_some())
            .count();
        let now = cx.background_executor().now();
        let moving = self.steps_moving(cx);
        let mut rows: Vec<AnyElement> = Vec::new();
        for item in self.motions.steps.items() {
            if item.out_of_view(&detail.scroll) {
                item.hurry();
            }
            let look = item.look(now);
            if look.moving {
                window.request_animation_frame();
            }
            let row = if item.leaving() {
                item.face
                    .as_ref()
                    .map(|face| leaving_step(item.key, face, p))
            } else {
                task.subtasks
                    .iter()
                    .position(|step| step.id == item.key)
                    .and_then(|at| {
                        let step = &task.subtasks[at];
                        self.step_row(detail, step, at, count, p, window, cx)
                    })
            };
            if let Some(row) = row {
                rows.push(item.frame(look, row).into_any_element());
            }
        }
        let listed = !rows.is_empty();
        div()
            .id("steps")
            .test_support()
            .flex_none()
            .v_flex()
            .child(
                div()
                    .h_flex()
                    .justify_between()
                    .pb(px(LABEL_GAP))
                    .child(label_text(p).child(text::subtasks(l)))
                    .when(count > 0, |this| {
                        let said = text::of_count(l, done, count);
                        this.child(
                            label_text(p)
                                .id("steps-done")
                                .test_support()
                                .role(Role::Label)
                                .aria_label(said.clone())
                                .child(Ticker::new(
                                    format!("steps-done-{}", task.id),
                                    done * 1000 + count,
                                    said,
                                )),
                        )
                    }),
            )
            .when(listed, |this| {
                let list = div()
                    .relative()
                    .v_flex()
                    .border_t_1()
                    .border_color(color(p.rule));
                this.child(if count > 0 {
                    list.id("steps-list")
                        .test_support()
                        .role(Role::List)
                        .aria_label(text::subtasks(l))
                        .child(self.marks.measure(Mark::Steps))
                        .children(rows)
                        .into_any_element()
                } else {
                    list.children(rows).into_any_element()
                })
            })
            .child(self.add_step_field(detail, count == 0, moving, p, window, cx))
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn step_row(
        &self,
        detail: &TaskDetail,
        step: &Subtask,
        at: usize,
        count: usize,
        p: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let l = self.session.language();
        let id = step.id;
        let focus = detail.steps.focus.get(&id)?;
        let edit = detail.steps.edit.as_ref().filter(|edit| edit.id == id);
        let completed = step.completed_at.is_some();
        let dragged = self.dragged() == Some(Dragged::Step(id));
        let title: SharedString = step.title.clone().into();
        let app = cx.weak_entity();
        let hovered = window.use_keyed_state(step_id("hover", id), cx, |_, _| false);
        // Not on the row that is being moved.
        let delete_shown =
            !dragged && (*hovered.read(cx) || focus.row.contains_focused(window, cx));
        let ink = color(if dragged { p.past } else { p.ink });
        let soft = color(if dragged { p.past } else { p.ink_soft });

        let check = {
            let app = app.clone();
            CheckBox::new(
                step_id("check", id),
                text::complete_task(l, &step.title),
                completed,
            )
            .small()
            .focus(focus.check.clone())
            .on_press(move |_, cx| {
                app.update(cx, |this, cx| this.toggle_step(id, cx)).ok();
            })
        };
        // The box does not drag the row.
        let check = div()
            .flex_none()
            .ml(px(-(CHECK_TARGET - CHECK_ROW) / 2.))
            .mt(px((FIELD_HEIGHT - CHECK_TARGET) / 2.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(check);

        let content = match edit {
            Some(edit) => div()
                .id("step-field")
                .test_support()
                .relative()
                .flex_1()
                .min_w_0()
                // The text stays about where it was, and the row as tall.
                .ml(px(-INLINE_GAP))
                .v_flex()
                .justify_center()
                .min_h(px(FIELD_HEIGHT - 2. * HAIR_GAP))
                .my(px(HAIR_GAP))
                .border_2()
                .border_color(color(p.ink))
                .child(redraw_on_new_width(edit.width.clone()))
                .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                    cx.stop_propagation();
                    this.cancel_step(window, cx);
                }))
                .capture_action(|_: &IndentInline, window, cx| {
                    cx.stop_propagation();
                    window.focus_next(cx);
                })
                .capture_action(|_: &OutdentInline, window, cx| {
                    cx.stop_propagation();
                    window.focus_prev(cx);
                })
                .child(
                    Textarea::new(&edit.field)
                        .aria_label(text::subtask_label(l))
                        .appearance(false)
                        // The smallest paddings the library has, for a row of one line.
                        .with_size(Size::XSmall)
                        .text_size(px(TEXT))
                        .line_height(px(STEP_LINE)),
                )
                .into_any_element(),
            None => {
                let edit = {
                    let app = app.clone();
                    Rc::new(move |window: &mut Window, cx: &mut App| {
                        app.update(cx, |this, cx| this.edit_step(id, window, cx))
                            .ok();
                    })
                };
                let toggle = app.clone();
                let for_reader = edit.clone();
                let focused = focus_visible(&focus.text, window);
                Pressable::new(step_id("text", id))
                    .accessibility_label(text::subtask_name(
                        l,
                        &step.title,
                        completed,
                        at + 1,
                        count,
                    ))
                    .track_focus(&focus.text)
                    .on_click(move |event, window, cx| match event {
                        // As in the rows of the tasks, Space completes.
                        ClickEvent::Keyboard(key)
                            if matches!(key.button, KeyboardButton::Space) =>
                        {
                            toggle.update(cx, |this, cx| this.toggle_step(id, cx)).ok();
                        }
                        _ => edit(window, cx),
                    })
                    .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                        for_reader(window, cx)
                    })
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .min_h(px(FIELD_HEIGHT))
                    .justify_start()
                    .cursor_pointer()
                    .py(px(LABEL_GAP))
                    // The field takes this much on that side, its border, its padding and the
                    // room the library leaves for the cursor, so both break into the same lines.
                    .pr(px(BLOCK_GAP))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(TEXT))
                            .line_height(px(STEP_LINE))
                            .text_color(if completed { soft } else { ink })
                            .when(completed, |this| this.line_through())
                            .child(breakable_name(&step.title)),
                    )
                    .when(focused, |this| {
                        this.child(focus_line(Line::Inside(color(p.ink))))
                    })
                    .into_any_element()
            }
        };

        let delete = {
            let app = app.clone();
            IconButton::new(
                step_id("delete", id),
                text::delete_subtask(l, &step.title),
                IconName::Close,
            )
            .glyph(Glyph::Trash)
            .size(SMALL_BUTTON)
            .focus(focus.delete.clone())
            .on_press(move |window, cx| {
                app.update(cx, |this, cx| this.delete_step(id, window, cx))
                    .ok();
            })
        };
        // Always there, so Tab reaches it; only seen under the pointer or with the focus.
        let delete = div()
            .id(step_id("actions", id))
            .flex_none()
            .mt(px((FIELD_HEIGHT - SMALL_BUTTON) / 2.))
            .opacity(if delete_shown { 1. } else { 0. })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .when(delete_shown, |this| {
                this.child(
                    div()
                        .id(step_id("delete-shown", id))
                        .test_support()
                        .absolute()
                        .size_0(),
                )
            })
            .child(delete);

        let drag = edit.is_none().then(|| DragSource {
            app,
            item: Dragged::Step(id),
            title,
        });
        let row = div()
            .id(step_id("row", id))
            .test_support()
            .role(Role::ListItem)
            .track_focus(&focus.row)
            .on_key_down(
                cx.listener(move |this, event, window, cx| this.key_on_step(id, event, window, cx)),
            )
            .on_hover(move |over, _, cx| {
                hovered.update(cx, |hovered, cx| {
                    *hovered = *over;
                    cx.notify();
                })
            })
            .relative()
            .flex_none()
            .h_flex()
            .items_start()
            .gap(px(ROW_PAD - (CHECK_TARGET - CHECK_ROW) / 2.))
            .border_b_1()
            .border_color(color(p.rule_faint))
            .when(delete_shown, |this| this.bg(color(p.paper)))
            .child(self.marks.measure(Mark::Step(id)))
            .child(placed(
                Reveal::Step(id),
                focus.bounds.clone(),
                detail.steps.reveal.clone(),
                detail.scroll.clone(),
                self.steps_moving(cx),
            ))
            .child(check)
            .child(content)
            .child(delete);
        Some(match drag {
            Some(source) => source.wire(row).into_any_element(),
            None => row.into_any_element(),
        })
    }

    /// Framed like a field while it is written in, and while it is all there is.
    fn add_step_field(
        &self,
        detail: &TaskDetail,
        alone: bool,
        moving: bool,
        p: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let l = self.session.language();
        let field = detail.steps.add.clone();
        let writing = field.focus_handle(cx).is_focused(window);
        let framed = writing || alone;
        div()
            .id("step-add")
            .test_support()
            .relative()
            .flex_none()
            .h_flex()
            .items_center()
            .h(px(FIELD_HEIGHT))
            .when(framed, |this| {
                this.border_2()
                    .border_color(color(p.ink))
                    .px(px(INLINE_GAP))
            })
            .capture_action({
                let field = field.clone();
                move |_: &Escape, window, cx| {
                    // With nothing written, Esc does what it does in the rest of the detail.
                    if field.read(cx).value().is_empty() {
                        return;
                    }
                    field.update(cx, |field, cx| field.set_value("", window, cx));
                    cx.stop_propagation();
                }
            })
            .child(Icon::new(IconName::Plus).size(px(ICON)).flex_none())
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&field)
                        .id("step-new")
                        .aria_label(text::add_subtask(l))
                        .appearance(false)
                        .on_paste(paste_in_one_line(field.clone())),
                ),
            )
            .when(framed, |this| {
                this.child(label_text(p).flex_none().child(text::add_task_hint(l)))
            })
            // Alone it is framed also without the focus, which then needs a line of its own.
            .when(alone && writing, |this| {
                this.child(crate::components::controls::framed_field_focus(color(
                    p.ink,
                )))
            })
            .child(placed(
                Reveal::Add,
                detail.steps.add_bounds.clone(),
                detail.steps.reveal.clone(),
                detail.scroll.clone(),
                moving,
            ))
            .into_any_element()
    }
}

#[cfg(test)]
impl AppView {
    pub(crate) fn step_field(&self, cx: &App) -> String {
        self.detail.as_ref().map_or(String::new(), |detail| {
            detail.steps.add.read(cx).value().to_string()
        })
    }

    /// What the field of the step being edited has.
    pub(crate) fn step_edited(&self, cx: &App) -> String {
        self.detail
            .as_ref()
            .and_then(|detail| detail.steps.edit.as_ref())
            .map_or(String::new(), |edit| {
                edit.field.read(cx).value().to_string()
            })
    }

    pub(crate) fn typing_step(&self, window: &Window, cx: &App) -> bool {
        self.detail
            .as_ref()
            .is_some_and(|detail| detail.steps.add.focus_handle(cx).is_focused(window))
    }

    pub(crate) fn detail_offset(&self) -> Pixels {
        self.detail
            .as_ref()
            .map_or(px(0.), |detail| detail.scroll.offset().y)
    }
}
