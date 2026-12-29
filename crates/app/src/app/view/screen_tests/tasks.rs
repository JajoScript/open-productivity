// SPDX-License-Identifier: GPL-3.0-or-later

//! The inbox of the tasks: writing them, completing them and taking it back, with the pointer
//! and the keyboard, what the list shows, and that they are still there and go to the folder.

use gpui_kit::{ClipboardItem, Role};
use open_productivity_core::TaskId;

use super::sync::{SECOND, Spy, launch};
use super::*;
use crate::design::scale::CHECK_ROW;
use crate::screens::tasks::list::{box_id, row_id};
use crate::state::{Section, TaskList};

/// A workspace open on its tasks.
pub(super) fn on_tasks<'a>(
    cx: &'a mut TestAppContext,
    tmp: &tempfile::TempDir,
    locale: &str,
    window: (f32, f32),
) -> Started<'a> {
    let mut app = start(
        cx,
        tmp,
        locale,
        Some("Mine"),
        window_size(window.0, window.1),
    );
    app.press("ctrl-2");
    app.frame();
    app
}

/// Writes in the field and presses Enter.
pub(super) fn add(app: &mut Started, title: &str) {
    app.click("task-new");
    app.cx.update(|window, cx| {
        window.input(title, cx);
        window.press("enter", cx);
    });
    app.frame();
}

pub(super) fn add_all(app: &mut Started, titles: &[&str]) {
    for title in titles {
        add(app, title);
    }
}

pub(super) fn row(app: &mut Started, title: &str) -> ElementId {
    let id: TaskId = app.view.read_with(app.cx, |v, _| {
        v.session
            .tasks()
            .iter()
            .find(|task| task.title == title)
            .unwrap_or_else(|| panic!("no task {title:?}"))
            .id
    });
    row_id(id)
}

/// The box of the row, which completes without opening.
pub(super) fn mark(app: &mut Started, title: &str) -> ElementId {
    let id: TaskId = app.view.read_with(app.cx, |v, _| {
        v.session
            .tasks()
            .iter()
            .find(|task| task.title == title)
            .unwrap_or_else(|| panic!("no task {title:?}"))
            .id
    });
    box_id(id)
}

/// The titles of the tasks, pending or completed, in the order of the list.
pub(super) fn titles(app: &mut Started, completed: bool) -> Vec<String> {
    app.view.read_with(app.cx, |v, _| {
        v.session
            .tasks()
            .iter()
            .filter(|task| task.completed_at.is_some() == completed)
            .map(|task| task.title.clone())
            .collect()
    })
}

pub(super) fn checked(app: &mut Started, title: &str) -> Option<bool> {
    let id = mark(app, title);
    app.cx.update(|window, _| window.find(id).checked())
}

pub(super) fn has_focus(app: &mut Started, id: impl Into<ElementId>) -> bool {
    let id = id.into();
    app.cx
        .update(|window, _| window.find(id).focused() == Some(true))
}

/// The field has the focus; the input of the library does not say so as an element.
pub(super) fn typing(app: &mut Started) -> bool {
    let input = app.view.read_with(app.cx, |v, _| v.task_input.clone());
    app.cx.update(|window, cx| {
        use gpui_kit::Focusable as _;
        input.focus_handle(cx).is_focused(window)
    })
}

fn value(app: &mut Started) -> String {
    let input = app.view.read_with(app.cx, |v, _| v.task_input.clone());
    input.read_with(app.cx, |input, _| input.value().to_string())
}

pub(super) fn key(app: &mut Started, key: &str) {
    app.press(key);
    app.frame();
}

pub(super) fn click(app: &mut Started, id: impl Into<ElementId>) {
    app.click(id);
    app.frame();
}

#[gpui_kit::test]
fn the_inbox_is_empty_and_invites_to_write_in_both_languages(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = on_tasks(cx, &tmp, locale, BIG);
        assert_eq!(
            app.label("tasks-title"),
            text::list_title(language, TaskList::Inbox)
        );
        assert_eq!(
            app.label("tasks-count"),
            text::pending_with_shortcut(language, 0, TaskList::Inbox)
        );
        app.cx.update(|window, _| {
            assert_eq!(
                window
                    .find_by_label(&text::list_name(language, TaskList::Inbox, Some(0)))
                    .selected(),
                Some(true)
            );
            assert!(window.find("tasks-empty").visible());
            assert!(window.find("task-new").visible());
            assert!(window.try_find("tasks-pending").is_none());
            assert!(window.try_find("tasks-completed-toggle").is_none());
        });
    }
}

