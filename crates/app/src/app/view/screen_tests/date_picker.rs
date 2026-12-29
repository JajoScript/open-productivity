// SPDX-License-Identifier: GPL-3.0-or-later

//! The picker of date and time, mounted on a view of its own: what the fields understand,
//! when they call back, and the calendar with the pointer and the keyboard.

use std::cell::RefCell;

use gpui_kit::component::IconName;
use gpui_kit::{Context, Role, TestSupportExt as _, Window, div};
use open_productivity_core::dates::{Date, Time};
use open_productivity_core::{Language, ThemePreference, Weekday};

use super::*;
use crate::components::controls::icon_button::IconButton;
use crate::components::date_picker::{DateField, DateSettings, TimeField};

/// A Saturday.
const TODAY: Date = Date::constant(2026, 12, 26);

#[derive(Default)]
struct Log {
    dates: Vec<Option<Date>>,
    times: Vec<Option<Time>>,
}

/// The two fields, something after them that takes the focus, as a detail would.
struct Harness {
    date: Entity<DateField>,
    time: Entity<TimeField>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .v_flex()
            .items_start()
            .gap(px(16.))
            .p(px(24.))
            .child(div().w(px(344.)).child(self.date.clone()))
            .child(self.time.clone())
            // Clear of where the calendar is drawn.
            .child(
                div()
                    .absolute()
                    .top(px(24.))
                    .right(px(24.))
                    .child(IconButton::new("elsewhere", "elsewhere", IconName::Check)),
            )
            .child(div().id("below").test_support().child("below"))
    }
}

struct Mounted<'a> {
    cx: &'a mut VisualTestContext,
    date: Entity<DateField>,
    time: Entity<TimeField>,
    log: Rc<RefCell<Log>>,
}

struct Options {
    language: Language,
    value: Option<Date>,
    first_weekday: Weekday,
    theme: ThemePreference,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            language: Language::Es,
            value: None,
            first_weekday: Weekday::Monday,
            theme: ThemePreference::Light,
        }
    }
}

fn mount(cx: &mut TestAppContext, options: Options) -> Mounted<'_> {
    cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });
    let log: Rc<RefCell<Log>> = Rc::default();
    let settings = DateSettings {
        today: TODAY,
        first_weekday: options.first_weekday,
        language: options.language,
    };
    let mut fields = None;
    let (_, vcx) = cx.add_window_view(|window, cx| {
        theme::apply_theme(options.theme, window.appearance(), cx);
        let dates = log.clone();
        let date = cx.new(|cx| {
            DateField::new(
                settings,
                options.value,
                move |value, _, _| dates.borrow_mut().dates.push(value),
                window,
                cx,
            )
        });
        let times = log.clone();
        let time = cx.new(|cx| {
            TimeField::new(
                options.language,
                None,
                options.value.is_some(),
                move |value, _, _| times.borrow_mut().times.push(value),
                window,
                cx,
            )
        });
        fields = Some((date.clone(), time.clone()));
        let harness = cx.new(|_| Harness { date, time });
        Root::new(harness, window, cx)
    });
    vcx.simulate_resize(window_size(800., 700.));
    vcx.update(|window, _| window.activate_window());
    vcx.run_until_parked();
    vcx.update(|window, cx| window.render_frame(cx));
    let (date, time) = fields.unwrap();
    Mounted {
        cx: vcx,
        date,
        time,
        log,
    }
}

impl Mounted<'_> {
    /// What was asked for happens, and two frames are drawn: the second one tells who has
    /// lost the focus.
    fn settle(&mut self) {
        for _ in 0..2 {
            self.cx.run_until_parked();
            self.cx.update(|window, cx| window.render_frame(cx));
        }
    }

    fn click(&mut self, id: impl Into<ElementId>) {
        let id = id.into();
        self.cx.update(|window, cx| window.click(id, cx));
        self.settle();
    }

    fn press(&mut self, key: &str) {
        self.cx.update(|window, cx| window.press(key, cx));
        self.settle();
    }

    /// Replaces what the field has.
    fn write(&mut self, field: &'static str, text: &str) {
        self.click(field);
        self.press("ctrl-a");
        self.press("backspace");
        self.cx.update(|window, cx| window.input(text, cx));
        self.settle();
    }

    fn label(&mut self, id: impl Into<ElementId>) -> String {
        let id = id.into();
        self.cx
            .update(|window, _| window.find(id).label().unwrap().to_string())
    }

    fn there(&mut self, id: impl Into<ElementId>) -> bool {
        let id = id.into();
        self.cx.update(|window, _| window.try_find(id).is_some())
    }

    fn focused(&mut self, id: impl Into<ElementId>) -> bool {
        let id = id.into();
        self.cx
            .update(|window, _| window.find(id).focused() == Some(true))
    }

    fn date_value(&mut self) -> Option<Date> {
        self.date.read_with(self.cx, |field, _| field.value())
    }

    fn time_value(&mut self) -> Option<Time> {
        self.time.read_with(self.cx, |field, _| field.value())
    }

    fn dates(&self) -> Vec<Option<Date>> {
        self.log.borrow().dates.clone()
    }

    fn times(&self) -> Vec<Option<Time>> {
        self.log.borrow().times.clone()
    }

    /// What a field has written.
    fn text(&mut self, field: &'static str) -> String {
        self.cx
            .update(|window, _| window.find(field).value().unwrap_or_default().to_string())
    }
}

