// SPDX-License-Identifier: GPL-3.0-or-later

//! The field "Repeat" of the detail of a task: what it says of the rule, the menu with the
//! usual ones, and under it, when the rule is not a usual one or was asked for, the options of
//! "Customize". Every change is passed on at once to whoever saves it; the number is the one
//! thing that waits, for Enter or for leaving it.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::base::Popup;
use gpui_kit::component::{
    IconName, StyledExt as _,
    input::{Escape, Input, InputEvent, InputState, MoveDown, MoveUp},
};
use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, AnyElement, App, Bounds, Context, ElementId, Entity, FocusHandle, Focusable as _,
    KeyDownEvent, MouseDownEvent, Pixels, Role, ScrollHandle, SharedString, Subscription,
    TestSupportExt as _, Window, canvas, div, point, px,
};

use open_productivity_core::dates::Date;
use open_productivity_core::recurrence::{self, MAX_INTERVAL};
use open_productivity_core::{Every, Recurrence, Weekday};

use crate::components::controls::OnPress;
use crate::components::controls::choice::{ChoiceItem, choice_group};
use crate::components::controls::glyph::Glyph;
use crate::components::controls::icon_button::IconButton;
use crate::components::controls::menu::MenuItem;
use crate::components::controls::segmented::{Segment, segmented};
use crate::components::date_picker::{DateSettings, field_box};
use crate::components::parts::label_text;
use crate::design::scale::*;
use crate::design::theme::{self, color};
use crate::design::transitions::{self, Transition};
use crate::screens::tasks::controls::place_field::PlaceField;
use crate::text::{self, Unit};

type OnChange = Rc<dyn Fn(Option<Recurrence>, &mut Window, &mut App)>;

/// What the field needs to know of the task, besides the language and the week.
#[derive(Clone, PartialEq, Eq)]
pub struct Props {
    pub settings: DateSettings,
    pub rule: Option<Recurrence>,
    pub due: Option<Date>,
    /// A completed task shows its rule and does not change it.
    pub completed: bool,
}

/// The options of the menu, in order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Choice {
    Never,
    Day,
    Week,
    Month,
    Year,
    Custom,
}

const CHOICES: [Choice; 6] = [
    Choice::Never,
    Choice::Day,
    Choice::Week,
    Choice::Month,
    Choice::Year,
    Choice::Custom,
];

pub struct RepeatField {
    props: Props,
    /// The last rule passed on, until its saving is done: the next change starts from it and
    /// not from what is stored, which may not be back yet.
    sent: Option<Option<Recurrence>>,
    open: bool,
    /// "Customize" was asked for: its options show even if the rule is a usual one.
    custom: bool,
    field: FocusHandle,
    field_bounds: Rc<Cell<Bounds<Pixels>>>,
    menu: FocusHandle,
    items: [FocusHandle; 6],
    /// The options of "Customize", to know whether the focus is in one when they fold.
    options: FocusHandle,
    number: Entity<InputState>,
    /// Where the options were drawn, to bring them into view with the keyboard.
    options_bounds: Rc<Cell<Bounds<Pixels>>>,
    scroll: ScrollHandle,
    motion: Transition,
    on_change: OnChange,
    _subscriptions: [Subscription; 5],
}

fn weekday_of(date: Date) -> Weekday {
    Weekday::ALL[date.weekday().to_monday_zero_offset() as usize]
}

fn digits(text: &str) -> Option<u16> {
    let text = text.trim();
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok().filter(|n| (1..=MAX_INTERVAL).contains(n))
}

impl Props {
    /// The date the usual options take their day from: the one of the task or, with none, today.
    fn base(&self) -> Date {
        self.due.unwrap_or(self.settings.today)
    }

    fn usual(&self, choice: Choice) -> Option<Recurrence> {
        let base = self.base();
        let every = match choice {
            Choice::Never | Choice::Custom => return None,
            Choice::Day => Every::Days,
            Choice::Week => Every::Weeks(vec![weekday_of(base)]),
            Choice::Month => Every::Months {
                day: base.day() as u8,
            },
            Choice::Year => Every::Years {
                month: base.month() as u8,
                day: base.day() as u8,
            },
        };
        Some(Recurrence {
            interval: 1,
            every,
            from: recurrence::From::Due,
        })
    }