#[gpui_kit::test]
fn enter_adds_the_task_and_leaves_the_field_ready(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", BIG);
    add(&mut app, "  Comprar tierra  ");
    assert_eq!(value(&mut app), "");
    assert!(typing(&mut app));
    // Without touching the field again.
    app.cx.update(|window, cx| {
        window.input("Renovar el pase", cx);
        window.press("enter", cx);
    });
    app.frame();
    assert_eq!(
        titles(&mut app, false),
        ["Comprar tierra", "Renovar el pase"]
    );
    assert_eq!(app.label("tasks-count"), "2 pendientes · Ctrl+2");
    let (first, second) = (
        row(&mut app, "Comprar tierra"),
        row(&mut app, "Renovar el pase"),
    );
    let first_box = mark(&mut app, "Comprar tierra");
    app.cx.update(|window, _| {
        assert!(window.try_find("tasks-empty").is_none());
        assert!(window.find(first.clone()).bounds().bottom() <= window.find(second).bounds().top());
        assert_eq!(
            window.find(first.clone()).label().unwrap(),
            "Comprar tierra"
        );
        assert_eq!(window.find(first_box.clone()).checked(), Some(false));
        assert_eq!(window.find_all_by_role(Role::CheckBox).len(), 2);
    });
}

#[gpui_kit::test]
fn an_empty_title_adds_nothing_and_says_nothing(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", BIG);
    add(&mut app, "");
    add(&mut app, "    ");
    assert!(titles(&mut app, false).is_empty());
    assert!(app.present("tasks-empty"));
    assert!(!app.present("notice"));
}

#[gpui_kit::test]
fn a_click_completes_and_takes_back_and_the_task_returns_to_its_place(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", BIG);
    add_all(&mut app, &["Uno", "Dos", "Tres"]);
    let dos = row(&mut app, "Dos");
    let dos_box = mark(&mut app, "Dos");
    click(&mut app, dos_box.clone());
    assert_eq!(titles(&mut app, false), ["Uno", "Tres"]);
    assert_eq!(titles(&mut app, true), ["Dos"]);
    assert_eq!(app.label("tasks-count"), "2 pendientes · Ctrl+2");
    // Closed, with its number: the row is not there.
    assert_eq!(app.label("tasks-completed-toggle"), "Completadas (1)");
    assert!(!app.present(dos.clone()));
    assert!(!app.present("tasks-completed"));

    click(&mut app, "tasks-completed-toggle");
    assert!(app.present("tasks-completed"));
    assert_eq!(checked(&mut app, "Dos"), Some(true));
    click(&mut app, dos_box);
    assert_eq!(titles(&mut app, false), ["Uno", "Dos", "Tres"]);
    assert!(!app.present("detail"));
    assert_eq!(checked(&mut app, "Dos"), Some(false));
    // With none completed the section is gone.
    assert!(!app.present("tasks-completed-toggle"));
}

#[gpui_kit::test]
fn space_completes_and_the_focus_goes_to_the_next_row(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", BIG);
    add_all(&mut app, &["Uno", "Dos", "Tres"]);
    let (uno, dos, tres) = (
        row(&mut app, "Uno"),
        row(&mut app, "Dos"),
        row(&mut app, "Tres"),
    );
    key(&mut app, "tab");
    key(&mut app, "tab");
    assert!(has_focus(&mut app, uno.clone()));
    key(&mut app, "space");
    assert_eq!(titles(&mut app, true), ["Uno"]);
    assert!(has_focus(&mut app, dos.clone()));
    key(&mut app, "down");
    assert!(has_focus(&mut app, tres.clone()));
    // The last one: the focus goes to the one before.
    key(&mut app, "space");
    assert!(has_focus(&mut app, dos.clone()));
    // None left and the completed closed: back to the field.
    key(&mut app, "space");
    assert!(titles(&mut app, false).is_empty());
    assert!(typing(&mut app));

    // The header opens with the keyboard, and a task is taken back with it.
    key(&mut app, "tab");
    assert!(has_focus(&mut app, "tasks-completed-toggle"));
    key(&mut app, "enter");
    key(&mut app, "tab");
    key(&mut app, "tab");
    assert!(has_focus(&mut app, uno.clone()));
    key(&mut app, "space");
    assert_eq!(titles(&mut app, false), ["Uno"]);
    assert!(has_focus(&mut app, dos.clone()));
    key(&mut app, "space");
    key(&mut app, "space");
    assert_eq!(titles(&mut app, false), ["Uno", "Dos", "Tres"]);
}

