// SPDX-License-Identifier: GPL-3.0-or-later

//! The detail of a task: how it is opened and closed, what each control saves and what the
//! row says of it, deleting, and where it goes in wide and narrow windows.

use gpui_kit::Role;
use open_productivity_core::dates::{Date, Time};
use open_productivity_core::{Due, Language, Task, TaskChange};

use super::sync::{SECOND, Spy, launch};
use super::tasks::{
    add_all, click, has_focus, key, mark, on_tasks, row, switch_windows, titles, typing,
};
use super::*;
use crate::design::scale::TEXT_DETAIL_TITLE;
use crate::state::{Section, TaskList};
use crate::testing::{machine, open_on};

/// Past the width where the detail sits beside the list.
pub(super) const WIDE: (f32, f32) = (1200., 900.);
pub(super) const NARROW: (f32, f32) = (720., 900.);

pub(super) fn open(app: &mut Started, title: &str) {
    let id = row(app, title);
    click(app, id);
}

pub(super) fn task(app: &mut Started, title: &str) -> Task {
    app.view.read_with(app.cx, |v, _| {
        v.session
            .tasks()
            .iter()
            .find(|task| task.title == title)
            .unwrap_or_else(|| panic!("no task {title:?}"))
            .clone()
    })
}

/// What a new session reads from disk.
pub(super) fn stored(tmp: &tempfile::TempDir, title: &str) -> Task {
    let mut session = Session::start(dirs(tmp), Some("es".into()));
    session.go_to(Section::Tasks(TaskList::Inbox));
    session
        .tasks()
        .iter()
        .find(|task| task.title == title)
        .unwrap_or_else(|| panic!("no task {title:?}"))
        .clone()
}

/// Replaces what a field has with `text`, without leaving it.
pub(super) fn write(app: &mut Started, field: &'static str, text: &str) {
    click(app, field);
    key(app, "ctrl-a");
    key(app, "backspace");
    if !text.is_empty() {
        app.cx.update(|window, cx| window.input(text, cx));
        app.frame();
    }
}

/// The title and the note are saved by leaving them, not by the clock.
fn leave(app: &mut Started) {
    click(app, "tasks-title");
    click(app, "detail-completed");
    click(app, "detail-completed");
}

pub(super) fn date(month: i8, day: i8) -> Date {
    Date::constant(2026, month, day)
}

#[gpui_kit::test]
fn a_click_or_enter_opens_it_and_esc_or_close_return_to_the_row(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = on_tasks(cx, &tmp, locale, WIDE);
        add_all(&mut app, &["Uno", "Dos"]);
        let uno = row(&mut app, "Uno");
        assert!(!app.present("detail"));
        open(&mut app, "Uno");
        assert_eq!(app.label("detail"), text::task_detail(language));
        assert_eq!(app.label("detail-close"), text::close_detail(language));
        assert_eq!(app.label("detail-completed"), text::completed_box(language));
        assert_eq!(app.label("detail-urgent"), text::urgent(language));
        assert_eq!(app.label("detail-important"), text::important(language));
        assert_eq!(app.label("detail-delete"), text::delete_task(language));
        assert!(
            titles(&mut app, true).is_empty(),
            "opening completes nothing"
        );
        assert!(has_focus(&mut app, "detail"));
        key(&mut app, "escape");
        assert!(!app.present("detail"));
        assert!(has_focus(&mut app, uno.clone()));

        key(&mut app, "enter");
        assert!(app.present("detail"));
        click(&mut app, "detail-close");
        assert!(!app.present("detail"));
        assert!(has_focus(&mut app, uno.clone()));
        assert!(titles(&mut app, true).is_empty());

        // Esc from a field of the detail closes it too.
        open(&mut app, "Uno");
        click(&mut app, "detail-note");
        key(&mut app, "escape");
        assert!(!app.present("detail"));
        assert!(has_focus(&mut app, uno.clone()));
    }
}

