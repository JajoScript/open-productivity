// SPDX-License-Identifier: GPL-3.0-or-later

//! What arrives, leaves and unfolds: the start, the middle and the end of each piece, turning
//! it around halfway, that what is leaving takes no press or focus, that nothing moves with
//! motion reduced, and that nothing asks for frames at rest.

use open_productivity_core::dates::Date;

use super::groups::{group, open as open_groups, seed};
use super::tasks::{add, block_saving, click, has_focus, key, on_tasks, row};
use super::*;
use crate::design::transitions::MovingInTests;
use crate::screens::tasks::motions::FoldKey;
use crate::screens::tasks::task_panel::{group_chevron_id, group_row_id};
use crate::state::{Section, TaskList};

const HALF: Duration = Duration::from_millis(60);
const DONE: Duration = Duration::from_millis(400);

fn moving(app: &mut Started) {
    app.cx.update(|_, cx| cx.set_global(MovingInTests));
}

fn top(app: &mut Started, id: impl Into<ElementId>) -> f32 {
    let id = id.into();
    app.cx
        .update(|window, _| f32::from(window.find(id).bounds().top()))
}

fn left(app: &mut Started, id: impl Into<ElementId>) -> f32 {
    let id = id.into();
    app.cx
        .update(|window, _| f32::from(window.find(id).bounds().left()))
}

fn leaving(app: &mut Started, name: &'static str) -> bool {
    app.cx.debug_bounds(name).is_some()
}

/// Whether, everything done, another frame has been asked for.
fn asks_for_frames(app: &mut Started) -> bool {
    app.pass(DONE);
    app.cx.update(|window, cx| window.simulate_next_frame(cx));
    app.frame();
    app.cx
        .update(|window, cx| window.simulate_next_frame(cx) > 0)
}

/// Comes from `from` off its place, is on the way at half, and ends in it.
fn arrives(app: &mut Started, at: impl Fn(&mut Started) -> f32, from: f32) {
    let start = at(app);
    app.pass(HALF);
    let middle = at(app);
    app.pass(DONE);
    let end = at(app);
    assert!((start - end - from).abs() < 0.5, "{start} {end}");
    assert!(
        (middle - end).abs() < (start - end).abs() && middle != end,
        "{start} {middle} {end}"
    );
}

fn open_group_menu(app: &mut Started, name: &str) {
    let id = group_row_id(group(app, name));
    tab_to(app, id);
    key(app, "shift-f10");
}

fn menu_value(app: &mut Started) -> f32 {
    app.view.read_with(app.cx, |v, _| v.motions.menu.value())
}

#[gpui_kit::test]
fn the_menu_of_a_group_comes_from_its_button_and_leaves_painted_only(cx: &mut TestAppContext) {
    for window in [BIG, SMALL] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = open_groups(cx, &tmp, "es", window);
        if window == SMALL {
            app.click("lists");
            app.frame();
        }
        moving(&mut app);
        open_group_menu(&mut app, "Hogar");
        assert!(has_focus(&mut app, "group-menu-sub"));
        arrives(&mut app, |app| top(app, "group-menu"), -4.);
        assert!(!asks_for_frames(&mut app));

        let covered = app
            .cx
            .update(|window, _| window.find("group-menu").bounds());
        key(&mut app, "escape");
        app.frame();
        // At once, to everything but the eye.
        assert!(!app.present("group-menu"));
        assert!(!app.present("group-menu-sub"));
        let hogar = group_row_id(group(&mut app, "Hogar"));
        assert!(has_focus(&mut app, hogar));
        assert!(leaving(&mut app, "group-menu-leaving"));
        app.pass(HALF);
        assert!(menu_value(&mut app) > 0. && menu_value(&mut app) < 1.);
        // Tab does not stop in it.
        key(&mut app, "tab");
        let in_menu = app
            .view
            .clone()
            .update(app.cx, |v, _| v.panel.menu_items.clone());
        app.cx.update(|window, _| {
            assert!(in_menu.iter().all(|item| !item.is_focused(window)));
        });
        // A press goes through it: here to the button of the menu of the row under it, which
        // the pointer brings out.
        let under = group_row_id(group(&mut app, "Universidad"));
        let row = app
            .cx
            .update(|window, _| window.find(under.clone()).bounds());
        let at = point(covered.left() + px(5.), row.center().y);
        assert!(covered.contains(&at), "{covered:?} {row:?}");
        app.cx
            .simulate_mouse_move(at, None, gpui_kit::Modifiers::default());
        app.frame();
        app.cx.simulate_click(at, gpui_kit::Modifiers::default());
        app.frame();
        let university = group(&mut app, "Universidad");
        let menu_of = app.view.read_with(app.cx, |v, _| v.panel.menu);
        assert_eq!(menu_of, Some(university));
        key(&mut app, "escape");
        app.pass(DONE);
        assert!(!leaving(&mut app, "group-menu-leaving"));
    }
}

