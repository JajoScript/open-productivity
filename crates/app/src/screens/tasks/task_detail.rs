// SPDX-License-Identifier: GPL-3.0-or-later

//! The detail of a task: beside the list, or in its place in a narrow window. There is no
//! button to save: the toggles save as they are pressed, the date and the time when they are
//! confirmed, and the title and the note when their field is left.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::base::Popup;
use gpui_kit::component::{
    Icon, IconName, StyledExt as _,
    input::{IndentInline, InputEvent, OutdentInline, Textarea, TextareaState},
    scroll::{Scrollbar, ScrollbarAxis},
};
use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, AnyElement, App, Context, Div, Entity, FocusHandle, Focusable as _, KeyDownEvent,
    Pixels, Role, ScrollHandle, Stateful, Subscription, TestSupportExt as _, Window, canvas, div,
    px, relative,
};

use open_productivity_core::dates::{Date, Time};
use open_productivity_core::{Due, Language, Recurrence, Task, TaskChange, TaskId};

use crate::app::view::AppView;
use crate::components::controls::checkbox::CheckBox;
use crate::components::controls::chip::{Chip, ChipLook};
use crate::components::controls::glyph::Glyph;
use crate::components::controls::icon_button::IconButton;
use crate::components::controls::toggle::Toggle;
use crate::components::date_picker::{DateField, DateSettings, TimeField};
use crate::components::parts::label_text;
use crate::design::scale::*;
use crate::design::theme::{self, Palette, color};
use crate::design::transitions;
use crate::screens::tasks::controls::place_field::PlaceField;
use crate::screens::tasks::drag::Mark;
use crate::screens::tasks::move_picker;
use crate::screens::tasks::repeat::{Props as RepeatProps, RepeatField};
use crate::screens::tasks::subtasks::Steps;
use crate::screens::tasks::task_panel::{GROUP_ICON, INBOX_ICON, SUBGROUP_ICON};
use crate::state::{Section, TaskList};
use crate::text;

/// The fields of the task that is open. A new one for each task, so nothing typed for one
/// reaches another.
pub(crate) struct TaskDetail {
    pub(crate) id: TaskId,
    /// The list it was opened in.
    list: TaskList,
    title: Entity<TextareaState>,
    note: Entity<TextareaState>,
    date: Entity<DateField>,
    time: Entity<TimeField>,
    repeat: Entity<RepeatField>,
    /// What the date field was last given; it changes at midnight.
    settings: DateSettings,
    /// On the panel itself, where the focus goes when it opens.
    focus: FocusHandle,
    pub(crate) scroll: ScrollHandle,
    /// The question before deleting is shown.
    confirming: bool,
    delete: FocusHandle,
    cancel: FocusHandle,
    /// The widths the title and the note were last drawn at.
    title_width: Rc<Cell<Pixels>>,
    note_width: Rc<Cell<Pixels>>,
    pub(crate) steps: Steps,
    _subscriptions: [Subscription; 2],
}

impl AppView {
    /// The date of this computer, as the clock last read it.
    pub(crate) fn today(&self) -> Date {
        self.moment.minute().0
    }

    pub(crate) fn detail_id(&self) -> Option<TaskId> {
        self.detail.as_ref().map(|detail| detail.id)
    }

    pub(crate) fn task(&self, id: TaskId) -> Option<&Task> {
        self.session.tasks().iter().find(|task| task.id == id)
    }

    pub(crate) fn date_settings(&self) -> DateSettings {
        DateSettings {
            today: self.today(),
            first_weekday: self.session.first_weekday(),
            language: self.session.language(),
        }
    }