#[gpui_kit::test]
fn space_completes_without_opening_and_another_task_takes_the_detail(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno", "Dos", "Tres"]);
    let tres = mark(&mut app, "Tres");
    click(&mut app, tres);
    assert_eq!(titles(&mut app, true), ["Tres"]);
    assert!(!app.present("detail"));
    open(&mut app, "Uno");
    write(&mut app, "detail-note", "nota de uno");
    open(&mut app, "Dos");
    assert_eq!(task(&mut app, "Uno").note, "nota de uno");
    assert_eq!(task(&mut app, "Dos").note, "");
    write(&mut app, "detail-note", "nota de dos");
    open(&mut app, "Uno");
    assert_eq!(task(&mut app, "Dos").note, "nota de dos");
    assert_eq!(task(&mut app, "Uno").note, "nota de uno");

    let dos = row(&mut app, "Dos");
    app.cx.update(|window, cx| {
        window.click(dos.clone(), cx);
    });
    app.frame();
    key(&mut app, "escape");
    assert!(has_focus(&mut app, dos.clone()));
    key(&mut app, "space");
    assert_eq!(titles(&mut app, true), ["Dos", "Tres"]);
    assert!(!app.present("detail"));
}

#[gpui_kit::test]
fn the_title_and_a_note_of_several_lines_are_saved_on_leaving(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    {
        let mut app = on_tasks(cx, &tmp, "es", WIDE);
        add_all(&mut app, &["Uno"]);
        open(&mut app, "Uno");
        write(&mut app, "detail-title", "Comprar tierra");
        assert_eq!(titles(&mut app, false), ["Uno"], "not on every letter");
        key(&mut app, "enter");
        assert_eq!(titles(&mut app, false), ["Comprar tierra"]);
        // Empty, it goes back to the one before.
        write(&mut app, "detail-title", "   ");
        leave(&mut app);
        assert_eq!(titles(&mut app, false), ["Comprar tierra"]);
        assert!(!app.present("notice"));
        write(&mut app, "detail-title", "Comprar abono");
        leave(&mut app);
        assert_eq!(titles(&mut app, false), ["Comprar abono"]);

        write(&mut app, "detail-note", "una bolsa");
        key(&mut app, "enter");
        app.cx.update(|window, cx| window.input("con perlita", cx));
        app.frame();
        leave(&mut app);
        assert_eq!(
            task(&mut app, "Comprar abono").note,
            "una bolsa\ncon perlita"
        );

        // Tab leaves the note, without writing in it.
        click(&mut app, "detail-note");
        key(&mut app, "tab");
        key(&mut app, "tab");
        assert_eq!(
            task(&mut app, "Comprar abono").note,
            "una bolsa\ncon perlita"
        );
    }
    assert_eq!(stored(&tmp, "Comprar abono").note, "una bolsa\ncon perlita");
}

#[gpui_kit::test]
fn closing_saves_what_is_written_and_so_does_leaving_the_tasks(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno"]);
    open(&mut app, "Uno");
    write(&mut app, "detail-note", "al cerrar");
    click(&mut app, "detail-close");
    assert_eq!(task(&mut app, "Uno").note, "al cerrar");

    // Also closing the window, before anything was confirmed.
    open(&mut app, "Uno");
    write(&mut app, "detail-title", "Dos");
    app.cx.update(|window, cx| {
        app.view
            .update(cx, |view, cx| view.request_close(window, cx));
    });
    app.frame();
    assert_eq!(stored(&tmp, "Dos").note, "al cerrar");

    write(&mut app, "detail-title", "Uno");
    write(&mut app, "date-input", "mañana");
    click(&mut app, "nav-home");
    click(&mut app, "nav-tasks");
    assert!(!app.present("detail"));
    let due = task(&mut app, "Uno").due.expect("a date");
    assert_eq!(due.date, date(12, 13));
}