#[gpui_kit::test]
fn a_menu_reopened_halfway_goes_on_from_where_it_was(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open_groups(cx, &tmp, "es", BIG);
    moving(&mut app);
    open_group_menu(&mut app, "Hogar");
    app.pass(DONE);
    key(&mut app, "escape");
    app.pass(HALF);
    let halfway = menu_value(&mut app);
    assert!(halfway > 0. && halfway < 1.);
    key(&mut app, "shift-f10");
    assert!((menu_value(&mut app) - halfway).abs() < 0.1);
    assert!(has_focus(&mut app, "group-menu-sub"));
    assert!(!leaving(&mut app, "group-menu-leaving"));
    app.pass(DONE);
    assert_eq!(menu_value(&mut app), 1.);
}

#[gpui_kit::test]
fn the_menu_to_reschedule_and_the_calendar_come_in(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut session = Session::start(dirs(&tmp), None);
    session.create(&tmp.path().join("ws").join("Mine"));
    session
        .add_task_in("Atrasada", None, Some(Date::constant(2026, 12, 1)))
        .unwrap();
    drop(session);
    let mut app = start(cx, &tmp, "es", None, window_size(1200., 760.));
    key(&mut app, "ctrl-2");
    key(&mut app, "ctrl-1");
    app.press("ctrl-2");
    app.frame();
    app.view
        .clone()
        .update(app.cx, |v, cx| v.go_to(Section::Tasks(TaskList::Today), cx));
    app.frame();
    moving(&mut app);
    click(&mut app, "reschedule");
    arrives(&mut app, |app| top(app, "reschedule-menu"), -4.);
    key(&mut app, "escape");
    app.frame();
    assert!(!app.present("reschedule-menu"));
    assert!(!app.present("reschedule-today"));
    assert!(leaving(&mut app, "reschedule-menu-leaving"));
    assert!(has_focus(&mut app, "reschedule"));
    app.pass(DONE);
    assert!(!leaving(&mut app, "reschedule-menu-leaving"));

    click(&mut app, "reschedule");
    app.pass(DONE);
    click(&mut app, "reschedule-other");
    // The menu gives its place to the calendar at once.
    assert!(!leaving(&mut app, "reschedule-menu-leaving"));
    arrives(&mut app, |app| top(app, "calendar"), -4.);
    assert!(!asks_for_frames(&mut app));
}

#[gpui_kit::test]
fn the_detail_comes_from_the_right_and_stays_put_for_another_task(cx: &mut TestAppContext) {
    for window in [BIG, SMALL] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = on_tasks(cx, &tmp, "es", window);
        add(&mut app, "Uno");
        add(&mut app, "Dos");
        moving(&mut app);
        // In the second window the movement is already on, and the rows are still arriving.
        app.pass(DONE);
        let one = row(&mut app, "Uno");
        click(&mut app, one);
        arrives(&mut app, |app| left(app, "detail"), 8.);
        assert!(!asks_for_frames(&mut app));
        if window == BIG {
            let at = left(&mut app, "detail");
            let two = row(&mut app, "Dos");
            click(&mut app, two);
            assert_eq!(left(&mut app, "detail"), at);

            app.click("date-calendar");
            app.frame();
            arrives(&mut app, |app| top(app, "calendar"), -4.);
            key(&mut app, "escape");
            app.frame();
            assert!(!app.present("calendar"));

            app.click("detail-group");
            app.frame();
            arrives(&mut app, |app| top(app, "move-picker"), -4.);
            key(&mut app, "escape");
            app.frame();
            assert!(!app.present("move-picker"));
        }
        key(&mut app, "escape");
        app.frame();
        assert!(!app.present("detail"));
        assert!(!asks_for_frames(&mut app));
    }
}