    /// Saves at once the number written in the box of the rule, if it changes it.
    pub(crate) fn commit_repeat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(detail) = &self.detail else { return };
        let (id, repeat) = (detail.id, detail.repeat.clone());
        let rule = repeat.update(cx, |repeat, cx| repeat.take_commit(window, cx));
        if let Some(rule) = rule {
            self.save_repeat(id, Some(rule), window, cx);
        }
    }

    fn repeat_props(&self, task: &Task) -> RepeatProps {
        RepeatProps {
            settings: self.date_settings(),
            rule: task.recurrence.clone(),
            due: task.due.map(|due| due.date),
            completed: task.completed_at.is_some(),
        }
    }

    /// Shows the detail of the task, in the place of any other.
    pub(crate) fn open_detail(&mut self, id: TaskId, window: &mut Window, cx: &mut Context<Self>) {
        if self.detail_id() != Some(id) {
            self.flush_detail(window, cx);
            let Some(task) = self.task(id).cloned() else {
                return;
            };
            self.detail = Some(self.new_detail(&task, window, cx));
        }
        if let Some(detail) = &self.detail {
            detail.focus.focus(window, cx);
        }
        cx.notify();
    }

    fn new_detail(&self, task: &Task, window: &mut Window, cx: &mut Context<Self>) -> TaskDetail {
        let id = task.id;
        let settings = self.date_settings();
        let title = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 6)
                // Enter saves; it does not make a second line.
                .submit_on_enter(true)
                .default_value(task.title.clone())
        });
        let note = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(4, 12)
                .default_value(task.note.clone())
        });
        let titled = cx.subscribe_in(&title, window, move |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.save_title(id, window, cx);
            }
        });
        let noted = cx.subscribe_in(&note, window, move |this, _, event, window, cx| {
            if matches!(event, InputEvent::Blur) {
                this.save_note(id, window, cx);
            }
        });
        let app = cx.weak_entity();
        let date = cx.new(|cx| {
            let on_change = move |date, window: &mut Window, cx: &mut App| {
                app.update(cx, |this, cx| this.save_date(id, date, window, cx))
                    .ok();
            };
            DateField::new(
                settings,
                task.due.map(|due| due.date),
                on_change,
                window,
                cx,
            )
        });
        let app = cx.weak_entity();
        let time = cx.new(|cx| {
            let on_change = move |time, window: &mut Window, cx: &mut App| {
                app.update(cx, |this, cx| this.save_time(id, time, window, cx))
                    .ok();
            };
            TimeField::new(
                settings.language,
                task.due.and_then(|due| due.time),
                task.due.is_some(),
                on_change,
                window,
                cx,
            )
        });
        let app = cx.weak_entity();
        let props = self.repeat_props(task);
        let scroll = ScrollHandle::default();
        let repeat = cx.new(|cx| {
            let on_change = move |rule, window: &mut Window, cx: &mut App| {
                app.update(cx, |this, cx| this.save_repeat(id, rule, window, cx))
                    .ok();
            };
            RepeatField::new(props, scroll.clone(), on_change, window, cx)
        });
        TaskDetail {
            id,
            list: self.list(),
            title,
            note,
            date,
            time,
            repeat,
            settings,
            focus: cx.focus_handle(),
            scroll,
            confirming: false,
            delete: cx.focus_handle().tab_stop(true),
            cancel: cx.focus_handle().tab_stop(true),
            title_width: Rc::default(),
            note_width: Rc::default(),
            steps: self.new_steps(id, window, cx),
            _subscriptions: [titled, noted],
        }
    }

    /// Before drawing: the detail goes when the tasks are left, and follows the day.
    pub(crate) fn sync_detail(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(detail) = &self.detail else { return };
        let (id, list) = (detail.id, detail.list);
        let on_tasks = self.workspace_open()
            && self.session.opening().is_none()
            && self.session.section == Section::Tasks(list);
        if !on_tasks {
            let inside = detail.focus.contains_focused(window, cx);
            self.close_picker(cx);
            self.flush_detail(window, cx);
            self.detail = None;
            // What had the focus is gone, and Tab goes nowhere from there.
            if inside {
                window.blur(cx);
            }
        } else if self.task(id).is_none() {
            // Gone with its series: the next one, taken out when the one before was reopened.
            let inside = detail.focus.contains_focused(window, cx);
            self.detail = None;
            if inside {
                let live = self.shown_rows().first().map(|(_, id)| *id);
                self.focus_row(live, window, cx);
            }
        } else if self
            .detail
            .as_ref()
            .is_some_and(|detail| detail.settings.today != self.today())
        {
            let settings = self.date_settings();
            if let Some(detail) = &mut self.detail {
                detail.settings = settings;
                let value = detail.date.read(cx).value();
                detail
                    .date
                    .update(cx, |date, cx| date.set(settings, value, window, cx));
            }
        }
        if let Some(detail) = &self.detail
            && let Some(task) = self.task(detail.id)
        {
            let props = self.repeat_props(task);
            detail
                .repeat
                .update(cx, |field, cx| field.set(props, window, cx));
        }
        self.sync_steps(window, cx);
    }

    /// Saves what is written in the fields and not confirmed yet. It has to be called before
    /// the detail goes away: a field that is dropped with the focus does not say it was left.
    pub(crate) fn flush_detail(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(detail) = &self.detail else { return };
        let (id, date, time) = (detail.id, detail.date.clone(), detail.time.clone());
        self.commit_repeat(window, cx);
        self.save_title(id, window, cx);
        self.save_note(id, window, cx);
        date.update(cx, |date, cx| date.commit(window, cx));
        let value = date.read(cx).value();
        self.save_date(id, value, window, cx);
        time.update(cx, |time, cx| time.commit(window, cx));
        let value = time.read(cx).value();
        // Also an emptied one: the field says so later, and the window may be gone by then.
        self.save_time(id, value, window, cx);
        self.flush_steps(window, cx);
    }

    fn save(&mut self, id: TaskId, change: TaskChange, cx: &mut Context<Self>) {
        // A field may confirm after its task was deleted.
        if self.task(id).is_none() {
            return;
        }
        self.session.update_task(&id, change);
        self.changed(cx);
        cx.notify();
    }

    /// The rule of the task, or none. A task without a date gets the first one of the series,
    /// which the date field shows.
    fn save_repeat(
        &mut self,
        id: TaskId,
        rule: Option<Recurrence>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.task(id).is_none() {
            return;
        }
        let today = self.today();
        self.session.set_task_recurrence(&id, rule, today);
        self.changed(cx);
        self.show_due(id, window, cx);
        // What was passed on is saved, or not: what is stored rules the field again.
        if let Some(task) = self.task(id)
            && let Some(detail) = self.detail.as_ref().filter(|detail| detail.id == id)
        {
            let props = self.repeat_props(task);
            detail
                .repeat
                .update(cx, |field, cx| field.saved(props, window, cx));
        }
        cx.notify();
    }

    fn save_title(&mut self, id: TaskId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(detail) = self.detail.as_ref().filter(|detail| detail.id == id) else {
            return;
        };
        let field = detail.title.clone();
        let typed = one_line(&field.read(cx).value());
        self.save(id, TaskChange::Title(typed), cx);
        // With the window left the field is still being written in, and stays as it is.
        if window.is_window_active()
            && let Some(stored) = self.task(id).map(|task| task.title.clone())
        {
            show(&field, stored, window, cx);
        }
    }

    fn save_note(&mut self, id: TaskId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(detail) = self.detail.as_ref().filter(|detail| detail.id == id) else {
            return;
        };
        let field = detail.note.clone();
        let typed = field.read(cx).value().to_string();
        self.save(id, TaskChange::Note(typed), cx);
        if window.is_window_active()
            && let Some(stored) = self.task(id).map(|task| task.note.clone())
        {
            show(&field, stored, window, cx);
        }
    }

    fn save_date(
        &mut self,
        id: TaskId,
        date: Option<Date>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(task) = self.task(id) else { return };
        let time = task.due.and_then(|due| due.time);
        let due = date.map(|date| Due { date, time });
        self.save(id, TaskChange::Due(due), cx);
        self.show_due(id, window, cx);
    }

    fn save_time(
        &mut self,
        id: TaskId,
        time: Option<Time>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(due) = self.task(id).and_then(|task| task.due) else {
            return;
        };
        let due = Due { time, ..due };
        self.save(id, TaskChange::Due(Some(due)), cx);
        self.show_due(id, window, cx);
    }

    /// The two fields show what is stored, also when a change could not be saved.
    fn show_due(&mut self, id: TaskId, window: &mut Window, cx: &mut Context<Self>) {
        let due = self.task(id).and_then(|task| task.due);
        let Some(detail) = self.detail.as_ref().filter(|detail| detail.id == id) else {
            return;
        };
        let settings = detail.settings;
        detail.date.update(cx, |field, cx| {
            field.set(settings, due.map(|due| due.date), window, cx)
        });
        detail.time.update(cx, |field, cx| {
            let time = due.and_then(|due| due.time);
            field.set(settings.language, time, due.is_some(), window, cx)
        });
    }

    /// Closes the detail and gives the focus back to the row of its task.
    pub(crate) fn close_detail(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.flush_detail(window, cx);
        let Some(detail) = self.detail.take() else {
            return;
        };
        self.focus_row(Some(detail.id), window, cx);
        // What was saved on closing may have taken the task out of the list.
        self.follow_rows(window, cx);
        cx.notify();
    }

    /// Esc closes the panel over the list, or else the detail.
    pub(crate) fn escape_tasks(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key != "escape" || event.keystroke.modifiers.modified() {
            return;
        }
        if self.escape_panel(window, cx) {
            cx.stop_propagation();
            return;
        }
        let Some(detail) = &self.detail else { return };
        cx.stop_propagation();
        if detail.confirming {
            self.cancel_delete(window, cx);
        } else {
            self.close_detail(window, cx);
        }
    }

    fn ask_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(detail) = &mut self.detail {
            detail.confirming = true;
            // On the answer that loses nothing.
            detail.cancel.focus(window, cx);
            cx.notify();
        }
    }

    fn cancel_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(detail) = &mut self.detail {
            detail.confirming = false;
            detail.delete.focus(window, cx);
            cx.notify();
        }
    }

    fn confirm_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.detail_id() else { return };
        // The rows on screen, to find the one that takes its place.
        let rows: Vec<TaskId> = self.shown_rows().into_iter().map(|(_, id)| id).collect();
        let place = rows.iter().position(|&other| other == id);
        let next = place.and_then(|place| {
            rows.get(place + 1)
                .or_else(|| place.checked_sub(1).and_then(|before| rows.get(before)))
                .copied()
        });
        let deleted = self.session.delete_task(&id);
        self.changed(cx);
        cx.notify();
        if deleted {
            self.detail = None;
            self.focus_row(next, window, cx);
        } else {
            self.cancel_delete(window, cx);
        }
    }

    /// `None` with no detail to show.
    pub(crate) fn detail_panel(
        &mut self,
        beside: bool,
        arrived: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let detail = self.detail.as_ref()?;
        let task = self.task(detail.id)?.clone();
        let l = self.session.language();
        let p = theme::palette(cx);
        let id = task.id;
        let app = cx.weak_entity();

        let header = div()
            .flex_none()
            .h(px(HEADER_HEIGHT))
            .h_flex()
            .items_center()
            .justify_between()
            .pl(px(if beside { PANEL_PAD } else { CONTROL_GAP }))
            .pr(px(INLINE_GAP))
            .border_b_1()
            .border_color(color(p.rule))
            .child(if beside {
                label_text(p)
                    .child(self.view_name(self.list()))
                    .into_any_element()
            } else {
                let app = app.clone();
                Chip::new(
                    "detail-back",
                    text::back_to(l, &self.view_name(self.list())),
                )
                .look(ChipLook::Plain)
                .icon(IconName::ChevronLeft)
                .on_press(move |window, cx| {
                    app.update(cx, |this, cx| this.close_detail(window, cx))
                        .ok();
                })
                .into_any_element()
            })
            .child({
                let app = app.clone();
                IconButton::new("detail-close", text::close_detail(l), IconName::Close).on_press(
                    move |window, cx| {
                        app.update(cx, |this, cx| this.close_detail(window, cx))
                            .ok();
                    },
                )
            });

        let title_focused = detail.title.focus_handle(cx).is_focused(window);
        let note_focused = detail.note.focus_handle(cx).is_focused(window);
        let completed = {
            let app = app.clone();
            CheckBox::new(
                "detail-completed",
                text::completed_box(l),
                task.completed_at.is_some(),
            )
            .of(id)
            .on_press(move |window, cx| {
                app.update(cx, |this, cx| this.toggle_task(id, window, cx))
                    .ok();
            })
        };
        let title_row = div()
            .flex_none()
            .h_flex()
            .items_start()
            .gap(px(CONTROL_GAP))
            .child(div().flex_none().mt(px(ITEM_GAP)).child(completed))
            .child(
                text_box("detail-title", title_focused, false, p)
                    .test_support()
                    .flex_1()
                    .relative()
                    .child(redraw_on_new_width(detail.title_width.clone()))
                    .child(
                        Textarea::new(&detail.title)
                            .aria_label(text::title_label(l))
                            .appearance(false)
                            .text_size(px(TEXT_DETAIL_TITLE))
                            .line_height(relative(1.3))
                            .font_bold(),
                    ),
            );

        let toggle = |toggle_id: &'static str,
                      name: &'static str,
                      glyph: Glyph,
                      on: bool,
                      change: fn(bool) -> TaskChange| {
            let app = app.clone();
            Toggle::new(toggle_id, name, glyph, on).on_press(move |_, cx| {
                app.update(cx, |this, cx| this.save(id, change(!on), cx))
                    .ok();
            })
        };
        let marks = div()
            .flex_none()
            .h_flex()
            .child(toggle(
                "detail-urgent",
                text::urgent(l),
                Glyph::Bolt,
                task.urgent,
                TaskChange::Urgent,
            ))
            // Both borders in the same place.
            .child(div().flex_1().min_w_0().h_flex().ml(px(-1.)).child(toggle(
                "detail-important",
                text::important(l),
                Glyph::Flag,
                task.important,
                TaskChange::Important,
            )));

        let body = div()
            .v_flex()
            .gap(px(BLOCK_GAP))
            .px(px(PANEL_PAD))
            .py(px(BLOCK_GAP))
            .child(title_row)
            .child(self.steps_section(detail, &task, window, cx))
            .child(labelled(
                text::group_label(l),
                p,
                self.place_field(&task, cx),
            ))
            .child(labelled(
                text::date_label(l),
                p,
                detail.date.clone().into_any_element(),
            ))
            .child(labelled(
                text::time_label(l),
                p,
                detail.time.clone().into_any_element(),
            ))
            .child(labelled(
                text::repeat_label(l),
                p,
                detail.repeat.clone().into_any_element(),
            ))
            .child(marks)
            .child(labelled(
                text::note_label(l),
                p,
                text_box("detail-note", note_focused, true, p)
                    .test_support()
                    .relative()
                    .child(redraw_on_new_width(detail.note_width.clone()))
                    .capture_action(|_: &IndentInline, window, cx| {
                        // Tab leaves the note instead of indenting it.
                        cx.stop_propagation();
                        window.focus_next(cx);
                    })
                    .capture_action(|_: &OutdentInline, window, cx| {
                        cx.stop_propagation();
                        window.focus_prev(cx);
                    })
                    .child(
                        Textarea::new(&detail.note)
                            .aria_label(text::note_label(l))
                            .appearance(false)
                            .text_size(px(TEXT)),
                    )
                    .into_any_element(),
            ));

        let footer = if detail.confirming {
            // A completed one keeps its rule; deleting it leaves the next one as it is.
            let stops = task.recurrence.is_some() && task.completed_at.is_none();
            self.delete_question(detail, task.subtasks.len(), stops, l, p, cx)
                .into_any_element()
        } else {
            let app = app.clone();
            div()
                .flex_none()
                .h_flex()
                .px(px(ITEM_GAP))
                .py(px(INLINE_GAP))
                .border_t_1()
                .border_color(color(p.rule))
                .child(
                    Chip::new("detail-delete", text::delete_task(l))
                        .look(ChipLook::Plain)
                        .glyph(Glyph::Trash)
                        .focus(detail.delete.clone())
                        .on_press(move |window, cx| {
                            app.update(cx, |this, cx| this.ask_delete(window, cx)).ok();
                        }),
                )
                .into_any_element()
        };

        let scroll = detail.scroll.clone();
        Some(
            transitions::arrive(div(), arrived, transitions::SHIFT_PANEL, 0.)
                .id("detail")
                .test_support()
                .role(Role::Group)
                .aria_label(text::task_detail(l))
                .track_focus(&detail.focus)
                .v_flex()
                .h_full()
                .min_h_0()
                .bg(color(p.sheet))
                .map(|this| {
                    if beside {
                        this.flex_none()
                            .w(px(DETAIL_WIDTH))
                            .border_l_1()
                            .border_color(color(p.rule))
                    } else {
                        this.w_full()
                    }
                })
                .child(header)
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .relative()
                        .child(self.marks.measure(Mark::DetailView))
                        .child(
                            div()
                                .id("detail-scroll")
                                .test_support()
                                .size_full()
                                .overflow_y_scroll()
                                .track_scroll(&scroll)
                                .child(body),
                        )
                        .child(
                            div().absolute().inset_0().child(
                                Scrollbar::new(&scroll)
                                    .id("detail-bar")
                                    .axis(ScrollbarAxis::Vertical)
                                    .viewport_from_layout(),
                            ),
                        ),
                )
                .child(footer)
                .into_any_element(),
        )
    }

    /// Where the task is, and the list to move it when it hangs from this field.
    fn place_field(&self, task: &Task, cx: &mut Context<Self>) -> AnyElement {
        let l = self.session.language();
        let id = task.id;
        let (name, icon) = match task.group {
            Some(group) => {
                let nested = self
                    .session
                    .group(group)
                    .is_some_and(|group| group.parent.is_some());
                let icon = if nested { SUBGROUP_ICON } else { GROUP_ICON };
                (self.group_path(group), icon)
            }
            None => (text::list_title(l, TaskList::Inbox).to_string(), INBOX_ICON),
        };
        let open =
            self.picker.open.as_ref().is_some_and(|picker| {
                picker.from == move_picker::From::Detail && picker.task == id
            });
        let app = cx.weak_entity();
        let field = PlaceField {
            id: "detail-group",
            disabled: false,
            said: format!("{}: {name}", text::group_label(l)).into(),
            name: name.into(),
            icon: Some(Icon::default().data(icon)),
            glyph: None,
            open,
            focus: self.picker.field.clone(),
            on_press: Rc::new(move |window, cx| {
                app.update(cx, |this, cx| {
                    if this.picker.open.is_some() {
                        this.close_picker(cx);
                    } else {
                        this.open_picker(id, move_picker::From::Detail, window, cx);
                    }
                })
                .ok();
            }),
        };
        let bounds = self.picker.field_bounds.clone();
        let trigger = div().relative().child(field).child(
            canvas(move |drawn, _, _| bounds.set(drawn), |_, (), _, _| {})
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
        );
        Popup::new("detail-group-popup", trigger)
            .anchor(Anchor::TopRight)
            .offset(px(HAIR_GAP))
            .w_full()
            .when_some(
                open.then(|| self.picker_popup(cx)).flatten(),
                |this, popup| this.content(popup),
            )
            .into_any_element()
    }

    fn delete_question(
        &self,
        detail: &TaskDetail,
        steps: usize,
        stops: bool,
        l: Language,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let app = cx.weak_entity();
        let cancel = app.clone();
        div()
            .id("detail-confirm")
            .test_support()
            .role(Role::AlertDialog)
            .aria_label(if stops {
                format!(
                    "{} {}",
                    text::delete_question(l, steps),
                    text::repeat_stops(l)
                )
            } else {
                text::delete_question(l, steps)
            })
            .flex_none()
            .h_flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(ITEM_GAP))
            .px(px(PANEL_PAD))
            .py(px(ITEM_GAP))
            .bg(color(p.paper))
            .border_t_1()
            .border_color(color(p.ink))
            .child(
                div()
                    .v_flex()
                    .text_size(px(TEXT))
                    .child(div().font_bold().child(text::delete_question(l, steps)))
                    .when(stops, |this| {
                        this.child(
                            div()
                                .id("detail-stops")
                                .test_support()
                                .role(Role::Label)
                                .aria_label(text::repeat_stops(l))
                                .child(text::repeat_stops(l)),
                        )
                    }),
            )
            .child(
                div()
                    .h_flex()
                    .gap(px(CONTROL_GAP))
                    .child(
                        Chip::new("delete-cancel", text::cancel(l))
                            .focus(detail.cancel.clone())
                            .on_press(move |window, cx| {
                                cancel
                                    .update(cx, |this, cx| this.cancel_delete(window, cx))
                                    .ok();
                            }),
                    )
                    .child(
                        Chip::new("delete-confirm", text::delete(l))
                            .look(ChipLook::Filled)
                            .on_press(move |window, cx| {
                                app.update(cx, |this, cx| this.confirm_delete(window, cx))
                                    .ok();
                            }),
                    ),
            )
    }
}