    /// The option that is the rule, or "Customize" when it is none of them.
    fn choice(&self) -> Choice {
        let Some(rule) = &self.rule else {
            return Choice::Never;
        };
        [Choice::Day, Choice::Week, Choice::Month, Choice::Year]
            .into_iter()
            .find(|choice| self.usual(*choice).as_ref() == Some(rule))
            .unwrap_or(Choice::Custom)
    }

    /// The dates the rule gives from the one of the task, each as if the one before were
    /// completed on its day; from the day of completion, only the one that completing today
    /// would give. With each, the day the rule wanted when the month is too short for it.
    pub(super) fn upcoming(&self, rule: &Recurrence) -> Vec<(Date, Option<u8>)> {
        let Some(due) = self.due else {
            return Vec::new();
        };
        let today = self.settings.today;
        if rule.from == recurrence::From::Done {
            let next = rule.next(due, today);
            return vec![(next, rule.adjusted_day(next, today))];
        }
        let mut dates = Vec::new();
        let (mut from, mut done) = (due, today);
        for _ in 0..3 {
            let next = rule.next(from, done);
            dates.push((next, rule.adjusted_day(next, from)));
            (from, done) = (next, next);
        }
        dates
    }

    /// The rule that "Customize" starts from: each week, on the day of the date.
    fn start(&self) -> Recurrence {
        self.usual(Choice::Week).unwrap_or(Recurrence {
            interval: 1,
            every: Every::Days,
            from: recurrence::From::Due,
        })
    }

    fn summary(&self) -> String {
        match &self.rule {
            Some(rule) => {
                text::repeat_summary(self.settings.language, rule, self.settings.first_weekday)
            }
            None => text::no_repeat(self.settings.language).to_string(),
        }
    }

    /// The rule with another count.
    fn with_interval(&self, rule: &Recurrence, interval: u16) -> Recurrence {
        Recurrence {
            interval,
            ..rule.clone()
        }
    }

    /// The rule counted in another unit, on the day of the date of the task.
    fn with_unit(&self, rule: &Recurrence, unit: Unit) -> Recurrence {
        let base = self.base();
        let every = match unit {
            Unit::Day => Every::Days,
            Unit::Week => match &rule.every {
                Every::Weeks(days) => Every::Weeks(days.clone()),
                _ if rule.from == recurrence::From::Done => Every::Weeks(Vec::new()),
                _ => Every::Weeks(vec![weekday_of(base)]),
            },
            Unit::Month => Every::Months {
                day: base.day() as u8,
            },
            Unit::Year => Every::Years {
                month: base.month() as u8,
                day: base.day() as u8,
            },
        };
        Recurrence {
            every,
            ..rule.clone()
        }
    }

    /// The rule counted from another day: from the day it is completed the weeks have no days.
    fn with_from(&self, rule: &Recurrence, from: recurrence::From) -> Recurrence {
        let every = match (&rule.every, from) {
            (Every::Weeks(_), recurrence::From::Done) => Every::Weeks(Vec::new()),
            (Every::Weeks(days), recurrence::From::Due) if days.is_empty() => {
                Every::Weeks(vec![weekday_of(self.base())])
            }
            (every, _) => every.clone(),
        };
        Recurrence {
            every,
            from,
            ..rule.clone()
        }
    }

    /// The rule with the day on or off; the last one on stays.
    fn with_day(&self, rule: &Recurrence, day: Weekday) -> Option<Recurrence> {
        let Every::Weeks(days) = &rule.every else {
            return None;
        };
        let mut days = days.clone();
        if let Some(at) = days.iter().position(|d| *d == day) {
            if days.len() == 1 {
                return None;
            }
            days.remove(at);
        } else {
            days.push(day);
        }
        Some(Recurrence {
            every: Every::Weeks(days),
            ..rule.clone()
        })
    }
}