#[gpui_kit::test]
fn the_panel_over_the_list_comes_from_the_left(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", SMALL);
    moving(&mut app);
    app.click("lists");
    app.frame();
    assert!(has_focus(&mut app, "nav-inbox"));
    arrives(&mut app, |app| left(app, "task-panel"), -8.);
    key(&mut app, "escape");
    app.frame();
    assert!(!app.present("task-panel"));
    assert!(!asks_for_frames(&mut app));
}

#[gpui_kit::test]
fn a_notice_rises_leaves_painted_only_and_one_in_its_place_does_not_come_again(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", SMALL);
    moving(&mut app);
    let lock = block_saving(&tmp);
    add(&mut app, "Uno");
    arrives(&mut app, |app| top(app, "notice"), 8.);
    // Failing again replaces it.
    let at = top(&mut app, "notice");
    key(&mut app, "enter");
    app.frame();
    assert_eq!(top(&mut app, "notice"), at);
    assert!(!asks_for_frames(&mut app));

    std::fs::remove_dir(&lock).unwrap();
    key(&mut app, "enter");
    app.frame();
    assert!(!app.present("notice"));
    assert!(leaving(&mut app, "notice-leaving"));
    app.pass(DONE);
    assert!(!leaving(&mut app, "notice-leaving"));
    assert!(!asks_for_frames(&mut app));
}

fn folded(app: &mut Started, key: FoldKey) -> f32 {
    app.view.read_with(app.cx, |v, _| v.motions.folded(key))
}

#[gpui_kit::test]
fn the_overdue_open_and_close_their_height_and_turn_back_halfway(cx: &mut TestAppContext) {
    for window in [(1200., 760.), (720., 480.)] {
        let tmp = tempfile::tempdir().unwrap();
        let mut session = Session::start(dirs(&tmp), None);
        session.create(&tmp.path().join("ws").join("Mine"));
        for (title, day) in [("Atrasada", 1), ("Hoy", 12)] {
            session
                .add_task_in(title, None, Some(Date::constant(2026, 12, day)))
                .unwrap();
        }
        drop(session);
        let mut app = start(cx, &tmp, "es", None, window_size(window.0, window.1));
        app.press("ctrl-2");
        app.frame();
        app.view
            .clone()
            .update(app.cx, |v, cx| v.go_to(Section::Tasks(TaskList::Today), cx));
        app.frame();
        moving(&mut app);
        let today = row(&mut app, "Hoy");
        let late = row(&mut app, "Atrasada");
        let closed = top(&mut app, today.clone());

        click(&mut app, "tasks-overdue-toggle");
        // The rows are there for the keyboard from the first frame.
        assert!(app.present(late.clone()));
        app.pass(HALF);
        let middle = top(&mut app, today.clone());
        app.pass(DONE);
        let open = top(&mut app, today.clone());
        assert!(closed < middle && middle < open, "{closed} {middle} {open}");
        assert!(!asks_for_frames(&mut app));

        click(&mut app, "tasks-overdue-toggle");
        assert!(!app.present(late.clone()));
        assert!(leaving(&mut app, "part-leaving"));
        app.pass(HALF);
        let halfway = folded(&mut app, FoldKey::Overdue);
        let at = top(&mut app, today.clone());
        assert!(closed < at && at < open);
        // Opened again, it goes on from that height.
        click(&mut app, "tasks-overdue-toggle");
        assert!((folded(&mut app, FoldKey::Overdue) - halfway).abs() < 0.1);
        assert!(app.present(late.clone()));
        app.pass(DONE);
        assert_eq!(top(&mut app, today.clone()), open);

        click(&mut app, "tasks-overdue-toggle");
        app.pass(DONE);
        assert!(!leaving(&mut app, "part-leaving"));
        assert_eq!(top(&mut app, today), closed);
        assert!(!asks_for_frames(&mut app));
    }
}

