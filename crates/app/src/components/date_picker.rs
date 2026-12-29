// SPDX-License-Identifier: GPL-3.0-or-later

//! The application's own picker: a field for the date that says what it understood, with a
//! calendar that opens from a button and is moved with the keyboard, and a field for the time.
//!
//! Both fields keep what is typed until Enter or leaving the field confirms it. They call back
//! only with a value that differs from the one they had, and after their own update has ended,
//! so the callback may set them again.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::base::Popup;
use gpui_kit::component::{
    IconName, StyledExt as _,
    input::{Escape, Input, InputEvent, InputState},
};
use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, App, Bounds, Context, Div, ElementId, Entity, FocusHandle, Focusable as _,
    KeyDownEvent, MouseDownEvent, Pixels, Role, SharedString, Stateful, Subscription,
    TestSupportExt as _, Window, canvas, div, px,
};
use jiff::ToSpan as _;

use open_productivity_core::dates::{Date, Time, parse_date, parse_time};
use open_productivity_core::{Language, Weekday};

use crate::components::controls::chip::Chip;
use crate::components::controls::day_cell::DayCell;
use crate::components::controls::icon_button::IconButton;
use crate::components::parts::title;
use crate::design::scale::*;
use crate::design::theme::{self, Palette, color};
use crate::design::transitions::{self, Transition};
use crate::text;

type OnChange<T> = Rc<dyn Fn(Option<T>, &mut Window, &mut App)>;

/// What a date field needs to know besides its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateSettings {
    pub today: Date,
    pub first_weekday: Weekday,
    pub language: Language,
}

/// The text of a field and the value it last had.
struct Typed<T> {
    input: Entity<InputState>,
    value: Option<T>,
    on_change: OnChange<T>,
}

impl<T: Copy + PartialEq + 'static> Typed<T> {
    fn text(&self, cx: &App) -> SharedString {
        self.input.read(cx).value()
    }

    fn show(&self, text: String, window: &mut Window, cx: &mut App) {
        self.input
            .update(cx, |input, cx| input.set_value(text, window, cx));
    }

    /// Takes `value` as the new one, written as `text`.
    fn confirm(&mut self, value: Option<T>, text: String, window: &mut Window, cx: &mut App) {
        self.show(text, window, cx);
        if self.value == value {
            return;
        }
        self.value = value;
        let on_change = self.on_change.clone();
        window.defer(cx, move |window, cx| on_change(value, window, cx));
    }

    fn focused(&self, window: &Window, cx: &App) -> bool {
        self.input.focus_handle(cx).is_focused(window)
    }
}

fn input(
    placeholder: &'static str,
    text: String,
    window: &mut Window,
    cx: &mut App,
) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(placeholder)
            .default_value(text)
    })
}

/// The box around the text of a field, with a thicker edge while it has the focus.
pub(crate) fn field_box(
    id: &'static str,
    focused: bool,
    enabled: bool,
    p: Palette,
) -> Stateful<Div> {
    div()
        .id(id)
        .h_flex()
        .items_center()
        .h(px(FIELD_HEIGHT))
        .min_w_0()
        .bg(color(p.sheet))
        .text_size(px(TEXT))
        .map(|this| {
            // The border takes its width from the padding, so the text does not move.
            if focused {
                this.border_2().px(px(ROW_PAD - 2.))
            } else {
                this.border_1().px(px(ROW_PAD - 1.))
            }
        })
        .border_color(color(if enabled { p.ink } else { p.rule }))
}

/// The line under a field: what it understood, or that it did not.
pub(crate) fn under_field(
    id: &'static str,
    said: String,
    understood: bool,
    p: Palette,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Label)
        .aria_label(said.clone())
        .text_size(px(TEXT_SECONDARY))
        .text_color(color(if understood { p.ink_soft } else { p.error }))
        .child(said)
}

// ---------------------------------------------------------------------------------------
// Date