#[gpui_kit::test]
fn the_date_and_the_time_show_in_the_row_and_go_together(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    {
        let mut app = on_tasks(cx, &tmp, "es", WIDE);
        add_all(&mut app, &["Uno", "Dos"]);
        open(&mut app, "Uno");
        write(&mut app, "date-input", "vie");
        key(&mut app, "enter");
        let due = task(&mut app, "Uno").due.expect("a date");
        assert_eq!((due.date, due.time), (date(12, 18), None));
        let uno = row(&mut app, "Uno");
        assert_eq!(app.label(uno.clone()), "Uno, vie 2026-12-18");

        write(&mut app, "time-input", "21:30");
        key(&mut app, "enter");
        let time = Time::constant(21, 30, 0, 0);
        assert_eq!(task(&mut app, "Uno").due.unwrap().time, Some(time));
        assert_eq!(app.label(uno.clone()), "Uno, vie 2026-12-18 · 21:30");

        // From the calendar; the time stays.
        click(&mut app, "date-calendar");
        key(&mut app, "right");
        key(&mut app, "enter");
        let due = task(&mut app, "Uno").due.unwrap();
        assert_eq!((due.date, due.time), (date(12, 19), Some(time)));
        assert!(app.present("detail"));

        // Esc in the calendar closes only the calendar.
        click(&mut app, "date-calendar");
        key(&mut app, "escape");
        assert!(!app.present("calendar"));
        assert!(app.present("detail"));

        // Without a date there is no time.
        write(&mut app, "date-input", "");
        key(&mut app, "enter");
        assert_eq!(task(&mut app, "Uno").due, None);
        assert_eq!(app.label(uno), "Uno");

        write(&mut app, "date-input", "hoy");
        key(&mut app, "enter");
        assert_eq!(task(&mut app, "Uno").due.unwrap().time, None);
    }
    let due = stored(&tmp, "Uno").due.expect("kept");
    assert_eq!((due.date, due.time), (date(12, 12), None));
}

#[gpui_kit::test]
fn a_past_date_is_told_in_the_row_and_the_day_changes_at_midnight(cx: &mut TestAppContext) {
    for (locale, today, overdue) in [("es", "hoy", "atrasada"), ("en-US", "today", "overdue")] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = on_tasks(cx, &tmp, locale, WIDE);
        add_all(&mut app, &["Uno"]);
        open(&mut app, "Uno");
        write(&mut app, "date-input", "2026-12-12");
        key(&mut app, "enter");
        let uno = row(&mut app, "Uno");
        assert_eq!(app.label(uno.clone()), format!("Uno, {today}"));
        assert!(!app.present("row-overdue"));

        app.time.set(Moment::new(2026, 12, 13, 0, 0, 0).unwrap());
        app.pass(60 * SECOND);
        let said = app.label(uno.clone());
        assert!(said.ends_with(&format!("2026-12-12, {overdue}")), "{said}");
        assert!(app.present("row-overdue"));
        // The calendar knows the new day.
        click(&mut app, "date-calendar");
        assert!(app.label("day-2026-12-13").contains(today_in(locale)));
    }
}

fn today_in(locale: &str) -> &'static str {
    if locale == "es" { "hoy" } else { "today" }
}

#[gpui_kit::test]
fn the_marks_are_toggles_and_icons_in_the_row_and_the_box_completes(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        {
            let mut app = on_tasks(cx, &tmp, locale, WIDE);
            add_all(&mut app, &["Uno"]);
            open(&mut app, "Uno");
            click(&mut app, "detail-urgent");
            click(&mut app, "detail-important");
            assert_eq!(app.label("row-urgent"), text::urgent(language));
            assert_eq!(app.label("row-important"), text::important(language));
            app.cx.update(|window, _| {
                assert_eq!(window.find("detail-urgent").checked(), Some(true));
                assert_eq!(window.find("row-urgent").role(), Some(Role::Image));
            });
            let uno = row(&mut app, "Uno");
            let said = app.label(uno);
            assert_eq!(
                said,
                text::task_row_name(language, "Uno", None, None, None, (true, true), None)
            );
            click(&mut app, "detail-urgent");
            assert!(!app.present("row-urgent"));
            assert!(app.present("row-important"));

            click(&mut app, "detail-completed");
            assert_eq!(titles(&mut app, true), ["Uno"]);
            assert!(app.present("detail"), "the detail stays");
        }
        let kept = stored(&tmp, "Uno");
        assert!(kept.important && !kept.urgent && kept.completed_at.is_some());
    }
}