#[gpui_kit::test]
fn tab_goes_from_the_field_to_the_rows_and_the_arrows_move_between_them(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", BIG);
    add_all(&mut app, &["Uno", "Dos", "Tres"]);
    let tres = row(&mut app, "Tres");
    let tres_box = mark(&mut app, "Tres");
    click(&mut app, tres_box);
    click(&mut app, "task-new");
    let (uno, dos) = (row(&mut app, "Uno"), row(&mut app, "Dos"));
    let uno_box = mark(&mut app, "Uno");
    key(&mut app, "tab");
    assert!(has_focus(&mut app, uno_box));
    key(&mut app, "tab");
    assert!(has_focus(&mut app, uno.clone()));
    key(&mut app, "up");
    assert!(has_focus(&mut app, uno.clone()));
    key(&mut app, "down");
    assert!(has_focus(&mut app, dos.clone()));
    // Closed, the completed are not walked into.
    key(&mut app, "down");
    assert!(has_focus(&mut app, dos.clone()));
    key(&mut app, "tab");
    assert!(has_focus(&mut app, "tasks-completed-toggle"));
    key(&mut app, "space");
    key(&mut app, "shift-tab");
    assert!(has_focus(&mut app, dos.clone()));
    key(&mut app, "down");
    assert!(has_focus(&mut app, tres));
    key(&mut app, "up");
    assert!(has_focus(&mut app, dos));
}

#[gpui_kit::test]
fn a_row_is_a_box_that_completes_and_a_button_that_opens(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = on_tasks(cx, &tmp, locale, BIG);
        add_all(&mut app, &["Uno", "Dos"]);
        let (uno, dos) = (row(&mut app, "Uno"), row(&mut app, "Dos"));
        let (uno_box, dos_box) = (mark(&mut app, "Uno"), mark(&mut app, "Dos"));
        assert_eq!(
            app.label(uno_box.clone()),
            text::complete_task(language, "Uno")
        );
        assert_eq!(app.label(uno.clone()), "Uno");
        app.cx.update(|window, _| {
            assert_eq!(window.find(uno_box.clone()).role(), Some(Role::CheckBox));
            assert_eq!(window.find(uno.clone()).role(), Some(Role::Button));
        });
        app.cx.simulate_accessibility_activation();
        app.cx.run_until_parked();
        app.frame();
        let tree = a11y_tree(&mut app);
        assert_in_tree(
            &tree,
            &[&text::complete_task(language, "Uno"), "Uno"],
            "tasks",
        );

        // The arrows stay on the control the focus is on.
        key(&mut app, "tab");
        assert!(has_focus(&mut app, uno_box.clone()));
        key(&mut app, "down");
        assert!(has_focus(&mut app, dos_box.clone()));
        key(&mut app, "up");
        key(&mut app, "tab");
        assert!(has_focus(&mut app, uno.clone()));
        key(&mut app, "down");
        assert!(has_focus(&mut app, dos.clone()));
        key(&mut app, "shift-tab");
        assert!(has_focus(&mut app, dos_box.clone()));

        // Enter and Space check the box, without opening, and the focus goes to the box
        // that is left.
        key(&mut app, "enter");
        assert_eq!(titles(&mut app, true), ["Dos"]);
        assert!(!app.present("detail"));
        assert!(has_focus(&mut app, uno_box.clone()));

        key(&mut app, "tab");
        key(&mut app, "enter");
        assert!(app.present("detail"));
        key(&mut app, "escape");

        // The space below and left of the box is of the row: it opens.
        let at = app.cx.update(|window, _| {
            let row = window.find(uno.clone()).bounds();
            let mark = window.find(uno_box.clone()).bounds();
            point(mark.left() - px(2.), row.bottom() - px(2.))
        });
        app.cx.simulate_click(at, Default::default());
        app.frame();
        assert!(app.present("detail"));
        assert_eq!(titles(&mut app, false), ["Uno"]);
    }
}