pub struct DateField {
    typed: Typed<Date>,
    settings: DateSettings,
    /// The day the keyboard is on while the calendar is open; its month is the one shown.
    cursor: Option<Date>,
    button: FocusHandle,
    /// Where the button was drawn: pressing it must not count as pressing outside.
    button_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// On the day of the cursor.
    day: FocusHandle,
    /// Only the calendar, opened by somebody else's button to choose a date once: no field,
    /// no "No date", and it keeps no value.
    bare: bool,
    calendar: FocusHandle,
    /// The calendar coming in.
    motion: Transition,
    _subscriptions: [Subscription; 2],
}

impl DateField {
    pub fn new(
        settings: DateSettings,
        value: Option<Date>,
        on_change: impl Fn(Option<Date>, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = input(
            text::no_date(settings.language),
            written_date(value),
            window,
            cx,
        );
        let typing = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => this.commit(window, cx),
            // Leaving the window is not leaving the field: what is half written stays.
            InputEvent::Blur if window.is_window_active() => this.commit(window, cx),
            InputEvent::Blur => {}
            InputEvent::Change | InputEvent::Focus => cx.notify(),
        });
        let calendar = cx.focus_handle();
        // Tab or a click took the focus somewhere else: it stays there.
        let left = cx.on_focus_out(&calendar, window, |this, _, window, cx| {
            // Also said when the window is left, with everything still in use.
            if window.is_window_active() && !this.pressing_button(window) {
                this.close(cx);
            }
        });
        Self {
            typed: Typed {
                input,
                value,
                on_change: Rc::new(on_change),
            },
            settings,
            cursor: None,
            button: cx.focus_handle().tab_stop(true),
            button_bounds: Rc::default(),
            day: cx.focus_handle(),
            bare: false,
            calendar,
            motion: Transition::default(),
            _subscriptions: [typing, left],
        }
    }

    /// The calendar alone, for the button that has `button` as its focus and reports where it
    /// is drawn in `button_bounds`. It calls back with each date chosen.
    pub fn for_button(
        settings: DateSettings,
        button: FocusHandle,
        button_bounds: Rc<Cell<Bounds<Pixels>>>,
        on_pick: impl Fn(Date, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let on_change = move |date: Option<Date>, window: &mut Window, cx: &mut App| {
            if let Some(date) = date {
                on_pick(date, window, cx);
            }
        };
        let mut field = Self::new(settings, None, on_change, window, cx);
        field.bare = true;
        field.button = button;
        field.button_bounds = button_bounds;
        field
    }

    pub fn is_open(&self) -> bool {
        self.cursor.is_some()
    }

    pub fn open_calendar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cursor = Some(self.settings.today);
        self.day.focus(window, cx);
        cx.notify();
    }

    pub fn value(&self) -> Option<Date> {
        self.typed.value
    }

    /// Takes what is stored. What is being typed stays unless the value or the language
    /// changed.
    pub fn set(
        &mut self,
        settings: DateSettings,
        value: Option<Date>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let language_changed = self.settings.language != settings.language;
        if language_changed {
            self.typed.input.update(cx, |input, cx| {
                input.set_placeholder(text::no_date(settings.language), window, cx)
            });
        }
        if language_changed || self.typed.value != value {
            self.typed.value = value;
            self.typed.show(written_date(value), window, cx);
        }
        self.settings = settings;
        cx.notify();
    }

    /// Confirms what is typed, if it is understood.
    pub fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.typed.text(cx);
        let value = if typed.trim().is_empty() {
            None
        } else {
            match self.read(&typed) {
                Some(date) => Some(date),
                None => return cx.notify(),
            }
        };
        self.confirm(value, window, cx);
    }

    fn read(&self, typed: &str) -> Option<Date> {
        parse_date(typed, self.settings.today, self.settings.language)
    }

    fn confirm(&mut self, value: Option<Date>, window: &mut Window, cx: &mut Context<Self>) {
        self.typed.confirm(value, written_date(value), window, cx);
        cx.notify();
    }

    /// Puts the text back to the value. With nothing to put back, Esc is for whoever holds
    /// the field.
    fn revert(&mut self, _: &Escape, window: &mut Window, cx: &mut Context<Self>) {
        let written = written_date(self.typed.value);
        if self.typed.text(cx) == written {
            cx.propagate();
            return;
        }
        self.typed.show(written, window, cx);
        cx.notify();
    }

    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit(window, cx);
        self.cursor = Some(self.typed.value.unwrap_or(self.settings.today));
        self.day.focus(window, cx);
        cx.notify();
    }

    /// The pointer is pressing the button that opens and closes the calendar: that press
    /// takes the focus and must not count as leaving, or the calendar would open again.
    fn pressing_button(&self, window: &Window) -> bool {
        !window.last_input_was_keyboard()
            && self.button_bounds.get().contains(&window.mouse_position())
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if self.cursor.take().is_some() {
            self.motion = Transition::default();
            cx.notify();
        }
    }

    /// Closes the calendar from inside it: the focus goes back to its button.
    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close(cx);
        self.button.focus(window, cx);
    }

    fn pick(&mut self, value: Option<Date>, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm(value, window, cx);
        self.dismiss(window, cx);
        if self.bare {
            // The next choice is one too, also of the same date.
            self.typed.value = None;
        }
    }

    fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.cursor.is_some() {
            self.dismiss(window, cx);
        } else {
            self.open(window, cx);
        }
    }

    fn move_months(&mut self, months: i32, cx: &mut Context<Self>) {
        if let Some(cursor) = self.cursor
            && let Ok(moved) = cursor.checked_add(months.months())
        {
            self.cursor = Some(moved);
            cx.notify();
        }
    }

    fn key_in_grid(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(cursor) = self.cursor else {
            return;
        };
        if event.keystroke.modifiers.modified() {
            return;
        }
        let into_week = days_into_week(cursor, self.settings.first_weekday);
        let moved = match event.keystroke.key.as_str() {
            "left" => cursor.checked_add((-1).days()),
            "right" => cursor.checked_add(1.days()),
            "up" => cursor.checked_add((-7).days()),
            "down" => cursor.checked_add(7.days()),
            "home" => cursor.checked_add((-into_week).days()),
            "end" => cursor.checked_add((6 - into_week).days()),
            "pageup" => cursor.checked_add((-1).months()),
            "pagedown" => cursor.checked_add(1.months()),
            _ => return,
        };
        cx.stop_propagation();
        if let Ok(moved) = moved {
            self.cursor = Some(moved);
            self.day.focus(window, cx);
            cx.notify();
        }
    }

    fn calendar(&self, cursor: Date, cx: &mut Context<Self>) -> impl IntoElement {
        let arrived = self.motion.value();
        let p = theme::palette(cx);
        let l = self.settings.language;
        let month = text::month_title(l, cursor);
        let view = cx.entity();

        let arrow = |id: &'static str, name: &'static str, icon, months: i32| {
            let view = view.clone();
            IconButton::new(id, name, icon)
                .on_press(move |_, cx| view.update(cx, |this, cx| this.move_months(months, cx)))
        };
        let header = div()
            .h_flex()
            .items_center()
            .justify_between()
            .child(arrow(
                "calendar-previous",
                text::previous_month(l),
                IconName::ChevronLeft,
                -1,
            ))
            .child(
                title(TEXT)
                    .id("calendar-month")
                    .test_support()
                    .role(Role::Label)
                    .aria_label(month.clone())
                    .child(month.clone()),
            )
            .child(arrow(
                "calendar-next",
                text::next_month(l),
                IconName::ChevronRight,
                1,
            ));

        let weekdays = div()
            .id("calendar-weekdays")
            .role(Role::Row)
            .h_flex()
            .gap(px(HAIR_GAP))
            .children(self.settings.first_weekday.week_from().map(|day| {
                div()
                    .id(ElementId::Name(format!("weekday-{day:?}").into()))
                    .test_support()
                    .role(Role::ColumnHeader)
                    .aria_label(text::weekday_name(l, day))
                    .flex_1()
                    .min_w_0()
                    .h(px(WEEKDAY_HEIGHT))
                    .h_flex()
                    .justify_center()
                    .text_size(px(TEXT_SECONDARY))
                    .text_color(color(p.ink_soft))
                    .child(text::weekday_short(l, day))
            }));

        let weeks = month_grid(cursor, self.settings.first_weekday);
        let mut rows = Vec::new();
        for (week, days) in weeks.into_iter().enumerate() {
            let cells = days.map(|date| self.day_cell(date, cursor, cx));
            rows.push(
                div()
                    .id(("calendar-week", week))
                    .role(Role::Row)
                    .h_flex()
                    .gap(px(HAIR_GAP))
                    .children(cells),
            );
        }
        let grid = div()
            .id("calendar-grid")
            .test_support()
            .role(Role::Grid)
            .aria_label(month)
            .v_flex()
            .gap(px(HAIR_GAP))
            .on_key_down(cx.listener(Self::key_in_grid))
            .child(weekdays)
            .children(rows);

        let shortcut = |id: &'static str, label: &'static str, value: Option<Date>| {
            let view = view.clone();
            Chip::new(id, label).on_press(move |window, cx| {
                view.update(cx, |this, cx| this.pick(value, window, cx))
            })
        };
        let today = self.settings.today;
        let shortcuts = div()
            .h_flex()
            .gap(px(INLINE_GAP))
            .pt(px(CONTROL_GAP))
            .border_t_1()
            .border_color(color(p.rule))
            .child(shortcut(
                "calendar-today",
                text::today_shortcut(l),
                Some(today),
            ))
            .when_some(today.tomorrow().ok(), |this, tomorrow| {
                this.child(shortcut(
                    "calendar-tomorrow",
                    text::tomorrow(l),
                    Some(tomorrow),
                ))
            })
            .when(!self.bare, |this| {
                this.child(shortcut("calendar-none", text::no_date(l), None))
            });

        transitions::arrive(div(), arrived, 0., -transitions::SHIFT)
            .id("calendar")
            .test_support()
            .role(Role::Dialog)
            .aria_label(text::choose_date(l))
            .track_focus(&self.calendar)
            .w(px(CALENDAR_WIDTH))
            .v_flex()
            .gap(px(CONTROL_GAP))
            .px(px(ITEM_GAP))
            .pt(px(ROW_PAD))
            .pb(px(ITEM_GAP))
            .bg(color(p.sheet))
            .border_1()
            .border_color(color(p.ink))
            .text_color(color(p.ink))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.dismiss(window, cx);
                }
            }))
            .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, _, cx| {
                if !this.button_bounds.get().contains(&event.position) {
                    this.close(cx);
                }
            }))
            .child(header)
            .child(grid)
            .child(shortcuts)
    }

    fn day_cell(&self, date: Date, cursor: Date, cx: &mut Context<Self>) -> DayCell {
        let today = date == self.settings.today;
        let chosen = self.typed.value == Some(date);
        let view = cx.entity();
        DayCell::new(
            ElementId::Name(format!("day-{date}").into()),
            text::calendar_day(self.settings.language, date, today, chosen),
            date.day().to_string(),
        )
        .today(today)
        .chosen(chosen)
        .other_month(date.month() != cursor.month())
        .focus((date == cursor).then(|| self.day.clone()))
        .on_press(move |window, cx| view.update(cx, |this, cx| this.pick(Some(date), window, cx)))
    }
}

