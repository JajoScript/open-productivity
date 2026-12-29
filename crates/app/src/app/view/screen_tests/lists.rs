// SPDX-License-Identifier: GPL-3.0-or-later

//! The fixed lists of the tasks: how they are reached, what each one holds and says, the
//! overdue ones and their rescheduling, what happens to a task that leaves the list, and the
//! change of day.

use std::time::Duration;

use gpui_kit::Role;
use open_productivity_core::dates::{Date, Time};
use open_productivity_core::{Due, Language, TaskChange};

use super::tasks::{add, click, has_focus, key, mark, row, typing};
use super::*;
use crate::state::{Section, TaskList};

/// A title, the day it is due and the hour and minute.
type Seed<'a> = (&'a str, Option<Date>, Option<(i8, i8)>);

/// The injected clock of these tests says Saturday 12 December 2026.
fn date(day: i8) -> Date {
    Date::constant(2026, 12, day)
}

/// A workspace with these tasks, written in this order, and nothing open yet.
fn seed(tmp: &tempfile::TempDir, tasks: &[Seed]) {
    let mut session = Session::start(dirs(tmp), None);
    session.create(&tmp.path().join("ws").join("Mine"));
    for &(title, date, time) in tasks {
        let id = session.add_task_on(title, date).expect("added");
        if let (Some(date), Some((hour, minute))) = (date, time) {
            let time = Some(Time::constant(hour, minute, 0, 0));
            session.update_task(&id, TaskChange::Due(Some(Due { date, time })));
        }
    }
}

const MIXED: [Seed; 8] = [
    ("Sin fecha", None, None),
    ("Hoy sin hora", Some(Date::constant(2026, 12, 12)), None),
    ("Ayer", Some(Date::constant(2026, 12, 11)), Some((10, 0))),
    ("Anteayer", Some(Date::constant(2026, 12, 10)), None),
    (
        "Hoy tarde",
        Some(Date::constant(2026, 12, 12)),
        Some((18, 0)),
    ),
    (
        "Hoy temprano",
        Some(Date::constant(2026, 12, 12)),
        Some((8, 0)),
    ),
    ("Mañana", Some(Date::constant(2026, 12, 13)), None),
    (
        "Semana próxima",
        Some(Date::constant(2026, 12, 17)),
        Some((20, 30)),
    ),
];

fn open<'a>(
    cx: &'a mut TestAppContext,
    tmp: &tempfile::TempDir,
    locale: &str,
    window: (f32, f32),
) -> Started<'a> {
    let mut app = start(cx, tmp, locale, None, window_size(window.0, window.1));
    key(&mut app, "ctrl-1");
    app
}

fn list(app: &mut Started) -> Section {
    app.view.read_with(app.cx, |v, _| v.session.section)
}

/// The titles of the rows on screen, in order.
fn rows(app: &mut Started) -> Vec<String> {
    app.view.read_with(app.cx, |v, _| {
        v.shown_rows()
            .iter()
            .map(|(_, id)| {
                v.session
                    .tasks()
                    .iter()
                    .find(|task| task.id == *id)
                    .unwrap()
                    .title
                    .clone()
            })
            .collect()
    })
}

fn due(app: &mut Started, title: &str) -> Option<(Date, Option<Time>)> {
    app.view.read_with(app.cx, |v, _| {
        v.session
            .tasks()
            .iter()
            .find(|task| task.title == title)
            .unwrap()
            .due
            .map(|due| (due.date, due.time))
    })
}

fn said(app: &mut Started, title: &str) -> String {
    let id = row(app, title);
    app.label(id)
}

fn expanded(app: &mut Started, id: &'static str) -> Option<bool> {
    app.cx.update(|window, _| window.find(id).expanded())
}

/// Changes the date in the open detail.
fn date_in_detail(app: &mut Started, text: &str) {
    click(app, "date-input");
    key(app, "ctrl-a");
    app.cx.update(|window, cx| {
        window.input(text, cx);
        window.press("enter", cx);
    });
    app.frame();
}