#[gpui_kit::test]
fn deleting_asks_first_and_the_focus_goes_to_the_next_row(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    {
        let mut app = on_tasks(cx, &tmp, "es", WIDE);
        add_all(&mut app, &["Uno", "Dos", "Tres"]);
        open(&mut app, "Dos");
        click(&mut app, "detail-delete");
        assert_eq!(app.label("detail-confirm"), "¿Eliminar la tarea?");
        assert!(has_focus(&mut app, "delete-cancel"));
        click(&mut app, "delete-cancel");
        assert!(!app.present("detail-confirm"));
        assert!(has_focus(&mut app, "detail-delete"));
        key(&mut app, "enter");
        key(&mut app, "escape");
        assert!(!app.present("detail-confirm"));
        assert!(app.present("detail"), "Esc closed only the question");
        assert_eq!(titles(&mut app, false), ["Uno", "Dos", "Tres"]);

        click(&mut app, "detail-delete");
        click(&mut app, "delete-confirm");
        assert_eq!(titles(&mut app, false), ["Uno", "Tres"]);
        assert!(!app.present("detail"));
        assert!(!app.present("notice"));
        let tres = row(&mut app, "Tres");
        assert!(has_focus(&mut app, tres));

        // The last one: the one before.
        open(&mut app, "Tres");
        click(&mut app, "detail-delete");
        click(&mut app, "delete-confirm");
        let uno = row(&mut app, "Uno");
        assert!(has_focus(&mut app, uno));

        // None left: the field, also with a date typed and not confirmed.
        open(&mut app, "Uno");
        write(&mut app, "date-input", "hoy");
        click(&mut app, "detail-delete");
        click(&mut app, "delete-confirm");
        assert!(titles(&mut app, false).is_empty());
        assert!(typing(&mut app));
        assert!(!app.present("notice"));
    }
    let mut session = Session::start(dirs(&tmp), Some("es".into()));
    session.go_to(Section::Tasks(TaskList::Inbox));
    assert!(session.tasks().is_empty());
}

#[gpui_kit::test]
fn beside_the_list_when_wide_and_in_its_place_when_narrow(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno"]);
    open(&mut app, "Uno");
    app.cx.update(|window, _| {
        let detail = window.find("detail").bounds();
        let list = window.find("tasks-list").bounds();
        assert_eq!(detail.size.width, px(360.));
        assert!(list.right() <= detail.left());
        assert!(window.try_find("detail-back").is_none());
    });

    app.cx.simulate_resize(window_size(NARROW.0, NARROW.1));
    app.frame();
    assert!(!app.present("tasks-list"));
    assert!(!app.present("task-new"));
    assert_eq!(app.label("detail-back"), "Volver a Entrada");
    app.cx.update(|window, _| {
        assert!(window.find("detail").bounds().size.width > px(360.));
    });
    click(&mut app, "detail-back");
    assert!(!app.present("detail"));
    let uno = row(&mut app, "Uno");
    assert!(has_focus(&mut app, uno.clone()));
    // With the keyboard it opens on the same screen and comes back to the row.
    key(&mut app, "enter");
    assert!(has_focus(&mut app, "detail"));
    key(&mut app, "escape");
    assert!(has_focus(&mut app, uno));
}

#[gpui_kit::test]
fn changes_in_the_detail_are_published(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    {
        let mut before = Session::start(dirs(&tmp), None);
        before.create(&tmp.path().join("ws").join("Mine"));
        assert!(before.add_task("Uno"));
    }
    let spy = Spy::default();
    let mut app = launch(cx, dirs(&tmp), "es", &spy, WIDE);
    app.pass(PUBLISH_DELAY + SECOND);
    key(&mut app, "ctrl-2");
    let before = spy.started().len();
    open(&mut app, "Uno");
    click(&mut app, "detail-note");
    click(&mut app, "detail-close");
    app.pass(PUBLISH_DELAY + SECOND);
    assert_eq!(spy.started().len(), before, "nothing changed");
    open(&mut app, "Uno");
    let mut published = before;
    let mut one_more = |app: &mut Started, what: &str| {
        app.pass(PUBLISH_DELAY + SECOND);
        published += 1;
        assert_eq!(spy.started().len(), published, "{what}");
    };
    click(&mut app, "detail-urgent");
    one_more(&mut app, "urgent");
    write(&mut app, "detail-title", "Dos");
    key(&mut app, "enter");
    one_more(&mut app, "title");
    write(&mut app, "detail-note", "nota");
    leave(&mut app);
    // Leaving also completes and takes it back, in the same wait.
    one_more(&mut app, "note");
    write(&mut app, "date-input", "hoy");
    key(&mut app, "enter");
    one_more(&mut app, "date");
    click(&mut app, "detail-delete");
    click(&mut app, "delete-confirm");
    one_more(&mut app, "delete");
}