fn date(month: i8, day: i8) -> Date {
    let year = if month == 12 || month == 11 {
        2026
    } else {
        2027
    };
    Date::constant(year, month, day)
}

fn day(date: Date) -> ElementId {
    ElementId::Name(format!("day-{date}").into())
}

#[gpui_kit::test]
fn under_the_date_field_is_what_it_understood_in_both_languages(cx: &mut TestAppContext) {
    for (language, friday, tomorrow, wrong) in [
        (Language::Es, "vie", "mañana", "No se entiende la fecha"),
        (Language::En, "fri", "tomorrow", "Date not understood"),
    ] {
        let mut app = mount(
            cx,
            Options {
                language,
                ..Options::default()
            },
        );
        assert!(!app.there("date-read"));
        assert_eq!(app.label("date-input"), text::date_label(language));
        for (typed, understood) in [
            (friday, date(1, 1)),
            (tomorrow, date(12, 27)),
            ("2027-02-01", date(2, 1)),
        ] {
            app.write("date-input", typed);
            assert_eq!(
                app.label("date-read"),
                text::date_long(language, understood)
            );
        }
        for typed in ["1/2", "vi"] {
            app.write("date-input", typed);
            assert_eq!(app.label("date-read"), wrong);
        }
        // Nothing was confirmed while writing.
        assert!(app.dates().is_empty());
        assert_eq!(app.date_value(), None);
    }
}

#[gpui_kit::test]
fn enter_confirms_the_date_once_and_writes_it_as_numbers(cx: &mut TestAppContext) {
    let mut app = mount(cx, Options::default());
    app.write("date-input", "vie");
    app.press("enter");
    assert_eq!(app.dates(), [Some(date(1, 1))]);
    assert_eq!(app.date_value(), Some(date(1, 1)));
    assert_eq!(app.text("date-input"), "2027-01-01");
    assert_eq!(app.label("date-read"), "viernes 2027-01-01");
    // The same date again, and leaving, say nothing.
    app.press("enter");
    app.write("date-input", "viernes");
    app.click("elsewhere");
    assert_eq!(app.dates(), [Some(date(1, 1))]);
}

#[gpui_kit::test]
fn leaving_the_date_field_confirms_and_emptying_it_removes_the_date(cx: &mut TestAppContext) {
    let mut app = mount(cx, Options::default());
    app.write("date-input", "mañana");
    app.click("elsewhere");
    assert_eq!(app.dates(), [Some(date(12, 27))]);
    app.write("date-input", "");
    app.click("elsewhere");
    assert_eq!(app.dates(), [Some(date(12, 27)), None]);
    assert_eq!(app.date_value(), None);
    assert!(!app.there("date-read"));
}

#[gpui_kit::test]
fn a_date_not_understood_is_kept_with_its_notice_and_changes_nothing(cx: &mut TestAppContext) {
    let mut app = mount(
        cx,
        Options {
            value: Some(date(1, 12)),
            ..Options::default()
        },
    );
    app.write("date-input", "1/2");
    app.press("enter");
    app.click("elsewhere");
    assert!(app.dates().is_empty());
    assert_eq!(app.date_value(), Some(date(1, 12)));
    assert_eq!(app.text("date-input"), "1/2");
    assert_eq!(app.label("date-read"), "No se entiende la fecha");
}

#[gpui_kit::test]
fn esc_in_the_date_field_puts_the_value_back(cx: &mut TestAppContext) {
    let mut app = mount(
        cx,
        Options {
            value: Some(date(1, 12)),
            ..Options::default()
        },
    );
    app.write("date-input", "vie");
    app.press("escape");
    assert_eq!(app.text("date-input"), "2027-01-12");
    assert_eq!(app.label("date-read"), "martes 2027-01-12");
    app.click("elsewhere");
    assert!(app.dates().is_empty());
}