#[gpui_kit::test]
fn a_long_title_wraps_inside_its_row(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", (560., 760.));
    let words = "Revisar el contrato del arriendo antes de firmarlo y anotar las preguntas";
    let word = "x".repeat(200);
    add_all(&mut app, &["Corta", words, &word]);
    let short = row(&mut app, "Corta");
    for title in [words, word.as_str()] {
        let id = row(&mut app, title);
        app.cx.update(|window, _| {
            let list = window.find("tasks-list").bounds();
            let long = window.find(id).bounds();
            let short = window.find(short.clone()).bounds();
            assert!(long.size.height > short.size.height, "{long:?}");
            assert!(long.left() >= list.left() && long.right() <= list.right());
            assert_eq!(long.size.width, short.size.width);
        });
    }
}

#[gpui_kit::test]
fn the_list_scrolls_and_the_header_and_the_field_stay(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", SMALL);
    let names: Vec<String> = (1..=12).map(|i| format!("Tarea {i}")).collect();
    for name in &names {
        add(&mut app, name);
    }
    app.frame();
    let last = row(&mut app, "Tarea 12");
    let first = row(&mut app, "Tarea 1");
    // The one just written is in view.
    let (field, header) = app.cx.update(|window, _| {
        let list = window.find("tasks-list").bounds();
        assert!(window.find(last.clone()).bounds().bottom() <= list.bottom());
        assert!(window.find(first.clone()).bounds().top() < list.top());
        (
            window.find("task-field").bounds(),
            window.find("tasks-header").bounds(),
        )
    });
    app.cx.update(|window, cx| {
        window.scroll(
            "tasks-list",
            ScrollDelta::Pixels(point(px(0.), px(2000.))),
            cx,
        );
    });
    app.frame();
    app.cx.update(|window, _| {
        let list = window.find("tasks-list").bounds();
        assert!(window.find(first.clone()).bounds().top() >= list.top());
        assert_eq!(window.find("task-field").bounds(), field);
        assert_eq!(window.find("tasks-header").bounds(), header);
    });
    // The keyboard brings the row it reaches into view.
    click(&mut app, "task-new");
    key(&mut app, "tab");
    for _ in 1..names.len() {
        key(&mut app, "down");
    }
    app.frame();
    app.cx.update(|window, _| {
        let list = window.find("tasks-list").bounds();
        let row = window.find(last.clone()).bounds();
        assert!(row.top() >= list.top() && row.bottom() <= list.bottom());
    });
}

#[gpui_kit::test]
fn the_tasks_are_there_when_the_application_is_opened_again(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    {
        let mut app = on_tasks(cx, &tmp, "es", BIG);
        add_all(&mut app, &["Uno", "Dos"]);
        let uno = mark(&mut app, "Uno");
        click(&mut app, uno);
    }
    let mut session = Session::start(dirs(&tmp), Some("es".into()));
    assert_eq!(session.section, Section::Home);
    session.go_to(Section::Tasks(TaskList::Inbox));
    let found: Vec<(&str, bool)> = session
        .tasks()
        .iter()
        .map(|t| (t.title.as_str(), t.completed_at.is_some()))
        .collect();
    assert_eq!(found, [("Dos", false), ("Uno", true)]);
}

#[gpui_kit::test]
fn several_changes_in_a_row_are_published_once(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    Session::start(dirs(&tmp), None).create(&tmp.path().join("ws").join("Mine"));
    let spy = Spy::default();
    let mut app = launch(cx, dirs(&tmp), "es", &spy, BIG);
    app.pass(PUBLISH_DELAY + SECOND);
    let before = spy.started().len();
    key(&mut app, "ctrl-2");
    add_all(&mut app, &["Uno", "Dos"]);
    let uno = mark(&mut app, "Uno");
    click(&mut app, uno);
    assert_eq!(spy.started().len(), before, "not on every change");
    app.pass(PUBLISH_DELAY + SECOND);
    assert_eq!(spy.started().len(), before + 1);
}