#[gpui_kit::test]
fn a_change_that_cannot_be_saved_is_told_and_the_detail_keeps_what_is_stored(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno"]);
    open(&mut app, "Uno");
    // A folder where the lock of the database goes: no change can be made.
    let workspaces = tmp.path().join("data").join("workspaces");
    let own = std::fs::read_dir(workspaces)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let lock = own.join("apply.lock");
    let _ = std::fs::remove_file(&lock);
    std::fs::create_dir(&lock).unwrap();

    click(&mut app, "detail-urgent");
    write(&mut app, "date-input", "hoy");
    key(&mut app, "enter");
    write(&mut app, "detail-title", "Otro");
    key(&mut app, "enter");
    assert!(
        app.label("notice")
            .starts_with("No se pudo guardar la tarea")
    );
    let kept = task(&mut app, "Uno");
    assert!(!kept.urgent && kept.due.is_none());
    app.cx.update(|window, _| {
        assert_eq!(window.find("detail-urgent").checked(), Some(false));
        assert!(window.try_find("date-read").is_none());
    });
    let shown = app.view.read_with(app.cx, |v, cx| v.detail_title(cx));
    assert_eq!(shown.as_deref(), Some("Uno"));
}

/// The close button of the title bar: what is asked and, if it can close now, the window gone
/// in the same update, so nothing left for later runs.
fn close_from_the_title_bar(app: &mut Started) {
    let view = app.view.clone();
    app.cx.update(|window, cx| {
        if view.update(cx, |view, cx| view.request_close(window, cx)) {
            window.remove_window();
        }
    });
    app.cx.executor().advance_clock(5 * SECOND);
    app.cx.run_until_parked();
    assert!(app.cx.windows().is_empty());
}

#[gpui_kit::test]
fn what_is_written_and_not_confirmed_is_saved_and_published_on_closing(cx: &mut TestAppContext) {
    let due = Due {
        date: date(12, 20),
        time: Some(Time::constant(9, 0, 0, 0)),
    };
    type Check = fn(&Task);
    let cases: [(&str, &str, Check); 4] = [
        ("time-input", "", |task| {
            let due = task.due.expect("the date stays");
            assert_eq!((due.date, due.time), (date(12, 20), None));
        }),
        ("date-input", "", |task| assert_eq!(task.due, None)),
        ("detail-title", "Dos", |task| assert_eq!(task.title, "Dos")),
        ("detail-note", "nota", |task| assert_eq!(task.note, "nota")),
    ];
    for (field, typed, check) in cases {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("ws").join("Mine");
        {
            let mut before = Session::start(dirs(&tmp), None);
            before.create(&root);
            assert!(before.add_task("Uno"));
            before.go_to(Section::Tasks(TaskList::Inbox));
            let id = before.tasks()[0].id;
            before.update_task(&id, TaskChange::Due(Some(due)));
        }
        let spy = Spy::default();
        let mut app = launch(cx, dirs(&tmp), "es", &spy, WIDE);
        app.pass(PUBLISH_DELAY + SECOND);
        key(&mut app, "ctrl-2");
        open(&mut app, "Uno");
        write(&mut app, field, typed);
        close_from_the_title_bar(&mut app);

        let mut here = Session::start(dirs(&tmp), Some("es".into()));
        here.go_to(Section::Tasks(TaskList::Inbox));
        check(&here.tasks()[0]);
        assert!(!here.is_dirty(), "{field}: left to publish");
        // What another computer finds in the folder.
        let mut there = open_on(&machine(tmp.path(), "other"), &root);
        there.go_to(Section::Tasks(TaskList::Inbox));
        check(&there.tasks()[0]);
    }
}

#[gpui_kit::test]
fn a_completed_task_is_not_told_as_late(cx: &mut TestAppContext) {
    for (locale, overdue) in [("es", "atrasada"), ("en-US", "overdue")] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = on_tasks(cx, &tmp, locale, WIDE);
        add_all(&mut app, &["Uno"]);
        open(&mut app, "Uno");
        write(&mut app, "date-input", "2026-12-01");
        key(&mut app, "enter");
        let uno = row(&mut app, "Uno");
        assert!(app.present("row-overdue"));
        assert!(app.label(uno.clone()).ends_with(overdue));

        click(&mut app, "detail-completed");
        click(&mut app, "tasks-completed-toggle");
        assert!(!app.present("row-overdue"));
        let said = app.label(uno);
        assert!(said.ends_with("2026-12-01"), "{said}");
    }
}