#[gpui_kit::test]
fn what_is_stored_replaces_the_text_only_when_it_changes(cx: &mut TestAppContext) {
    let mut app = mount(cx, Options::default());
    app.write("date-input", "vie");
    let settings = DateSettings {
        today: TODAY,
        first_weekday: Weekday::Monday,
        language: Language::Es,
    };
    let field = app.date.clone();
    for (value, written) in [(None, "vie"), (Some(date(1, 12)), "2027-01-12")] {
        app.cx.update(|window, cx| {
            field.update(cx, |field, cx| field.set(settings, value, window, cx))
        });
        app.settle();
        assert_eq!(app.text("date-input"), written);
    }
    assert!(app.dates().is_empty());
}

#[gpui_kit::test]
fn the_calendar_opens_on_the_month_of_the_value_from_the_first_day_asked(cx: &mut TestAppContext) {
    for (language, first, value, month, theme) in [
        (
            Language::Es,
            Weekday::Monday,
            None,
            "diciembre 2026",
            ThemePreference::Dark,
        ),
        (
            Language::En,
            Weekday::Sunday,
            Some(date(2, 10)),
            "February 2027",
            ThemePreference::Light,
        ),
    ] {
        let mut app = mount(
            cx,
            Options {
                language,
                value,
                first_weekday: first,
                theme,
            },
        );
        let below = app.cx.update(|window, _| window.find("below").bounds());
        assert!(!app.there("calendar"));
        app.click("date-calendar");
        assert_eq!(app.label("calendar-grid"), month);
        assert_eq!(app.label("calendar"), text::choose_date(language));
        let shown = value.unwrap_or(TODAY);
        assert!(app.focused(day(shown)));
        app.cx.update(|window, _| {
            assert_eq!(window.find("calendar-grid").role(), Some(Role::Grid));
            assert_eq!(window.find(day(shown)).role(), Some(Role::GridCell));
            assert_eq!(window.find(day(shown)).selected(), Some(value.is_some()));
            // Drawn over what is under the field, which does not move.
            assert_eq!(window.find("below").bounds(), below);
            assert!(window.find("calendar").bounds().bottom() > below.top());
            // The seven days, in order from the first of the week.
            let lefts: Vec<_> = first
                .week_from()
                .iter()
                .map(|d| {
                    let id = ElementId::Name(format!("weekday-{d:?}").into());
                    window.find(id).bounds().left()
                })
                .collect();
            assert!(lefts.is_sorted_by(|a, b| a < b), "{lefts:?}");
        });
        if value.is_none() {
            assert_eq!(
                app.label(day(TODAY)),
                text::calendar_day(language, TODAY, true, false)
            );
        }
    }
}

#[gpui_kit::test]
fn the_keyboard_moves_along_the_calendar_across_months(cx: &mut TestAppContext) {
    let mut app = mount(cx, Options::default());
    app.click("date-calendar");
    for (key, on, month) in [
        ("right", date(12, 27), "diciembre 2026"),
        ("down", date(1, 3), "enero 2027"),
        ("up", date(12, 27), "diciembre 2026"),
        ("left", date(12, 26), "diciembre 2026"),
        ("home", date(12, 21), "diciembre 2026"),
        ("end", date(12, 27), "diciembre 2026"),
        ("pagedown", date(1, 27), "enero 2027"),
        ("pagedown", date(2, 27), "febrero 2027"),
        ("pageup", date(1, 27), "enero 2027"),
    ] {
        app.press(key);
        assert!(app.focused(day(on)), "{key} {on}");
        assert_eq!(app.label("calendar-grid"), month, "{key}");
    }
    assert!(app.dates().is_empty());
    app.press("enter");
    assert_eq!(app.dates(), [Some(date(1, 27))]);
    assert!(!app.there("calendar"));
    assert_eq!(app.text("date-input"), "2027-01-27");
    assert!(app.focused("date-calendar"));
}

#[gpui_kit::test]
fn home_and_end_follow_the_first_day_of_the_week(cx: &mut TestAppContext) {
    let mut app = mount(
        cx,
        Options {
            first_weekday: Weekday::Sunday,
            ..Options::default()
        },
    );
    app.click("date-calendar");
    app.press("home");
    assert!(app.focused(day(date(12, 20))));
    app.press("end");
    assert!(app.focused(day(date(12, 26))));
}

#[gpui_kit::test]
fn esc_closes_the_calendar_without_a_change_and_gives_the_focus_back(cx: &mut TestAppContext) {
    let mut app = mount(
        cx,
        Options {
            value: Some(date(1, 12)),
            ..Options::default()
        },
    );
    app.click("date-calendar");
    app.press("right");
    app.press("escape");
    assert!(!app.there("calendar"));
    assert!(app.focused("date-calendar"));
    assert!(app.dates().is_empty());
    assert_eq!(app.date_value(), Some(date(1, 12)));
    // Opened again with the keyboard, it is back on the value.
    app.press("enter");
    assert!(app.focused(day(date(1, 12))));
}