impl Render for DateField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.cursor.is_some();
        self.motion.appear(shown, window, cx);
        if self.bare {
            return match self.cursor {
                Some(cursor) => self.calendar(cursor, cx).into_any_element(),
                None => gpui_kit::Empty.into_any_element(),
            };
        }
        let p = theme::palette(cx);
        let l = self.settings.language;
        let typed = self.typed.text(cx);
        let read = (!typed.trim().is_empty()).then(|| self.read(&typed));
        let focused = self.typed.focused(window, cx);
        let view = cx.entity();
        let bounds = self.button_bounds.clone();

        let row = div()
            .h_flex()
            .w_full()
            .child(
                field_box("date-box", focused, true, p)
                    .test_support()
                    .flex_1()
                    .on_action(cx.listener(Self::revert))
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&self.typed.input)
                                .id("date-input")
                                .aria_label(text::date_label(l))
                                .appearance(false)
                                .text_size(px(TEXT)),
                        ),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex_none()
                    // Both borders in the same place.
                    .ml(px(-1.))
                    .child(
                        IconButton::new(
                            "date-calendar",
                            text::open_calendar(l),
                            IconName::Calendar,
                        )
                        .size(FIELD_HEIGHT)
                        .framed()
                        .expanded(self.cursor.is_some())
                        .focus(self.button.clone())
                        .on_press(move |window, cx| {
                            view.update(cx, |this, cx| this.toggle(window, cx))
                        }),
                    )
                    .child(
                        canvas(move |drawn, _, _| bounds.set(drawn), |_, (), _, _| {})
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full(),
                    ),
            );

        let calendar = self.cursor.map(|cursor| self.calendar(cursor, cx));
        let popup = Popup::new("date-popup", row)
            .anchor(Anchor::TopLeft)
            .offset(px(HAIR_GAP))
            .w_full()
            .when_some(calendar, |this, calendar| this.content(calendar));

        div()
            .v_flex()
            .w_full()
            .gap(px(LABEL_GAP))
            .child(popup)
            .when_some(read, |this, read| {
                let understood = read.is_some();
                let said = read.map_or_else(
                    || text::date_not_understood(l).to_string(),
                    |date| text::date_long(l, date),
                );
                this.child(under_field("date-read", said, understood, p).test_support())
            })
            .into_any_element()
    }
}