/// Draws only what the application asks to draw, as the window does while nothing happens.
/// `frame` would draw once more and hide a height that is a frame behind.
fn settle(app: &mut Started) {
    app.cx.run_until_parked();
    while app.cx.update(|window, cx| window.simulate_next_frame(cx)) > 0 {
        app.cx.run_until_parked();
    }
}

fn title_height(app: &mut Started) -> f32 {
    app.cx
        .update(|window, _| f32::from(window.find("detail-title").bounds().size.height))
}

#[gpui_kit::test]
fn the_title_shows_all_its_lines_whatever_changes_its_width(cx: &mut TestAppContext) {
    // Two lines beside the list, one where the detail takes the whole window.
    const TWO: &str = "Comprar tierra para el limonero";
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno", TWO]);
    let (uno, two) = (row(&mut app, "Uno"), row(&mut app, TWO));
    let line = TEXT_DETAIL_TITLE * 1.3;

    app.click(uno.clone());
    settle(&mut app);
    let one_line = title_height(&mut app);

    // Another task takes the detail, and then it is opened from closed.
    app.click(two.clone());
    settle(&mut app);
    let two_lines = title_height(&mut app);
    assert!(two_lines >= one_line + line - 1., "{two_lines} {one_line}");
    app.press("escape");
    settle(&mut app);
    // Opened with nothing else that would draw again, such as the pointer over the row.
    let id = task(&mut app, TWO).id;
    app.cx.update(|window, cx| {
        app.view
            .update(cx, |view, cx| view.open_detail(id, window, cx))
    });
    settle(&mut app);
    assert_eq!(title_height(&mut app), two_lines, "opened");

    // In place of the list the box is wider, and beside it narrow again.
    app.cx.simulate_resize(window_size(NARROW.0, NARROW.1));
    settle(&mut app);
    assert_eq!(title_height(&mut app), one_line, "wider");
    app.cx.simulate_resize(window_size(WIDE.0, WIDE.1));
    settle(&mut app);
    assert_eq!(title_height(&mut app), two_lines, "narrower");
}

/// Types at the cursor of the field that has the focus.
fn type_on(app: &mut Started, text: &str) {
    app.cx.update(|window, cx| window.input(text, cx));
    app.frame();
}

fn open_one<'a>(cx: &'a mut TestAppContext, tmp: &tempfile::TempDir) -> Started<'a> {
    let mut app = on_tasks(cx, tmp, "es", WIDE);
    add_all(&mut app, &["Uno"]);
    open(&mut app, "Uno");
    app
}

#[gpui_kit::test]
fn switching_windows_leaves_the_title_as_it_is_being_written(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = open_one(cx, &tmp);
    write(&mut app, "detail-title", "Comprar ");
    switch_windows(&mut app);
    type_on(&mut app, "tierra");
    key(&mut app, "enter");
    assert_eq!(titles(&mut app, false), ["Comprar tierra"]);
    // Emptied to be written again, the one before does not come back under the cursor.
    write(&mut app, "detail-title", "");
    switch_windows(&mut app);
    type_on(&mut app, "Abono");
    key(&mut app, "enter");
    assert_eq!(titles(&mut app, false), ["Abono"]);
}

#[gpui_kit::test]
fn switching_windows_leaves_the_note_as_it_is_being_written(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = open_one(cx, &tmp);
    write(&mut app, "detail-note", "una ");
    switch_windows(&mut app);
    type_on(&mut app, "bolsa");
    leave(&mut app);
    assert_eq!(task(&mut app, "Uno").note, "una bolsa");
}

#[gpui_kit::test]
fn switching_windows_does_not_confirm_a_date_half_written(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = open_one(cx, &tmp);
    write(&mut app, "date-input", "vie");
    switch_windows(&mut app);
    assert_eq!(task(&mut app, "Uno").due, None);
    type_on(&mut app, "rnes");
    key(&mut app, "enter");
    assert_eq!(
        task(&mut app, "Uno").due.expect("a date").date,
        date(12, 18)
    );
}

#[gpui_kit::test]
fn switching_windows_does_not_confirm_a_time_half_written(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = open_one(cx, &tmp);
    write(&mut app, "date-input", "vie");
    key(&mut app, "enter");
    write(&mut app, "time-input", "2");
    switch_windows(&mut app);
    type_on(&mut app, "1");
    key(&mut app, "enter");
    let time = task(&mut app, "Uno").due.expect("a date").time;
    assert_eq!(time, Some(Time::constant(21, 0, 0, 0)));
}