/// The box around a text of several lines, with an edge while it has the focus and, for the
/// ones that are `framed`, also without it.
fn text_box(id: &'static str, focused: bool, framed: bool, p: Palette) -> Stateful<Div> {
    div().id(id).min_w_0().map(|this| {
        if focused {
            this.border_2().border_color(color(p.ink))
        } else if framed {
            this.border_1().p(px(1.)).border_color(color(p.ink))
        } else {
            this.p(px(2.))
        }
    })
}

/// Asks for one more frame when the box around a text of several lines has a new width, also
/// the first one. The library counts the lines that fit while it paints, after the height is
/// already set, and what it asks to redraw from there is dropped: without this the text stays
/// at the height of the frame before, with lines cut off, until something else redraws.
pub(crate) fn redraw_on_new_width(drawn: Rc<Cell<Pixels>>) -> impl IntoElement {
    canvas(
        move |bounds, window, _| {
            if drawn.replace(bounds.size.width) != bounds.size.width {
                window.on_next_frame(|window, _| window.refresh());
            }
        },
        |_, (), _, _| {},
    )
    .absolute()
    .size_full()
}

fn labelled(label: &'static str, p: Palette, field: AnyElement) -> Div {
    div()
        .flex_none()
        .v_flex()
        .gap(px(LABEL_GAP))
        .child(label_text(p).child(label))
        .child(field)
}

fn show(field: &Entity<TextareaState>, text: String, window: &mut Window, cx: &mut App) {
    field.update(cx, |input, cx| {
        // Writing the same again would move the cursor.
        if input.value().as_ref() != text {
            input.set_value(text, window, cx);
        }
    });
}

/// A title is one line: what was pasted or typed with breaks is joined.
pub(crate) fn one_line(text: &str) -> String {
    text.split(['\n', '\r', '\t'])
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
impl AppView {
    /// What the title field of the detail has.
    pub(crate) fn detail_title(&self, cx: &App) -> Option<String> {
        let detail = self.detail.as_ref()?;
        Some(detail.title.read(cx).value().to_string())
    }

    /// What the box of the number of the rule has written.
    pub(crate) fn detail_repeat_number(&self, cx: &App) -> Option<String> {
        let detail = self.detail.as_ref()?;
        Some(detail.repeat.read(cx).typed_number(cx))
    }
}