#[gpui_kit::test]
fn the_shortcuts_and_a_click_on_a_day_choose_and_close(cx: &mut TestAppContext) {
    let mut app = mount(cx, Options::default());
    for (id, expected) in [
        (ElementId::from("calendar-today"), Some(TODAY)),
        (ElementId::from("calendar-tomorrow"), Some(date(12, 27))),
        (ElementId::from("calendar-none"), None),
        (day(date(12, 15)), Some(date(12, 15))),
    ] {
        app.click("date-calendar");
        app.click(id.clone());
        assert!(!app.there("calendar"), "{id:?}");
        assert!(app.focused("date-calendar"), "{id:?}");
        assert_eq!(app.date_value(), expected, "{id:?}");
        assert_eq!(app.dates().last(), Some(&expected), "{id:?}");
    }
    assert_eq!(app.dates().len(), 4);
}

#[gpui_kit::test]
fn the_calendar_closes_from_its_button_and_when_the_focus_or_the_pointer_leaves(
    cx: &mut TestAppContext,
) {
    let mut app = mount(cx, Options::default());
    app.click("date-calendar");
    app.click("calendar-next");
    assert_eq!(app.label("calendar-grid"), "enero 2027");
    app.click("calendar-previous");
    assert_eq!(app.label("calendar-grid"), "diciembre 2026");
    app.click("date-calendar");
    assert!(!app.there("calendar"));

    app.click("date-calendar");
    app.click("elsewhere");
    assert!(!app.there("calendar"));
    assert!(app.dates().is_empty());
}

#[gpui_kit::test]
fn opening_the_calendar_confirms_what_was_typed(cx: &mut TestAppContext) {
    let mut app = mount(cx, Options::default());
    app.write("date-input", "2027-02-01");
    app.click("date-calendar");
    assert_eq!(app.label("calendar-grid"), "febrero 2027");
    assert_eq!(app.dates(), [Some(date(2, 1))]);
}

#[gpui_kit::test]
fn the_time_is_written_in_24_hours_in_spanish_and_12_in_english(cx: &mut TestAppContext) {
    for (language, typed, written) in [
        (Language::Es, "2130", "21:30"),
        (Language::En, "9:30 pm", "9:30 PM"),
    ] {
        let mut app = mount(
            cx,
            Options {
                language,
                value: Some(date(1, 12)),
                ..Options::default()
            },
        );
        let half_past_nine = Time::constant(21, 30, 0, 0);
        assert_eq!(app.label("time-input"), text::time_label(language));
        app.write("time-input", typed);
        app.press("enter");
        assert_eq!(app.times(), [Some(half_past_nine)]);
        assert_eq!(app.text("time-input"), written);

        app.write("time-input", "25");
        app.click("elsewhere");
        assert_eq!(app.label("time-read"), text::time_not_understood(language));
        assert_eq!(app.time_value(), Some(half_past_nine));
        app.click("time-input");
        app.press("escape");
        assert_eq!(app.text("time-input"), written);
        assert!(!app.there("time-read"));

        app.write("time-input", "");
        app.click("elsewhere");
        assert_eq!(app.times(), [Some(half_past_nine), None]);
    }
}

#[gpui_kit::test]
fn without_a_date_the_time_cannot_be_written(cx: &mut TestAppContext) {
    let mut app = mount(cx, Options::default());
    app.write("time-input", "9");
    app.press("enter");
    app.click("elsewhere");
    assert_eq!(app.text("time-input"), "");
    assert!(app.times().is_empty());
}

#[gpui_kit::test]
fn the_time_field_takes_what_is_stored_and_loses_it_with_the_date(cx: &mut TestAppContext) {
    let mut app = mount(
        cx,
        Options {
            value: Some(date(1, 12)),
            ..Options::default()
        },
    );
    let six = Some(Time::constant(18, 0, 0, 0));
    let field = app.time.clone();
    for (language, value, enabled, written) in [
        (Language::Es, six, true, "18:00"),
        (Language::En, six, true, "6:00 PM"),
        (Language::En, six, false, ""),
    ] {
        app.cx.update(|window, cx| {
            field.update(cx, |field, cx| {
                field.set(language, value, enabled, window, cx)
            })
        });
        app.settle();
        assert_eq!(app.text("time-input"), written);
        assert_eq!(app.time_value(), value.filter(|_| enabled));
    }
    assert!(app.times().is_empty());
}