impl RepeatField {
    pub fn new(
        props: Props,
        scroll: ScrollHandle,
        on_change: impl Fn(Option<Recurrence>, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let interval = props.rule.as_ref().map_or(1, |rule| rule.interval);
        let number = cx.new(|cx| InputState::new(window, cx).default_value(interval.to_string()));
        let typed = cx.subscribe_in(&number, window, |this, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => this.commit(window, cx),
            // Also said when the window is left, where what is written is not confirmed.
            InputEvent::Blur if window.is_window_active() => this.commit(window, cx),
            InputEvent::Blur => {}
            InputEvent::Change | InputEvent::Focus => cx.notify(),
        });
        let menu = cx.focus_handle();
        let left = cx.on_focus_out(&menu, window, |this, _, window, cx| {
            // Also said when the window is left, with everything still in use.
            if window.is_window_active() && !this.pressing_field(window) {
                this.close_menu(cx);
                // Tab out of the menu comes back to the field it hangs from, as Esc does.
                if window.last_input_was_keyboard() {
                    this.field.focus(window, cx);
                }
            }
        });
        let changed = cx.observe(&number, |_, _, cx| cx.notify());
        let field = cx.focus_handle().tab_stop(true);
        let options = cx.focus_handle();
        // With the keyboard on what is below the edge, the panel scrolls to it.
        let field_seen = cx.on_focus_in(&field, window, |this, window, _| {
            this.bring_into_view(this.field_bounds.get(), window);
        });
        let options_seen = cx.on_focus_in(&options, window, |this, window, _| {
            this.bring_into_view(this.options_bounds.get(), window);
        });
        Self {
            props,
            sent: None,
            open: false,
            custom: false,
            field,
            field_bounds: Rc::default(),
            menu,
            items: std::array::from_fn(|_| cx.focus_handle()),
            options,
            number,
            options_bounds: Rc::default(),
            scroll,
            motion: Transition::default(),
            on_change: Rc::new(on_change),
            _subscriptions: [typed, left, changed, field_seen, options_seen],
        }
    }

    /// The rule the next change starts from.
    fn current(&self) -> Option<Recurrence> {
        self.sent.clone().unwrap_or_else(|| self.props.rule.clone())
    }

    /// Saving what was passed on is over, well or not: what is stored rules again.
    pub fn saved(&mut self, props: Props, window: &mut Window, cx: &mut Context<Self>) {
        self.sent = None;
        self.set(props, window, cx);
    }

    /// Takes what is stored. The options of "Customize" fold with the rule that asked for
    /// them, and the focus goes to the field if it was in one of them.
    pub fn set(&mut self, props: Props, window: &mut Window, cx: &mut Context<Self>) {
        if self.props == props {
            return;
        }
        let was_shown = self.custom_shown();
        let interval_before = self.props.rule.as_ref().map(|rule| rule.interval);
        self.props = props;
        if self.props.rule.is_none() {
            self.custom = false;
        }
        if self.props.completed {
            self.open = false;
        }
        let interval = self.props.rule.as_ref().map(|rule| rule.interval);
        let editing = self.number.focus_handle(cx).is_focused(window);
        if interval.is_some() && (interval != interval_before || !editing) {
            self.show_number(window, cx);
        }
        if was_shown && !self.custom_shown() && self.options.contains_focused(window, cx) {
            self.field.focus(window, cx);
        }
        cx.notify();
    }

    /// Scrolls the panel so that `bounds` shows, from its top if it is taller than the panel.
    fn bring_into_view(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        if !window.last_input_was_keyboard() {
            return;
        }
        let view = self.scroll.bounds();
        let by = if bounds.top() < view.top() || bounds.size.height > view.size.height {
            view.top() - bounds.top()
        } else if bounds.bottom() > view.bottom() {
            view.bottom() - bounds.bottom()
        } else {
            return;
        };
        let at = self.scroll.offset();
        self.scroll.set_offset(point(at.x, at.y + by));
        window.refresh();
    }

    fn show_number(&self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.props.rule.as_ref().map_or(1, |rule| rule.interval);
        let shown = shown.to_string();
        self.number.update(cx, |input, cx| {
            // Writing the same again would move the cursor.
            if input.value().as_ref() != shown {
                input.set_value(shown, window, cx);
            }
        });
    }

    fn custom_shown(&self) -> bool {
        !self.props.completed
            && self.props.rule.is_some()
            && (self.custom || self.props.choice() == Choice::Custom)
    }