#[gpui_kit::test]
fn the_completed_close_without_focus_and_let_presses_through(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", BIG);
    add(&mut app, "Hecha");
    let done = row(&mut app, "Hecha");
    let id = super::tasks::mark(&mut app, "Hecha");
    click(&mut app, id);
    moving(&mut app);
    super::tasks::dismiss_notice(&mut app);
    click(&mut app, "tasks-completed-toggle");
    app.pass(DONE);
    assert!(app.present(done.clone()));
    let covered = app
        .cx
        .update(|window, _| window.find(done.clone()).bounds().center());
    click(&mut app, "tasks-completed-toggle");
    app.pass(HALF);
    assert!(leaving(&mut app, "part-leaving"));
    assert!(!app.present(done.clone()));
    // A press where the row is still painted opens nothing.
    app.cx
        .simulate_click(covered, gpui_kit::Modifiers::default());
    app.frame();
    assert!(!app.present("detail"));
    for _ in 0..6 {
        key(&mut app, "tab");
        assert!(!has_focus_on_row(&mut app));
    }
}

fn has_focus_on_row(app: &mut Started) -> bool {
    app.view
        .clone()
        .update(app.cx, |v, cx| {
            let rows: Vec<_> = v.task_focus.values().cloned().collect();
            let _ = cx;
            rows
        })
        .iter()
        .any(|row| {
            app.cx
                .update(|window, _| row.check.is_focused(window) || row.body.is_focused(window))
        })
}

#[gpui_kit::test]
fn subgroups_close_their_height_painted_only(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open_groups(cx, &tmp, "es", BIG);
    moving(&mut app);
    let home = group(&mut app, "Hogar");
    let kitchen = group_row_id(group(&mut app, "Cocina"));
    let university = group_row_id(group(&mut app, "Universidad"));
    // Groups start open or closed as they were left, with no movement.
    if !app.present(kitchen.clone()) {
        click(&mut app, group_chevron_id(home));
        app.pass(DONE);
    }
    let open = top(&mut app, university.clone());

    click(&mut app, group_chevron_id(home));
    assert!(!app.present(kitchen.clone()));
    assert!(leaving(&mut app, "group-leaving"));
    app.pass(HALF);
    let middle = top(&mut app, university.clone());
    app.pass(DONE);
    let closed = top(&mut app, university.clone());
    assert!(closed < middle && middle < open, "{closed} {middle} {open}");
    assert!(!leaving(&mut app, "group-leaving"));
    assert!(!asks_for_frames(&mut app));

    click(&mut app, group_chevron_id(home));
    assert!(app.present(kitchen));
    app.pass(HALF);
    let middle = top(&mut app, university.clone());
    assert!(closed < middle && middle < open);
    app.pass(DONE);
    assert_eq!(top(&mut app, university), open);
}

#[gpui_kit::test]
fn a_new_subgroup_opens_its_group_at_once(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open_groups(cx, &tmp, "es", BIG);
    moving(&mut app);
    let home = group(&mut app, "Hogar");
    open_group_menu(&mut app, "Hogar");
    click(&mut app, "group-menu-sub");
    assert!(app.present("group-field"));
    assert_eq!(folded(&mut app, FoldKey::Group(home)), 1.);
}

#[gpui_kit::test]
fn with_motion_reduced_everything_is_in_its_place_at_once(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open_groups(cx, &tmp, "es", BIG);
    moving(&mut app);
    app.cx.update(|_, cx| cx.set_reduce_motion(true));

    open_group_menu(&mut app, "Hogar");
    let at = top(&mut app, "group-menu");
    app.pass(DONE);
    assert_eq!(top(&mut app, "group-menu"), at);
    key(&mut app, "escape");
    app.frame();
    assert!(!leaving(&mut app, "group-menu-leaving"));

    let home = group(&mut app, "Hogar");
    click(&mut app, group_chevron_id(home));
    assert!(!leaving(&mut app, "group-leaving"));

    let one = row(&mut app, "Dentista");
    click(&mut app, one);
    let at = left(&mut app, "detail");
    app.pass(DONE);
    assert_eq!(left(&mut app, "detail"), at);
    assert!(!asks_for_frames(&mut app));
}