/// Scrolls the list to its end.
pub(super) fn scroll_to_end(app: &mut Started) {
    app.frame();
    let scroll = app.view.read_with(app.cx, |v, _| v.task_scroll.clone());
    let end = scroll.max_offset().y;
    scroll.set_offset(gpui_kit::point(px(0.), -end));
    app.frame();
}

/// Puts the notice at the bottom away, as the person does or as time does.
pub(super) fn dismiss_notice(app: &mut Started) {
    app.view.update(app.cx, |v, cx| {
        v.session.dismiss_toast();
        cx.notify();
    });
    app.frame();
}

#[gpui_kit::test]
fn completing_and_taking_back_are_published_on_their_own(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    {
        let mut before = Session::start(dirs(&tmp), None);
        before.create(&tmp.path().join("ws").join("Mine"));
        assert!(before.add_task("Uno"));
    }
    let spy = Spy::default();
    let mut app = launch(cx, dirs(&tmp), "es", &spy, BIG);
    app.pass(PUBLISH_DELAY + SECOND);
    key(&mut app, "ctrl-2");
    let uno = mark(&mut app, "Uno");
    for completed in [true, false] {
        let before = spy.started().len();
        click(&mut app, uno.clone());
        assert_eq!(titles(&mut app, completed), ["Uno"]);
        app.pass(PUBLISH_DELAY + SECOND);
        assert_eq!(spy.started().len(), before + 1, "completed: {completed}");
        if completed {
            // At the bottom of an empty list the notice covers the row of the completed.
            dismiss_notice(&mut app);
            click(&mut app, "tasks-completed-toggle");
            // Under the picture, the rows of the completed are below the window.
            scroll_to_end(&mut app);
        }
    }
}

#[gpui_kit::test]
fn a_pasted_text_of_several_lines_is_saved_in_one_with_its_words_apart(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", BIG);
    click(&mut app, "task-new");
    app.cx.update(|_, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(
            "comprar pan\nllamar\r\nfin".into(),
        ));
    });
    key(&mut app, "secondary-v");
    assert_eq!(value(&mut app), "comprar pan llamar fin");
    key(&mut app, "enter");
    assert_eq!(titles(&mut app, false), ["comprar pan llamar fin"]);
}

fn fail_to_read(app: &mut Started) {
    app.view.clone().update(app.cx, |v, cx| {
        v.session.finish_task_read(Err("broken".into()));
        cx.notify();
    });
    app.frame();
}

#[gpui_kit::test]
fn tasks_that_cannot_be_read_are_not_shown_as_none(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = on_tasks(cx, &tmp, locale, BIG);
        fail_to_read(&mut app);
        assert_eq!(app.label("tasks-unknown"), text::tasks_unknown(language));
        assert!(app.present("notice"));
        assert!(!app.present("tasks-count"));
        assert!(!app.present("tasks-empty"));
        // The next read that works puts the screen back.
        click(&mut app, "nav-home");
        click(&mut app, "nav-tasks");
        assert!(app.present("tasks-empty"));
        assert!(app.present("tasks-count"));
        assert!(!app.present("tasks-unknown"));
        assert!(!app.present("notice"));
    }
}

#[gpui_kit::test]
fn a_failed_read_keeps_what_was_read_before(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", BIG);
    add(&mut app, "Uno");
    fail_to_read(&mut app);
    assert_eq!(titles(&mut app, false), ["Uno"]);
    assert!(app.present("tasks-pending"));
    assert_eq!(app.label("tasks-count"), "1 pendiente · Ctrl+2");
    assert!(!app.present("tasks-unknown"));
    assert!(
        app.label("notice")
            .starts_with("No se pudieron leer las tareas")
    );
}

/// A folder where the lock of the database goes: no change can be made until it is removed.
pub(super) fn block_saving(tmp: &tempfile::TempDir) -> std::path::PathBuf {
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
    lock
}

/// The window loses the focus of the system, as with Alt+Tab, and gets it back.
pub(super) fn switch_windows(app: &mut Started) {
    app.cx.deactivate_window();
    app.frame();
    app.cx.update(|window, _| window.activate_window());
    app.cx.run_until_parked();
    app.frame();
}