#[gpui_kit::test]
fn each_list_has_its_name_number_header_and_shortcut(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp, &MIXED);
        let mut app = start(cx, &tmp, locale, None, window_size(BIG.0, BIG.1));
        // The panel is only in Tasks.
        assert!(!app.present("nav-today"));
        click(&mut app, "nav-tasks");
        // Today and the overdue ones make Today.
        let names = [
            ("nav-today", TaskList::Today, 5),
            ("nav-inbox", TaskList::Inbox, 8),
            ("nav-scheduled", TaskList::Scheduled, 7),
            ("nav-all", TaskList::All, 8),
        ];
        for (id, list, count) in names {
            assert_eq!(app.label(id), text::list_name(language, list, Some(count)));
        }
        for (number, (id, which, count)) in names.into_iter().enumerate() {
            // From another section, and from another list.
            key(&mut app, "ctrl-,");
            key(&mut app, &format!("ctrl-{}", number + 1));
            assert_eq!(list(&mut app), Section::Tasks(which));
            assert_eq!(app.label("tasks-title"), text::list_title(language, which));
            assert_eq!(
                app.label("tasks-note"),
                text::list_note(language, which, date(12))
            );
            assert_eq!(
                app.label("tasks-count"),
                text::pending_with_shortcut(language, count, which)
            );
            app.cx.update(|window, _| {
                assert_eq!(window.find(id).selected(), Some(true));
            });
            assert_eq!(app.present("task-field"), which != TaskList::Scheduled);
        }
        click(&mut app, "nav-inbox");
        assert_eq!(list(&mut app), Section::Tasks(TaskList::Inbox));
    }
    assert_eq!(
        text::list_note(Language::Es, TaskList::Today, date(12)),
        "sábado 2026-12-12"
    );
    assert_eq!(
        text::pending_with_shortcut(Language::Es, 4, TaskList::Today),
        "4 pendientes · Ctrl+1"
    );
}

#[gpui_kit::test]
fn today_has_times_first_and_the_overdue_closed_from_the_oldest(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &MIXED);
    let mut app = open(cx, &tmp, "es", BIG);
    assert_eq!(
        rows(&mut app),
        ["Hoy temprano", "Hoy tarde", "Hoy sin hora"]
    );
    assert_eq!(app.label("tasks-overdue-toggle"), "Atrasadas (2)");
    assert_eq!(expanded(&mut app, "tasks-overdue-toggle"), Some(false));
    assert!(!app.present("tasks-overdue"));
    // Today is not said again; only the time.
    assert_eq!(said(&mut app, "Hoy temprano"), "Hoy temprano, 08:00");
    assert_eq!(said(&mut app, "Hoy sin hora"), "Hoy sin hora");

    // Opened with the keyboard.
    tab_to(&mut app, "tasks-overdue-toggle");
    key(&mut app, "enter");
    assert_eq!(expanded(&mut app, "tasks-overdue-toggle"), Some(true));
    assert_eq!(
        rows(&mut app),
        [
            "Anteayer",
            "Ayer",
            "Hoy temprano",
            "Hoy tarde",
            "Hoy sin hora"
        ]
    );
    assert_eq!(
        said(&mut app, "Ayer"),
        "Ayer, vie 2026-12-11 · 10:00, atrasada"
    );
}

#[gpui_kit::test]
fn what_is_added_in_today_is_for_today(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &[]);
    let mut app = open(cx, &tmp, "es", BIG);
    assert!(app.present("tasks-empty"));
    add(&mut app, "Regar");
    assert_eq!(due(&mut app, "Regar"), Some((date(12), None)));
    assert_eq!(rows(&mut app), ["Regar"]);
    assert!(typing(&mut app));
    key(&mut app, "ctrl-2");
    add(&mut app, "Podar");
    assert_eq!(due(&mut app, "Podar"), None);
    assert_eq!(rows(&mut app), ["Regar", "Podar"]);
    key(&mut app, "ctrl-1");
    assert_eq!(rows(&mut app), ["Regar"]);
}

#[gpui_kit::test]
fn reschedule_moves_every_overdue_task_keeping_its_time(cx: &mut TestAppContext) {
    for (option, day) in [(0, 12), (1, 13)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp, &MIXED);
        let mut app = open(cx, &tmp, "es", BIG);
        tab_to(&mut app, "reschedule");
        assert_eq!(expanded(&mut app, "reschedule"), Some(false));
        key(&mut app, "enter");
        assert_eq!(expanded(&mut app, "reschedule"), Some(true));
        app.cx.update(|window, _| {
            assert_eq!(window.find("reschedule-menu").role(), Some(Role::Menu));
            assert_eq!(window.find("reschedule-today").role(), Some(Role::MenuItem));
        });
        assert_eq!(app.label("reschedule-today"), "Hoy, sáb 2026-12-12");
        assert_eq!(app.label("reschedule-tomorrow"), "Mañana, dom 2026-12-13");
        assert_eq!(app.label("reschedule-other"), "Elegir fecha…");
        // The arrows move and go around; Esc goes back to the button.
        assert!(has_focus(&mut app, "reschedule-today"));
        key(&mut app, "up");
        assert!(has_focus(&mut app, "reschedule-other"));
        key(&mut app, "escape");
        assert!(!app.present("reschedule-menu"));
        assert!(has_focus(&mut app, "reschedule"));
        key(&mut app, "enter");
        for _ in 0..option {
            key(&mut app, "down");
        }
        key(&mut app, "enter");
        let at_ten = Some(Time::constant(10, 0, 0, 0));
        assert_eq!(due(&mut app, "Ayer"), Some((date(day), at_ten)));
        assert_eq!(due(&mut app, "Anteayer"), Some((date(day), None)));
        assert!(!app.present("tasks-overdue-toggle"));
        assert!(!app.present("reschedule-menu"));
        // The focus was on the button, which is gone.
        if option == 0 {
            let moved = row(&mut app, "Anteayer");
            assert!(has_focus(&mut app, moved));
        } else {
            assert!(typing(&mut app));
        }
    }
}

