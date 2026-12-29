// SPDX-License-Identifier: GPL-3.0-or-later

//! What closes on losing the focus stays open when it is the window that loses it, as with
//! Alt+Tab, and goes on answering to the keyboard.

use open_productivity_core::dates::Date;

use super::groups::{group, open, seed};
use super::tasks::{add, click, has_focus, key, on_tasks, row, switch_windows};
use super::*;
use crate::screens::tasks::task_panel::{group_more_id, group_row_id};

/// Opens what `opener` opens, leaves the window and comes back, and closes it by each of the
/// ways of always: Esc, Tab until the focus is out of it, and a press outside it.
fn survives_the_switch(
    app: &mut Started,
    opener: &mut dyn FnMut(&mut Started),
    shown: &'static str,
    focused: Option<&'static str>,
    outside: &'static str,
) {
    for way in ["escape", "tab", "press"] {
        opener(app);
        assert!(app.present(shown), "{shown} opens");
        switch_windows(app);
        assert!(app.present(shown), "{shown} stays after the switch");
        if let Some(focused) = focused {
            assert!(has_focus(app, focused), "{shown} keeps the focus");
        }
        match way {
            "escape" => key(app, "escape"),
            "tab" => {
                for _ in 0..20 {
                    if app.present(shown) {
                        key(app, "tab");
                        app.frame();
                    }
                }
            }
            _ => click(app, outside),
        }
        app.frame();
        assert!(!app.present(shown), "{shown} closes with {way}");
    }
}

#[gpui_kit::test]
fn the_calendar_of_the_detail_survives_a_switch_of_window(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", BIG);
    add(&mut app, "Uno");
    let uno = row(&mut app, "Uno");
    click(&mut app, uno);
    survives_the_switch(
        &mut app,
        &mut |app| click(app, "date-calendar"),
        "calendar",
        None,
        "tasks-count",
    );
    assert!(app.present("detail"));
}

#[gpui_kit::test]
fn the_list_to_move_a_task_survives_a_switch_of_window(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    let task = row(&mut app, "Dentista");
    // From the field of the detail.
    click(&mut app, task.clone());
    survives_the_switch(
        &mut app,
        &mut |app| click(app, "detail-group"),
        "move-picker",
        None,
        "tasks-count",
    );
    // From the row.
    key(&mut app, "escape");
    survives_the_switch(
        &mut app,
        &mut |app| {
            click(app, task.clone());
            key(app, "escape");
            key(app, "ctrl-shift-m");
        },
        "move-picker",
        None,
        "tasks-count",
    );
}

#[gpui_kit::test]
fn the_menu_of_a_group_survives_a_switch_of_window(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    let home = group_row_id(group(&mut app, "Hogar"));
    let more = group_more_id(group(&mut app, "Hogar"));
    survives_the_switch(
        &mut app,
        // The button of the row is there once the row has the focus.
        &mut |app| {
            click(app, home.clone());
            click(app, more.clone());
        },
        "group-menu",
        Some("group-menu-sub"),
        "tasks-count",
    );
}

/// Today with a task that is late, for "Reschedule" to be there.
fn late<'a>(cx: &'a mut TestAppContext, tmp: &tempfile::TempDir) -> Started<'a> {
    {
        let mut session = Session::start(dirs(tmp), Some("es".into()));
        session.create(&tmp.path().join("ws").join("Mine"));
        session
            .add_task_in("Tarde", None, Some(Date::constant(2026, 12, 1)))
            .unwrap();
    }
    let mut app = start(cx, tmp, "es", None, window_size_of(BIG));
    app.cx.run_until_parked();
    app.frame();
    key(&mut app, "ctrl-2");
    key(&mut app, "ctrl-1");
    app
}

#[gpui_kit::test]
fn the_menu_to_reschedule_survives_a_switch_of_window(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = late(cx, &tmp);
    survives_the_switch(
        &mut app,
        &mut |app| click(app, "reschedule"),
        "reschedule-menu",
        Some("reschedule-today"),
        "tasks-count",
    );
}

#[gpui_kit::test]
fn the_calendar_to_reschedule_survives_a_switch_of_window(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = late(cx, &tmp);
    survives_the_switch(
        &mut app,
        &mut |app| {
            click(app, "reschedule");
            click(app, "reschedule-other");
        },
        "calendar",
        None,
        "tasks-count",
    );
}

#[gpui_kit::test]
fn the_panel_of_lists_survives_a_switch_of_window(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", SMALL);
    survives_the_switch(
        &mut app,
        &mut |app| click(app, "lists"),
        "task-panel",
        None,
        "tasks-count",
    );
}