    fn close_menu(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.open) {
            cx.notify();
        }
    }

    fn pressing_field(&self, window: &Window) -> bool {
        !window.last_input_was_keyboard()
            && self.field_bounds.get().contains(&window.mouse_position())
    }

    fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.props.completed {
            return;
        }
        if self.open {
            self.close_menu(cx);
            self.field.focus(window, cx);
        } else {
            self.open = true;
            let marked = CHOICES
                .iter()
                .position(|choice| *choice == self.props.choice())
                .unwrap_or(0);
            self.items[marked].focus(window, cx);
        }
        cx.notify();
    }

    /// Passes the rule on, after what is in progress is done: whoever saves it will set this
    /// field again.
    fn change(&mut self, rule: Option<Recurrence>, window: &mut Window, cx: &mut Context<Self>) {
        self.sent = Some(rule.clone());
        let on_change = self.on_change.clone();
        window.defer(cx, move |window, cx| on_change(rule, window, cx));
    }

    fn choose(&mut self, choice: Choice, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        // Choosing may fold or show things: nothing is left to come back to but the field.
        self.motion = Transition::default();
        self.field.focus(window, cx);
        match choice {
            Choice::Custom => {
                self.custom = true;
                if self.current().is_none() {
                    let start = self.props.start();
                    self.change(Some(start), window, cx);
                }
            }
            Choice::Never => {
                self.custom = false;
                self.change(None, window, cx);
            }
            usual => {
                self.custom = false;
                let rule = self.props.usual(usual);
                self.change(rule, window, cx);
            }
        }
        cx.notify();
    }

    fn key_in_menu(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let count = self.items.len();
        let at = self.items.iter().position(|item| item.is_focused(window));
        let next = match event.keystroke.key.as_str() {
            "down" => at.map_or(0, |at| (at + 1) % count),
            "up" => at.map_or(count - 1, |at| (at + count - 1) % count),
            "home" => 0,
            "end" => count - 1,
            "escape" => {
                cx.stop_propagation();
                self.close_menu(cx);
                self.field.focus(window, cx);
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        self.items[next].focus(window, cx);
        cx.notify();
    }

    /// Confirms the number that is written; what is not one from 1 to 999 goes back. The rule
    /// that results, if it changed, is the one passed on.
    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Recurrence> {
        let rule = self.current()?;
        if self.props.completed {
            return None;
        }
        let typed = self.number.read(cx).value();
        let changed = match digits(&typed) {
            Some(n) => {
                // Until the rule is saved, the number is what was asked for.
                let shown = n.to_string();
                if typed.as_ref() != shown {
                    self.number
                        .update(cx, |input, cx| input.set_value(shown, window, cx));
                }
                (n != rule.interval).then(|| self.props.with_interval(&rule, n))
            }
            None => {
                self.show_number(window, cx);
                None
            }
        };
        cx.notify();
        changed
    }

    /// Leaving the box or Enter.
    pub fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(rule) = self.confirm(window, cx) {
            self.change(Some(rule), window, cx);
        }
    }

    /// The rule to save now, for whoever cannot wait for the deferred one: the detail goes
    /// away, or the task is completed and its next one has to carry the number.
    pub fn take_commit(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Recurrence> {
        let rule = self.confirm(window, cx)?;
        self.sent = Some(Some(rule.clone()));
        Some(rule)
    }

    fn revert_number(&mut self, _: &Escape, window: &mut Window, cx: &mut Context<Self>) {
        let stored = self.props.rule.as_ref().map_or(1, |rule| rule.interval);
        if self.number.read(cx).value().as_ref() == stored.to_string() {
            cx.propagate();
            return;
        }
        self.show_number(window, cx);
        cx.notify();
    }

    fn set_unit(&mut self, unit: Unit, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rule) = self.current() else {
            return;
        };
        if Unit::of(&rule.every) == unit {
            return;
        }
        let rule = self.props.with_unit(&rule, unit);
        self.change(Some(rule), window, cx);
    }

    fn set_from(&mut self, from: recurrence::From, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rule) = self.current() else {
            return;
        };
        if rule.from == from {
            return;
        }
        let rule = self.props.with_from(&rule, from);
        self.change(Some(rule), window, cx);
    }

    fn toggle_day(&mut self, day: Weekday, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rule) = self.current() else {
            return;
        };
        if let Some(rule) = self.props.with_day(&rule, day) {
            self.change(Some(rule), window, cx);
        }
    }

    /// The menu, or without `open` the one that is leaving, only painted.
    fn menu(&self, open: Option<f32>, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::palette(cx);
        let l = self.props.settings.language;
        let view = cx.entity();
        let current = self.props.choice();
        let base = self.props.base();
        let item = |at: usize, choice: Choice| {
            let (id, label): (&'static str, String) = match choice {
                Choice::Never => ("repeat-never", text::no_repeat(l).to_string()),
                Choice::Day => ("repeat-day", text::repeat_every_day(l).to_string()),
                Choice::Week => ("repeat-week", text::repeat_option_week(l, weekday_of(base))),
                Choice::Month => (
                    "repeat-month",
                    text::repeat_option_month(l, base.day() as u8),
                ),
                Choice::Year => (
                    "repeat-year",
                    text::repeat_option_year(l, base.month() as u8, base.day() as u8),
                ),
                Choice::Custom => ("repeat-custom", text::repeat_other(l).to_string()),
            };
            let view = view.clone();
            let item = MenuItem::new(id, label, self.items[at].clone(), move |window, cx| {
                view.update(cx, |this, cx| this.choose(choice, window, cx))
            })
            .marked(choice == current, text::repeat_marked(l))
            // The arrows move between them, and Tab leaves the menu.
            .roving()
            .inert(open.is_none());
            if choice == Choice::Custom {
                item.ruled()
            } else {
                item
            }
        };
        let width = self.field_bounds.get().size.width;
        let menu = div()
            .w(if width > px(0.) {
                width
            } else {
                px(MENU_WIDTH)
            })
            .max_h(px(REPEAT_MENU_HEIGHT))
            .v_flex()
            .py(px(LABEL_GAP))
            .bg(color(p.sheet))
            .border_1()
            .border_color(color(p.ink))
            .overflow_hidden()
            .children(CHOICES.iter().enumerate().map(|(at, c)| item(at, *c)));
        let Some(open) = open else {
            return menu.into_any_element();
        };
        transitions::arrive(menu, open, 0., -transitions::SHIFT)
            .id("repeat-menu")
            .test_support()
            .role(Role::Menu)
            .aria_label(text::repeat_menu(l))
            .track_focus(&self.menu)
            .overflow_y_scroll()
            .on_key_down(cx.listener(Self::key_in_menu))
            .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, _, cx| {
                if !this.field_bounds.get().contains(&event.position) {
                    this.close_menu(cx);
                }
            }))
            .into_any_element()
    }

    /// The count the buttons start from: what is written if it is a number, else the stored one.
    fn counted(&self, rule: &Recurrence, cx: &App) -> u16 {
        digits(&self.number.read(cx).value()).unwrap_or(rule.interval)
    }

    /// One more or one less, from what is written, saved at once.
    fn step(&mut self, by: i32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rule) = self.current() else {
            return;
        };
        if self.props.completed {
            return;
        }
        let n = (i32::from(self.counted(&rule, cx)) + by).clamp(1, i32::from(MAX_INTERVAL)) as u16;
        let shown = n.to_string();
        self.number.update(cx, |input, cx| {
            if input.value().as_ref() != shown {
                input.set_value(shown, window, cx);
            }
        });
        if n != rule.interval {
            let rule = self.props.with_interval(&rule, n);
            self.change(Some(rule), window, cx);
        }
        cx.notify();
    }

    /// The options of "Other frequency": the count and its unit, the days, how the next date
    /// is counted and which dates come.
    fn customize(
        &self,
        rule: &Recurrence,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme::palette(cx);
        let l = self.props.settings.language;
        let view = cx.entity();
        let unit = Unit::of(&rule.every);
        let n = rule.interval;

        let units: Rc<[ElementId]> = [
            "repeat-unit-day",
            "repeat-unit-week",
            "repeat-unit-month",
            "repeat-unit-year",
        ]
        .map(ElementId::from)
        .into_iter()
        .collect();
        let unit_row = segmented("repeat-unit", text::repeat_unit_label(l), cx)
            .w_full()
            .children(Unit::ALL.into_iter().enumerate().map(|(index, this)| {
                let view = view.clone();
                let shown = text::repeat_unit(l, this, n);
                Segment::new(units[index].clone(), shown, shown, this == unit)
                    .first(index == 0)
                    .arrows(units.clone(), index)
                    .on_press(move |window, cx| {
                        view.update(cx, |field, cx| field.set_unit(this, window, cx))
                    })
            }));

        let counted = self.counted(rule, cx);
        let less_view = view.clone();
        let more_view = view.clone();
        let count = div()
            .h_flex()
            .items_start()
            // The borders of neighbours are in the same place.
            .child(
                IconButton::new("repeat-less", text::repeat_less(l), IconName::Minus)
                    .framed()
                    .size(FIELD_HEIGHT)
                    .disabled(counted <= 1)
                    .on_press(move |window, cx| {
                        less_view.update(cx, |field, cx| field.step(-1, window, cx))
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .mx(px(-1.))
                    .child(self.number_box(window, cx)),
            )
            .child(
                IconButton::new("repeat-more", text::repeat_more(l), IconName::Plus)
                    .framed()
                    .size(FIELD_HEIGHT)
                    .disabled(counted >= MAX_INTERVAL)
                    .on_press(move |window, cx| {
                        more_view.update(cx, |field, cx| field.step(1, window, cx))
                    }),
            );

        let days = match &rule.every {
            Every::Weeks(days) if rule.from == recurrence::From::Due => {
                let first = self.props.settings.first_weekday;
                let group: Vec<_> = first.week_from().into_iter().collect();
                Some(labelled(
                    text::repeat_days(l),
                    p,
                    div()
                        .id("repeat-days")
                        .test_support()
                        .role(Role::Group)
                        .aria_label(text::repeat_days(l))
                        .h_flex()
                        .border_1()
                        .border_color(color(p.ink))
                        .children(group.into_iter().enumerate().map(|(index, day)| {
                            let view = view.clone();
                            let name = text::weekday_name(l, day);
                            let id: ElementId = ("repeat-day", index).into();
                            Segment::new(id, name, text::weekday_short(l, day), days.contains(&day))
                                .first(index == 0)
                                .several()
                                .on_press(move |window, cx| {
                                    view.update(cx, |field, cx| field.toggle_day(day, window, cx))
                                })
                        }))
                        .into_any_element(),
                ))
            }
            _ => None,
        };

        let first = self.props.settings.first_weekday;
        let by_due = rule.from == recurrence::From::Due;
        let kept = self.props.with_from(rule, recurrence::From::Due);
        let counted_from_done = self.props.with_from(rule, recurrence::From::Done);
        let choose = |from: recurrence::From| -> OnPress {
            let view = view.clone();
            Rc::new(move |window, cx| view.update(cx, |field, cx| field.set_from(from, window, cx)))
        };
        let from = choice_group(
            "repeat-from".into(),
            text::repeat_when_done(l).into(),
            vec![
                ChoiceItem {
                    id: "repeat-from-due".into(),
                    name: text::repeat_keep_dates(l).into(),
                    detail: text::repeat_keep_explained(l, &kept, first, self.props.due).into(),
                    chosen: by_due,
                    on_choose: choose(recurrence::From::Due),
                },
                ChoiceItem {
                    id: "repeat-from-done".into(),
                    name: text::repeat_count_from_done(l).into(),
                    detail: text::repeat_done_explained(l, &counted_from_done).into(),
                    chosen: !by_due,
                    on_choose: choose(recurrence::From::Done),
                },
            ],
            window,
            cx,
        );

        let upcoming = self.props.upcoming(rule);
        let next = (!upcoming.is_empty()).then(|| {
            let heading = if by_due {
                text::repeat_upcoming(l)
            } else {
                text::repeat_if_today(l)
            };
            let lines: Vec<String> = upcoming
                .iter()
                .map(|(date, adjusted)| {
                    let mut line = text::date_short(l, *date);
                    if let Some(wanted) = adjusted {
                        line = format!(
                            "{line}, {}",
                            text::repeat_adjusted(l, date.month() as u8, *wanted)
                        );
                    }
                    line
                })
                .collect();
            div()
                .id("repeat-next")
                .test_support()
                .role(Role::Group)
                .aria_label(heading)
                .v_flex()
                .gap(px(LABEL_GAP))
                .pt(px(CONTROL_GAP))
                .border_t_1()
                .border_color(color(p.rule))
                .child(label_text(p).child(heading))
                .children(lines.into_iter().enumerate().map(|(at, line)| {
                    div()
                        .id(("repeat-next-date", at))
                        .test_support()
                        .role(Role::Label)
                        .aria_label(line.clone())
                        .text_size(px(TEXT_SECONDARY))
                        .text_color(color(p.ink))
                        .child(line)
                }))
        });

        let bounds = self.options_bounds.clone();
        div()
            .id("repeat-options")
            .test_support()
            .relative()
            .child(
                canvas(move |drawn, _, _| bounds.set(drawn), |_, (), _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            )
            .role(Role::Group)
            .aria_label(text::repeat_other(l).trim_end_matches('…').to_string())
            .track_focus(&self.options)
            .v_flex()
            .gap(px(CONTROL_GAP))
            .child(labelled(text::repeat_every(l), p, count.into_any_element()))
            .child(unit_row)
            .children(days)
            .child(labelled(
                text::repeat_when_done(l),
                p,
                from.into_any_element(),
            ))
            .children(next)
            .into_any_element()
    }

    fn number_box(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = theme::palette(cx);
        let l = self.props.settings.language;
        let focused = self.number.focus_handle(cx).is_focused(window);
        field_box("repeat-number-box", focused, true, p)
            .test_support()
            .flex_none()
            .w(px(REPEAT_NUMBER_WIDTH))
            .h(px(FIELD_HEIGHT + 2.))
            // The padding is the input's own: both would leave less than a digit.
            .px(px(0.))
            .on_action(cx.listener(Self::revert_number))
            .capture_action(cx.listener(|this, _: &MoveUp, window, cx| {
                cx.stop_propagation();
                this.step(1, window, cx);
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                cx.stop_propagation();
                this.step(-1, window, cx);
            }))
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.number)
                        .id("repeat-number")
                        .aria_label(text::repeat_every(l))
                        .appearance(false)
                        .text_size(px(TEXT))
                        .px(px(ROW_PAD))
                        .text_center(),
                ),
            )
    }
}