#[gpui_kit::test]
fn reschedule_takes_a_date_from_the_calendar_with_the_pointer(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &MIXED);
    {
        let mut app = open(cx, &tmp, "es", BIG);
        click(&mut app, "reschedule");
        click(&mut app, "reschedule-other");
        assert!(app.present("calendar"));
        assert!(!app.present("calendar-none"), "a date is what is asked");
        // Pressing the button again closes it.
        click(&mut app, "reschedule");
        assert!(!app.present("calendar"));
        click(&mut app, "reschedule");
        click(&mut app, "reschedule-other");
        click(&mut app, "day-2026-12-20");
        assert!(!app.present("calendar"));
        assert_eq!(due(&mut app, "Ayer").map(|d| d.0), Some(date(20)));
        assert_eq!(due(&mut app, "Anteayer").map(|d| d.0), Some(date(20)));
        // Today's stay as they were.
        assert_eq!(due(&mut app, "Hoy tarde").map(|d| d.0), Some(date(12)));
        assert!(!app.present("tasks-overdue-toggle"));
    }
    let mut session = Session::start(dirs(&tmp), Some("es".into()));
    session.go_to(Section::Tasks(TaskList::All));
    let moved = session.tasks().iter().find(|t| t.title == "Ayer").unwrap();
    assert_eq!(moved.due.map(|due| due.date), Some(date(20)));
}

#[gpui_kit::test]
fn scheduled_is_split_by_day_under_headings(cx: &mut TestAppContext) {
    for (locale, headings) in [
        (
            "es",
            [
                "Atrasadas, 2 tareas",
                "Hoy, sáb 2026-12-12",
                "Mañana, dom 2026-12-13",
                "jue 2026-12-17",
            ],
        ),
        (
            "en-US",
            [
                "Overdue, 2 tasks",
                "Today, Sat 2026-12-12",
                "Tomorrow, Sun 2026-12-13",
                "Thu 2026-12-17",
            ],
        ),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp, &MIXED);
        let mut app = open(cx, &tmp, locale, BIG);
        key(&mut app, "ctrl-3");
        assert_eq!(
            rows(&mut app),
            [
                "Anteayer",
                "Ayer",
                "Hoy temprano",
                "Hoy tarde",
                "Hoy sin hora",
                "Mañana",
                "Semana próxima"
            ]
        );
        for (index, heading) in headings.into_iter().enumerate() {
            assert_eq!(app.label(("tasks-day", index)), heading);
            app.cx.update(|window, _| {
                let found = window.find(("tasks-day", index));
                assert_eq!(found.role(), Some(Role::Heading));
            });
        }
        // Only the overdue say their day.
        assert_eq!(said(&mut app, "Mañana"), "Mañana");
        assert!(said(&mut app, "Ayer").contains("2026-12-11"));
        assert!(!said(&mut app, "Semana próxima").contains("2026"));
    }
}

#[gpui_kit::test]
fn scheduled_without_dates_says_how_to_give_one(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &[("Sin fecha", None, None)]);
    let mut app = open(cx, &tmp, "es", BIG);
    key(&mut app, "ctrl-3");
    assert!(app.label("tasks-empty").contains("en su detalle"));
    assert!(!app.present("task-field"));
}

#[gpui_kit::test]
fn a_task_that_leaves_the_list_goes_and_its_detail_stays(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &MIXED);
    let mut app = open(cx, &tmp, "es", BIG);
    let early = row(&mut app, "Hoy temprano");
    click(&mut app, early.clone());
    date_in_detail(&mut app, "mañana");
    assert!(app.present("detail"));
    assert!(!app.present(early));
    assert_eq!(rows(&mut app), ["Hoy tarde", "Hoy sin hora"]);
    assert_eq!(
        app.label("nav-today"),
        text::list_name(Language::Es, TaskList::Today, Some(4))
    );
    // Closed, the focus has somewhere to be.
    click(&mut app, "detail-close");
    assert!(typing(&mut app));

    // Completed from its row, the focus goes to the next one.
    let (late, plain) = (row(&mut app, "Hoy tarde"), row(&mut app, "Hoy sin hora"));
    tab_to(&mut app, late);
    key(&mut app, "space");
    assert!(has_focus(&mut app, plain.clone()));

    // Another list closes the detail, and saves what was written in it.
    click(&mut app, plain);
    // The note is below the fold of the detail.
    super::repeat::reach(&mut app, "detail-note");
    click(&mut app, "detail-note");
    app.cx.update(|window, cx| window.input("apuntado", cx));
    key(&mut app, "ctrl-4");
    assert!(!app.present("detail"));
    let note = app.view.read_with(app.cx, |v, _| {
        let tasks = v.session.tasks();
        tasks
            .iter()
            .find(|t| t.title == "Hoy sin hora")
            .unwrap()
            .note
            .clone()
    });
    assert_eq!(note, "apuntado");
}