#[gpui_kit::test]
fn a_task_that_cannot_be_saved_is_told_and_the_text_stays(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", BIG);
    let lock = block_saving(&tmp);
    add(&mut app, "Uno");
    assert_eq!(value(&mut app), "Uno");
    assert!(titles(&mut app, false).is_empty());
    assert!(
        app.label("notice")
            .starts_with("No se pudo guardar la tarea")
    );
    // Once it can be saved, the notice goes.
    std::fs::remove_dir(&lock).unwrap();
    key(&mut app, "enter");
    assert_eq!(titles(&mut app, false), ["Uno"]);
    assert!(!app.present("notice"));
}

/// Whether the line is around the control, with its 2 px of space and its 2 px of width
/// outside its edge.
fn line_is_around(app: &mut Started, control: impl Into<ElementId>) -> bool {
    let control = control.into();
    app.cx.update(|window, _| {
        let edge = window.find(control.clone()).bounds();
        let line = window.within(control).find("focus-line").bounds();
        line.left() == edge.left() - px(4.)
            && line.top() == edge.top() - px(4.)
            && line.right() == edge.right() + px(4.)
            && line.bottom() == edge.bottom() + px(4.)
    })
}

#[gpui_kit::test]
fn the_box_of_a_row_shows_that_the_keyboard_is_on_it(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", BIG);
    add_all(&mut app, &["Uno"]);
    let (uno, uno_box) = (row(&mut app, "Uno"), mark(&mut app, "Uno"));
    let lined = |app: &mut Started, id: ElementId| {
        app.cx
            .update(|window, _| window.within(id).try_find("focus-line").is_some())
    };

    key(&mut app, "tab");
    assert!(has_focus(&mut app, uno_box.clone()));
    assert!(lined(&mut app, uno_box.clone()));
    // Around the 16 px square with space between them, within what can be pressed.
    app.cx.update(|window, _| {
        let target = window.find(uno_box.clone()).bounds();
        let line = window.within(uno_box.clone()).find("focus-line").bounds();
        assert_eq!(line.size, size(px(CHECK_ROW + 8.), px(CHECK_ROW + 8.)));
        assert_eq!(line.center(), target.center());
    });
    key(&mut app, "tab");
    assert!(has_focus(&mut app, uno.clone()));
    assert!(!lined(&mut app, uno_box.clone()));

    // Not under the cursor, nor after a click.
    click(&mut app, "task-new");
    app.cx
        .update(|window, cx| window.hover(uno_box.clone(), cx));
    app.frame();
    assert!(!lined(&mut app, uno_box.clone()));
    click(&mut app, uno_box.clone());
    let completed = mark(&mut app, "Uno");
    assert!(!app.present("tasks-pending") && !app.present(completed));
}

#[gpui_kit::test]
fn the_focus_line_is_outside_the_border_of_the_control(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", BIG);
    add_all(&mut app, &["Uno"]);

    // The field where tasks are written, which has the wide border at all times.
    assert!(line_is_around(&mut app, "task-field"));

    let uno = row(&mut app, "Uno");
    click(&mut app, uno);
    assert!(!has_focus_line(&mut app, "task-field"));
    // Unchecked it has a border of 2 px, checked none.
    for _ in 0..2 {
        tab_to(&mut app, "detail-completed");
        app.frame();
        assert!(line_is_around(&mut app, "detail-completed"));
        key(&mut app, "space");
    }
    // A button joined to a field, with a border of 1 px.
    tab_to(&mut app, "date-calendar");
    app.frame();
    assert!(line_is_around(&mut app, "date-calendar"));
    // Without a date there is no time to write, and Tab does not stop there: it goes to the
    // field that says how the task repeats, and then on.
    key(&mut app, "tab");
    assert!(has_focus(&mut app, "repeat-field"));
    key(&mut app, "tab");
    assert!(has_focus(&mut app, "detail-urgent"));
}

#[gpui_kit::test]
fn the_list_starts_without_a_rule_of_its_own(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", BIG);
    add_all(&mut app, &["Uno", "Dos"]);
    let uno = row(&mut app, "Uno");
    app.cx.update(|window, _| {
        assert_eq!(
            window.find(uno).bounds().top(),
            window.find("tasks-pending").bounds().top()
        );
    });
}