/// Whether Tab stops at the field. The library's keeps being a stop while disabled, where
/// nothing would show that the focus is on it.
fn stop_at(input: &Entity<InputState>, enabled: bool, cx: &App) {
    // The setting is kept by the handle's id, not only by this copy.
    let _ = input.focus_handle(cx).tab_stop(enabled);
}

/// The value as the field writes it.
fn written_date(value: Option<Date>) -> String {
    value.map_or_else(String::new, |date| date.to_string())
}

/// How many days `date` is after the start of its week.
fn days_into_week(date: Date, first: Weekday) -> i32 {
    let day = date.weekday().to_monday_zero_offset() as usize;
    let first = Weekday::ALL.iter().position(|d| *d == first).unwrap_or(0);
    ((day + 7 - first) % 7) as i32
}

/// The weeks, four to six, that hold the month of `date`, with the days of the months around
/// it that complete them.
fn month_grid(date: Date, first: Weekday) -> Vec<[Date; 7]> {
    let start = date.first_of_month();
    let lead = days_into_week(start, first);
    let weeks = (lead + i32::from(date.days_in_month()) + 6) / 7;
    (0..weeks)
        .map(|week| {
            // Only past the first and last dates there are, where a day is repeated.
            std::array::from_fn(|day| {
                let offset = week * 7 + day as i32 - lead;
                start.saturating_add(offset.days())
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------------------
// Time

pub struct TimeField {
    typed: Typed<Time>,
    language: Language,
    /// A time only goes with a date.
    enabled: bool,
    _subscription: Subscription,
}

impl TimeField {
    pub fn new(
        language: Language,
        value: Option<Time>,
        enabled: bool,
        on_change: impl Fn(Option<Time>, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let value = value.filter(|_| enabled);
        let input = input(
            text::no_time(language),
            written_time(language, value),
            window,
            cx,
        );
        let subscription =
            cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => this.commit(window, cx),
                InputEvent::Blur if window.is_window_active() => this.commit(window, cx),
                InputEvent::Blur => {}
                InputEvent::Change | InputEvent::Focus => cx.notify(),
            });
        stop_at(&input, enabled, cx);
        Self {
            typed: Typed {
                input,
                value,
                on_change: Rc::new(on_change),
            },
            language,
            enabled,
            _subscription: subscription,
        }
    }

    pub fn value(&self) -> Option<Time> {
        self.typed.value
    }

    /// Takes what is stored. Disabled, it has no time.
    pub fn set(
        &mut self,
        language: Language,
        value: Option<Time>,
        enabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let value = value.filter(|_| enabled);
        let language_changed = self.language != language;
        if language_changed {
            self.typed.input.update(cx, |input, cx| {
                input.set_placeholder(text::no_time(language), window, cx)
            });
        }
        if language_changed || self.typed.value != value || !enabled {
            self.typed.value = value;
            self.typed.show(written_time(language, value), window, cx);
        }
        self.language = language;
        self.enabled = enabled;
        stop_at(&self.typed.input, enabled, cx);
        cx.notify();
    }

    /// Confirms what is typed, if it is understood.
    pub fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.enabled {
            return;
        }
        let typed = self.typed.text(cx);
        let value = if typed.trim().is_empty() {
            None
        } else {
            match parse_time(&typed, self.language) {
                Some(time) => Some(time),
                None => return cx.notify(),
            }
        };
        let written = written_time(self.language, value);
        self.typed.confirm(value, written, window, cx);
        cx.notify();
    }

    fn revert(&mut self, _: &Escape, window: &mut Window, cx: &mut Context<Self>) {
        let written = written_time(self.language, self.typed.value);
        if self.typed.text(cx) == written {
            cx.propagate();
            return;
        }
        self.typed.show(written, window, cx);
        cx.notify();
    }
}

impl Render for TimeField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette(cx);
        let l = self.language;
        let typed = self.typed.text(cx);
        let wrong = !typed.trim().is_empty() && parse_time(&typed, l).is_none();
        let focused = self.enabled && self.typed.focused(window, cx);

        div()
            .v_flex()
            .items_start()
            .gap(px(LABEL_GAP))
            .child(
                field_box("time-box", focused, self.enabled, p)
                    .test_support()
                    .w(px(TIME_WIDTH))
                    .on_action(cx.listener(Self::revert))
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&self.typed.input)
                                .id("time-input")
                                .aria_label(text::time_label(l))
                                .appearance(false)
                                .text_size(px(TEXT))
                                .disabled(!self.enabled),
                        ),
                    ),
            )
            .when(wrong, |this| {
                let said = text::time_not_understood(l).to_string();
                this.child(under_field("time-read", said, false, p).test_support())
            })
    }
}

fn written_time(language: Language, value: Option<Time>) -> String {
    value.map_or_else(String::new, |time| text::time_of_day(language, time))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn the_grid_has_the_whole_month_from_the_first_day_of_the_week() {
        // February 2027 starts on a Monday and has four weeks exactly.
        let grid = month_grid(date(2027, 2, 14), Weekday::Monday);
        assert_eq!(grid.len(), 4);
        assert_eq!(
            (grid[0][0], grid[3][6]),
            (date(2027, 2, 1), date(2027, 2, 28))
        );
        // August 2026 starts on a Saturday: six weeks.
        let grid = month_grid(date(2026, 8, 1), Weekday::Monday);
        assert_eq!(grid.len(), 6);
        assert_eq!(
            (grid[0][0], grid[5][6]),
            (date(2026, 7, 27), date(2026, 9, 6))
        );
        for first in Weekday::ALL {
            let grid = month_grid(date(2026, 12, 26), first);
            assert!(grid.len() <= 6);
            assert_eq!(days_into_week(grid[0][0], first), 0);
            assert!(grid[0].contains(&date(2026, 12, 1)));
            assert!(grid[grid.len() - 1].contains(&date(2026, 12, 31)));
        }
    }
}