#[gpui_kit::test]
fn what_is_completed_today_is_listed_closed_under_today(cx: &mut TestAppContext) {
    // The database stamps completions with the machine's clock.
    let now = Moment::now();
    let today = now.minute().0;
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &[("Uno", Some(today), None), ("Dos", None, None)]);
    let mut app = start(cx, &tmp, "es", None, window_size(BIG.0, BIG.1));
    app.time.set(now);
    app.pass(Duration::from_secs(60));
    key(&mut app, "ctrl-2");
    let two = mark(&mut app, "Dos");
    click(&mut app, two);
    key(&mut app, "ctrl-1");
    assert_eq!(rows(&mut app), ["Uno"]);
    assert_eq!(app.label("tasks-completed-toggle"), "Completadas (1)");
    click(&mut app, "tasks-completed-toggle");
    assert_eq!(rows(&mut app), ["Uno", "Dos"]);
}

#[gpui_kit::test]
fn midnight_moves_the_tasks_the_numbers_and_the_focus(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &MIXED);
    let mut app = start(cx, &tmp, "es", None, window_size(BIG.0, BIG.1));
    app.time.set(at(23, 59, 30));
    app.pass(Duration::from_secs(60));
    key(&mut app, "ctrl-1");
    let plain = row(&mut app, "Hoy sin hora");
    tab_to(&mut app, plain);
    app.time
        .set(Moment::new(2026, 12, 13, 0, 0, 0).expect("a date"));
    app.pass(Duration::from_secs(60));

    assert_eq!(rows(&mut app), ["Mañana"]);
    assert_eq!(app.label("tasks-overdue-toggle"), "Atrasadas (5)");
    assert_eq!(app.label("tasks-note"), "domingo 2026-12-13");
    assert_eq!(
        app.label("nav-today"),
        text::list_name(Language::Es, TaskList::Today, Some(6))
    );
    // None of the rows it had is left, so the focus is on the field.
    assert!(typing(&mut app));

    key(&mut app, "ctrl-3");
    assert_eq!(app.label(("tasks-day", 0_usize)), "Atrasadas, 5 tareas");
    assert_eq!(app.label(("tasks-day", 1_usize)), "Hoy, dom 2026-12-13");

    // A row that only changes of day keeps the focus.
    let now_today = row(&mut app, "Mañana");
    tab_to(&mut app, now_today.clone());
    app.time
        .set(Moment::new(2026, 12, 14, 0, 0, 0).expect("a date"));
    app.pass(Duration::from_secs(60));
    assert_eq!(app.label(("tasks-day", 0_usize)), "Atrasadas, 6 tareas");
    assert!(has_focus(&mut app, now_today));
}

#[gpui_kit::test]
fn a_low_narrow_window_holds_the_lists_also_with_the_sidebar_collapsed(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &MIXED);
    let mut app = open(cx, &tmp, "es", SMALL);
    for collapsed in [false, true] {
        if collapsed {
            key(&mut app, "ctrl-b");
        }
        for id in ["nav-home", "nav-tasks", "nav-settings"] {
            app.cx.update(|window, _| {
                let found = window.find(id);
                assert!(found.visible(), "{id}");
                assert!(found.bounds().bottom() <= px(SMALL.1), "{id}");
            });
        }
        // Collapsed, the sidebar leaves room for the panel beside the list.
        assert_eq!(app.present("lists"), !collapsed);
        if !collapsed {
            click(&mut app, "lists");
        }
        for id in ["nav-today", "nav-inbox", "nav-all"] {
            app.cx.update(|window, _| {
                let found = window.find(id);
                assert!(found.visible(), "{id}");
                assert!(found.bounds().bottom() <= px(SMALL.1), "{id}");
            });
        }
        assert_eq!(
            app.label("nav-today"),
            text::list_name(Language::Es, TaskList::Today, Some(5))
        );
        if !collapsed {
            key(&mut app, "escape");
        }
        click(&mut app, "reschedule");
        app.cx.update(|window, _| {
            let menu = window.find("reschedule-menu").bounds();
            assert!(menu.right() <= px(SMALL.0) && menu.bottom() <= px(SMALL.1));
        });
        key(&mut app, "escape");
    }
}