fn labelled(label: &'static str, p: theme::Palette, content: AnyElement) -> AnyElement {
    div()
        .flex_none()
        .v_flex()
        .gap(px(LABEL_GAP))
        .child(label_text(p).child(label))
        .child(content)
        .into_any_element()
}

impl Render for RepeatField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let l = self.props.settings.language;
        let summary: SharedString = self.props.summary().into();
        let view = cx.entity();
        let bounds = self.field_bounds.clone();
        let field = PlaceField {
            id: "repeat-field",
            disabled: self.props.completed,
            said: format!("{}: {summary}", text::repeat_label(l)).into(),
            name: summary,
            icon: None,
            glyph: Some(Glyph::Repeat),
            open: self.open,
            focus: self.field.clone(),
            on_press: Rc::new(move |window, cx| {
                view.update(cx, |this, cx| this.toggle(window, cx))
            }),
        };
        let trigger = div().relative().child(field).child(
            canvas(move |drawn, _, _| bounds.set(drawn), |_, (), _, _| {})
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
        );
        let open = self
            .motion
            .toward(self.open, transitions::CLOSE, window, cx);
        let popup = Popup::new("repeat-popup", trigger)
            .anchor(Anchor::TopRight)
            .offset(px(HAIR_GAP))
            .w_full()
            .when(self.open, |this| this.content(self.menu(Some(open), cx)));

        let rule = self.props.rule.clone().filter(|_| self.custom_shown());
        let options = rule.map(|rule| self.customize(&rule, window, cx));
        div()
            .v_flex()
            .w_full()
            .gap(px(CONTROL_GAP))
            .child(popup)
            .children(options)
    }
}

#[cfg(test)]
impl RepeatField {
    /// What the box of the number has written.
    pub(crate) fn typed_number(&self, cx: &App) -> String {
        self.number.read(cx).value().to_string()
    }
}
