// SPDX-License-Identifier: GPL-3.0-or-later

//! Rows that arrive, leave and change place, boxes being completed and numbers coming in.

use std::time::Instant;

use open_productivity_core::TaskId;
use open_productivity_core::dates::Date;

use super::drag::{hold, release};
use super::groups::{group, open as open_groups, seed};
use super::tasks::{add, add_all, block_saving, click, key, mark, on_tasks, row, titles};
use super::*;
use crate::state::{Section, TaskList};
use crate::view::rows::Look;
use crate::view::task_panel::group_row_id;
use crate::view::tasks::{box_id, row_id};
use crate::view::transitions::MovingInTests;

const MS: Duration = Duration::from_millis(1);
const DONE: Duration = Duration::from_millis(700);

fn moving(app: &mut Started) {
    app.cx.update(|_, cx| cx.set_global(MovingInTests));
}

fn id_of(app: &mut Started, title: &str) -> TaskId {
    app.view.read_with(app.cx, |v, _| {
        let task = v.session.tasks().iter().find(|task| task.title == title);
        task.unwrap_or_else(|| panic!("no task {title:?}")).id
    })
}

/// How the row of the task is now; `None` once it is gone. `leaving` says which of the two
/// there may be.
fn look(app: &mut Started, id: TaskId, leaving: bool) -> Option<Look> {
    app.view.clone().update(app.cx, |v, cx| {
        let now = cx.background_executor().now();
        let items = v.motions.tasks.items();
        let item = items
            .iter()
            .find(|item| item.key == id && item.leaving() == leaving);
        item.map(|item| item.look(now))
    })
}

/// The tasks drawn, in order, each with whether it is leaving.
fn drawn(app: &mut Started) -> Vec<(String, bool)> {
    app.view.read_with(app.cx, |v, _| {
        let items = v.motions.tasks.items().iter();
        items
            .map(|item| {
                let task = v.session.tasks().iter().find(|task| task.id == item.key);
                let title = task.map_or("?".to_string(), |task| task.title.clone());
                (title, item.leaving())
            })
            .collect()
    })
}

fn painted(app: &mut Started, name: String) -> Option<Bounds<Pixels>> {
    app.cx.debug_bounds(Box::leak(name.into_boxed_str()))
}

fn ghost(app: &mut Started, id: TaskId) -> Option<Bounds<Pixels>> {
    painted(app, format!("leaving-{id}"))
}

fn top(app: &mut Started, id: impl Into<ElementId>) -> f32 {
    let id = id.into();
    app.cx
        .update(|window, _| f32::from(window.find(id).bounds().top()))
}

fn number_coming(app: &mut Started) -> bool {
    app.cx.debug_bounds("number-coming").is_some()
}

fn asks_for_frames(app: &mut Started) -> bool {
    app.pass(DONE);
    app.cx.update(|window, cx| window.simulate_next_frame(cx));
    app.frame();
    app.cx
        .update(|window, cx| window.simulate_next_frame(cx) > 0)
}

fn toggle(app: &mut Started, id: TaskId) {
    app.view
        .clone()
        .update(app.cx, |v, cx| v.toggle_task(id, cx));
    app.frame();
}

fn delete(app: &mut Started, id: TaskId) {
    app.view.clone().update(app.cx, |v, cx| {
        v.session.delete_task(&id);
        v.changed(cx);
        cx.notify();
    });
    app.frame();
}

/// An inbox with `titles` already there, and movement on from here.
fn inbox<'a>(
    cx: &'a mut TestAppContext,
    tmp: &tempfile::TempDir,
    window: (f32, f32),
    titles: &[&str],
) -> Started<'a> {
    let mut app = on_tasks(cx, tmp, "es", window);
    add_all(&mut app, titles);
    moving(&mut app);
    // In a second window the movement is already on, and the rows are still arriving.
    app.pass(DONE);
    app.frame();
    app
}

#[gpui_kit::test]
fn a_completed_row_fills_its_box_fades_and_closes_its_gap(cx: &mut TestAppContext) {
    for window in [BIG, SMALL] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = inbox(cx, &tmp, window, &["Uno", "Dos", "Tres"]);
        // Nothing moves the first time a list is drawn.
        assert!(!asks_for_frames(&mut app));
        let one = id_of(&mut app, "Uno");
        let two = row(&mut app, "Dos");
        let before = top(&mut app, two.clone());
        let was = painted(&mut app, format!("leaving-{one}"));
        assert!(was.is_none());

        let checkbox = mark(&mut app, "Uno");
        click(&mut app, checkbox);
        // At once, to everything but the eye.
        assert!(!app.present(row_id(one)));
        assert!(!app.present(box_id(one)));
        assert_eq!(titles(&mut app, false), ["Dos", "Tres"]);
        assert!(app.label("tasks-count").starts_with('2'));
        assert!(ghost(&mut app, one).is_some());

        app.pass(50 * MS);
        let filling = look(&mut app, one, true).unwrap();
        let (fill, drawn_mark) = filling.check.unwrap();
        assert!(fill > 0. && fill < 1. && drawn_mark < 0.2, "{filling:?}");
        assert!(filling.open > 0.99 && filling.alpha > 0.99, "{filling:?}");
        assert_eq!(top(&mut app, two.clone()), before);

        app.pass(180 * MS);
        let fading = look(&mut app, one, true).unwrap();
        let (fill, mark) = fading.check.unwrap();
        assert!(fill > 0.99 && mark > 0.99, "{fading:?}");
        assert!(fading.alpha < 1. && fading.open > 0.99, "{fading:?}");

        app.pass(130 * MS);
        let closing = look(&mut app, one, true).unwrap();
        assert!(closing.open > 0. && closing.open < 1., "{closing:?}");
        let middle = top(&mut app, two.clone());
        assert!(middle < before);

        // All of it in half a second.
        app.pass(140 * MS);
        assert!(ghost(&mut app, one).is_none());
        assert!(top(&mut app, two.clone()) < middle);
        assert!(!asks_for_frames(&mut app));
        assert!(look(&mut app, one, true).is_none());
    }
}

#[gpui_kit::test]
fn rows_completed_one_after_another_keep_their_places_until_the_last(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = inbox(cx, &tmp, BIG, &["Uno", "Dos", "Tres"]);
    let ids = ["Uno", "Dos", "Tres"].map(|title| id_of(&mut app, title));
    toggle(&mut app, ids[1]);
    app.pass(60 * MS);
    toggle(&mut app, ids[0]);
    app.pass(60 * MS);
    let names = |all: &[(&str, bool)]| {
        all.iter()
            .map(|&(title, leaving)| (title.to_string(), leaving))
            .collect::<Vec<_>>()
    };
    let shown = drawn(&mut app);
    assert_eq!(
        shown[..3],
        names(&[("Uno", true), ("Dos", true), ("Tres", false)])
    );
    // The last one too: the invitation waits for it.
    toggle(&mut app, ids[2]);
    assert!(!app.present("tasks-empty"));
    assert!(ids.iter().all(|&id| ghost(&mut app, id).is_some()));
    app.pass(DONE);
    app.frame();
    assert!(ids.iter().all(|&id| ghost(&mut app, id).is_none()));
    assert!(!asks_for_frames(&mut app));
}

#[gpui_kit::test]
fn taking_back_halfway_goes_on_from_there_and_a_row_deleted_while_arriving_leaves_from_there(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = inbox(cx, &tmp, BIG, &["Uno", "Dos"]);
    let one = id_of(&mut app, "Uno");
    toggle(&mut app, one);
    app.pass(360 * MS);
    let halfway = look(&mut app, one, true).unwrap();
    assert!(halfway.open < 1.);
    toggle(&mut app, one);
    let back = look(&mut app, one, false).unwrap();
    assert!(
        (back.open - halfway.open).abs() < 0.1,
        "{back:?} {halfway:?}"
    );
    // Unticked at once.
    assert_eq!(back.check, None);
    assert!(app.present(row_id(one)));
    app.pass(DONE);
    assert_eq!(look(&mut app, one, false).unwrap().open, 1.);

    add(&mut app, "Tres");
    let three = id_of(&mut app, "Tres");
    app.pass(60 * MS);
    let arriving = look(&mut app, three, false).unwrap();
    assert!(arriving.open > 0. && arriving.open < 1.);
    delete(&mut app, three);
    let gone = look(&mut app, three, true).unwrap();
    assert!((gone.open - arriving.open).abs() < 0.1);
    // No box to fill: it was not completed.
    assert_eq!(gone.check, None);
    assert!(!asks_for_frames(&mut app));
}

#[gpui_kit::test]
fn a_new_row_opens_its_gap_and_ends_in_view_at_the_end_of_a_long_list(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let many: Vec<String> = (0..14).map(|n| format!("Tarea {n}")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    let mut app = inbox(cx, &tmp, SMALL, &many);
    add(&mut app, "Última");
    let id = id_of(&mut app, "Última");
    let start = look(&mut app, id, false).unwrap();
    assert!(start.open < 0.1 && start.alpha < 0.1, "{start:?}");
    app.pass(60 * MS);
    let middle = look(&mut app, id, false).unwrap();
    assert!(middle.open > start.open && middle.open < 1.);
    // A frame at a time, as a display does.
    for _ in 0..30 {
        app.pass(16 * MS);
        app.frame();
    }
    let at = row_id(id);
    app.cx.update(|window, _| {
        let row = window.find(at).bounds();
        let view = window.find("tasks-list").bounds();
        assert!(row.bottom() <= view.bottom() + px(1.), "{row:?} {view:?}");
    });
    assert!(!asks_for_frames(&mut app));
}

#[gpui_kit::test]
fn the_keyboard_on_a_row_of_a_part_that_is_opening_has_it_in_view(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut session = Session::start(dirs(&tmp), None);
    session.create(&tmp.path().join("ws").join("Mine"));
    for n in 0..12 {
        session
            .add_task_in(
                &format!("Atrasada {n}"),
                None,
                Some(Date::constant(2026, 12, 1)),
            )
            .unwrap();
    }
    drop(session);
    let mut app = start(cx, &tmp, "es", None, window_size(SMALL.0, SMALL.1));
    app.press("ctrl-2");
    app.frame();
    app.view
        .clone()
        .update(app.cx, |v, cx| v.go_to(Section::Tasks(TaskList::Today), cx));
    app.frame();
    moving(&mut app);
    click(&mut app, "tasks-overdue-toggle");
    let last = id_of(&mut app, "Atrasada 11");
    tab_to(&mut app, row_id(last));
    for _ in 0..30 {
        app.pass(16 * MS);
        app.frame();
    }
    app.cx.update(|window, _| {
        let row = window.find(row_id(last)).bounds();
        let view = window.find("tasks-list").bounds();
        assert!(row.bottom() <= view.bottom() + px(1.), "{row:?} {view:?}");
    });
}

#[gpui_kit::test]
fn a_leaving_row_takes_no_press_or_tab_and_goes_with_the_list(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = inbox(cx, &tmp, BIG, &["Uno", "Dos"]);
    let one = id_of(&mut app, "Uno");
    delete(&mut app, one);
    let at = ghost(&mut app, one).unwrap().center();
    app.cx.simulate_click(at, gpui_kit::Modifiers::default());
    app.frame();
    assert!(!app.present("detail"));
    let focus = app
        .view
        .read_with(app.cx, |v, _| v.task_focus.get(&one).cloned());
    for _ in 0..8 {
        key(&mut app, "tab");
        app.cx.update(|window, _| {
            assert!(focus.as_ref().is_none_or(|row| {
                !row.body.is_focused(window) && !row.check.is_focused(window)
            }));
        });
    }
    // Another list, and back: nothing of it is left or comes in.
    key(&mut app, "ctrl-,");
    app.frame();
    key(&mut app, "ctrl-2");
    app.frame();
    assert!(ghost(&mut app, one).is_none());
    assert!(!asks_for_frames(&mut app));
}

#[gpui_kit::test]
fn rows_slide_to_their_place_and_go_on_from_where_they_are(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = inbox(cx, &tmp, BIG, &["Uno", "Dos", "Tres"]);
    let one = id_of(&mut app, "Uno");
    let two = id_of(&mut app, "Dos");
    let first = top(&mut app, row_id(one));
    let height = top(&mut app, row_id(two)) - first;
    tab_to(&mut app, row_id(one));
    key(&mut app, "alt-down");
    // Painted where it was, and the other where this one was.
    assert!((top(&mut app, row_id(one)) - first).abs() < 1.);
    assert!((look(&mut app, one, false).unwrap().offset + height).abs() < 1.);
    app.pass(60 * MS);
    let middle = look(&mut app, one, false).unwrap().offset;
    assert!(middle < 0. && middle > -height);
    // Again: from where it is, one place more.
    key(&mut app, "alt-down");
    let again = look(&mut app, one, false).unwrap().offset;
    assert!((again - (middle - height)).abs() < 2., "{again} {middle}");
    app.pass(DONE);
    assert_eq!(look(&mut app, one, false).unwrap().offset, 0.);
    assert!((top(&mut app, row_id(one)) - first - 2. * height).abs() < 1.);
    assert!(!asks_for_frames(&mut app));
}

#[gpui_kit::test]
fn a_drag_ends_the_movement_and_the_drop_slides(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = inbox(cx, &tmp, BIG, &["Uno", "Dos", "Tres"]);
    let one = id_of(&mut app, "Uno");
    let three = id_of(&mut app, "Tres");
    tab_to(&mut app, row_id(one));
    key(&mut app, "alt-down");
    app.pass(60 * MS);
    let two = id_of(&mut app, "Dos");
    let (from, to) = app.cx.update(|window, _| {
        let target = window.find(row_id(two)).bounds();
        let to = point(target.center().x, target.top() + px(4.));
        (window.find(row_id(three)).bounds().center(), to)
    });
    hold(&mut app, from, to);
    assert_eq!(look(&mut app, one, false).unwrap().offset, 0.);
    release(&mut app, to);
    assert!(look(&mut app, three, false).unwrap().offset > 0.);
    assert!(!asks_for_frames(&mut app));
}

#[gpui_kit::test]
fn groups_slide_in_the_panel(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open_groups(cx, &tmp, "es", BIG);
    moving(&mut app);
    app.frame();
    let university = group_row_id(group(&mut app, "Universidad"));
    let home = group_row_id(group(&mut app, "Hogar"));
    let first = top(&mut app, home.clone());
    let second = top(&mut app, university.clone());
    tab_to(&mut app, university.clone());
    key(&mut app, "alt-up");
    assert!((top(&mut app, university.clone()) - second).abs() < 1.);
    app.pass(60 * MS);
    let middle = top(&mut app, university.clone());
    assert!(middle < second && middle > first);
    app.pass(DONE);
    assert!((top(&mut app, university) - first).abs() < 1.);
    assert!(!asks_for_frames(&mut app));
}

#[gpui_kit::test]
fn numbers_come_in_when_they_change_and_not_with_the_list_or_the_language(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = inbox(cx, &tmp, BIG, &["Uno", "Dos"]);
    assert!(!number_coming(&mut app));
    add(&mut app, "Tres");
    assert!(number_coming(&mut app));
    app.pass(DONE);
    assert!(!number_coming(&mut app));
    app.view.clone().update_in(app.cx, |v, window, cx| {
        v.set_language(Some(Language::En), window, cx)
    });
    app.frame();
    assert!(!number_coming(&mut app));
    key(&mut app, "ctrl-,");
    app.frame();
    key(&mut app, "ctrl-2");
    app.frame();
    assert!(!number_coming(&mut app));
}

#[gpui_kit::test]
fn many_rows_at_once_are_simply_drawn(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let many: Vec<String> = (0..22).map(|n| format!("Tarea {n}")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    let mut app = inbox(cx, &tmp, BIG, &many);
    let ids: Vec<TaskId> = many.iter().map(|title| id_of(&mut app, title)).collect();
    app.view.clone().update(app.cx, |v, cx| {
        for id in &ids {
            v.session.delete_task(id);
        }
        v.changed(cx);
        cx.notify();
    });
    app.frame();
    assert!(drawn(&mut app).is_empty());
    assert!(app.present("tasks-empty"));
}

#[gpui_kit::test]
fn with_motion_reduced_rows_go_and_come_at_once(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = inbox(cx, &tmp, BIG, &["Uno", "Dos"]);
    app.cx.update(|_, cx| cx.set_reduce_motion(true));
    let one = id_of(&mut app, "Uno");
    toggle(&mut app, one);
    assert!(ghost(&mut app, one).is_none());
    add(&mut app, "Tres");
    let three = id_of(&mut app, "Tres");
    assert_eq!(look(&mut app, three, false).unwrap().open, 1.);
    assert!(!number_coming(&mut app));
    assert!(!asks_for_frames(&mut app));
}

#[gpui_kit::test]
fn a_leaving_notice_takes_no_press_and_blocks_none(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = inbox(cx, &tmp, SMALL, &["Uno"]);
    let lock = block_saving(&tmp);
    add(&mut app, "Dos");
    app.pass(DONE);
    std::fs::remove_dir(&lock).unwrap();
    key(&mut app, "enter");
    app.frame();
    // It is over the list, not on top of it: a press on it does nothing, and the header
    // just under it works while it goes.
    let at = app.cx.debug_bounds("notice-leaving").unwrap().center();
    app.cx.simulate_click(at, gpui_kit::Modifiers::default());
    app.frame();
    assert!(!app.present("detail") && !app.present("task-panel"));
    assert!(app.cx.debug_bounds("notice-leaving").is_some());
    click(&mut app, "lists");
    assert!(app.present("task-panel"));
}

#[gpui_kit::test]
fn a_press_goes_through_the_leaving_menu_to_reschedule(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut session = Session::start(dirs(&tmp), None);
    session.create(&tmp.path().join("ws").join("Mine"));
    for (title, day) in [("Atrasada", 1), ("Hoy", 12), ("Otra", 12)] {
        session
            .add_task_in(title, None, Some(Date::constant(2026, 12, day)))
            .unwrap();
    }
    drop(session);
    let mut app = start(cx, &tmp, "es", None, window_size(BIG.0, BIG.1));
    app.press("ctrl-2");
    app.frame();
    app.view
        .clone()
        .update(app.cx, |v, cx| v.go_to(Section::Tasks(TaskList::Today), cx));
    app.frame();
    moving(&mut app);
    click(&mut app, "reschedule");
    app.pass(DONE);
    let menu = app
        .cx
        .update(|window, _| window.find("reschedule-menu").bounds());
    key(&mut app, "escape");
    app.frame();
    assert!(app.cx.debug_bounds("reschedule-menu-leaving").is_some());
    let today = id_of(&mut app, "Hoy");
    let under = app
        .cx
        .update(|window, _| window.find(row_id(today)).bounds());
    let at = point(menu.left() + px(20.), under.center().y);
    assert!(
        menu.contains(&at) && under.contains(&at),
        "{menu:?} {under:?}"
    );
    app.cx.simulate_click(at, gpui_kit::Modifiers::default());
    app.frame();
    assert!(app.present("detail"));
}

#[gpui_kit::test]
fn the_list_to_move_a_task_comes_in_over_its_row(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open_groups(cx, &tmp, "es", BIG);
    moving(&mut app);
    let id = row(&mut app, "Dentista");
    tab_to(&mut app, id);
    key(&mut app, "ctrl-shift-m");
    let start = top(&mut app, "move-picker");
    app.pass(DONE);
    assert!((top(&mut app, "move-picker") - start - 4.).abs() < 0.5);
    key(&mut app, "escape");
    app.frame();
    assert!(!app.present("move-picker"));
}

/// The time it takes to draw a frame with a list of 500 tasks while a row arrives. It only
/// prints: run it with `--ignored --nocapture`.
#[gpui_kit::test]
#[ignore = "a measurement: it takes over a minute and asserts nothing"]
fn drawing_five_hundred_tasks_while_one_arrives(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut session = Session::start(dirs(&tmp), None);
    session.create(&tmp.path().join("ws").join("Mine"));
    for n in 0..500 {
        session
            .add_task_in(&format!("Tarea {n}"), None, None)
            .unwrap();
    }
    drop(session);
    let mut app = start(cx, &tmp, "es", None, window_size(BIG.0, BIG.1));
    app.press("ctrl-2");
    app.frame();
    for moves in [false, true] {
        if moves {
            moving(&mut app);
        }
        app.frame();
        let mut times = Vec::new();
        for n in 0..8 {
            // The new one is brought into view, at the end.
            add(&mut app, &format!("Nueva {moves} {n}"));
            app.cx.executor().advance_clock(60 * MS);
            let began = Instant::now();
            app.frame();
            times.push(began.elapsed());
            app.pass(DONE);
        }
        times.sort();
        println!("500 tasks, moving: {moves}, median frame: {:?}", times[4]);
    }
}

/// How the step is now, and whether it is leaving.
fn step_look(app: &mut Started, id: TaskId) -> Option<(Look, bool)> {
    app.view.clone().update(app.cx, |v, cx| {
        let now = cx.background_executor().now();
        let items = v.motions.steps.items();
        let item = items.iter().find(|item| item.key == id);
        item.map(|item| (item.look(now), item.leaving()))
    })
}

fn step_part(part: &str, id: TaskId) -> ElementId {
    ElementId::Name(format!("step-{part}-{id}").into())
}

fn step_ids(app: &mut Started) -> Vec<TaskId> {
    app.view.read_with(app.cx, |v, _| {
        let tasks = v.session.tasks().iter();
        tasks
            .flat_map(|task| task.subtasks.iter().map(|step| step.id))
            .collect()
    })
}

#[gpui_kit::test]
fn steps_arrive_change_place_and_leave_painted_only(cx: &mut TestAppContext) {
    for window in [BIG, SMALL] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = inbox(cx, &tmp, window, &["Viaje"]);
        let task = row(&mut app, "Viaje");
        click(&mut app, task);
        app.pass(DONE);
        for title in ["Uno", "Dos"] {
            click(&mut app, "step-new");
            app.cx.update(|window, cx| window.input(title, cx));
            app.frame();
            key(&mut app, "enter");
        }
        let [one, two] = step_ids(&mut app)[..] else {
            panic!("two steps")
        };
        let (arriving, _) = step_look(&mut app, two).unwrap();
        assert!(arriving.open < 1. && arriving.moving, "{arriving:?}");
        assert!(number_coming(&mut app));
        app.pass(DONE);
        assert_eq!(step_look(&mut app, two).unwrap().0.open, 1.);

        tab_to(&mut app, step_part("text", one));
        key(&mut app, "alt-down");
        assert!(step_look(&mut app, one).unwrap().0.offset < 0.);
        assert!(step_look(&mut app, two).unwrap().0.offset > 0.);
        app.pass(DONE);
        assert_eq!(step_look(&mut app, one).unwrap().0.offset, 0.);

        // Its box draws its mark, without a row leaving.
        click(&mut app, step_part("check", one));
        app.pass(60 * MS);
        app.cx.update(|window, cx| window.simulate_next_frame(cx));
        app.pass(DONE);

        tab_to(&mut app, step_part("delete", one));
        key(&mut app, "enter");
        assert!(!app.present(step_part("row", one)));
        assert!(ghost(&mut app, one).is_some());
        assert!(step_look(&mut app, one).unwrap().1);
        app.pass(DONE);
        app.frame();
        assert!(ghost(&mut app, one).is_none());
        assert!(!asks_for_frames(&mut app));

        // The last one too.
        tab_to(&mut app, step_part("delete", two));
        key(&mut app, "enter");
        assert!(!app.present("steps-list"));
        assert!(ghost(&mut app, two).is_some());
        app.pass(DONE);
        app.frame();
        assert!(ghost(&mut app, two).is_none());
    }
}

#[gpui_kit::test]
fn the_box_of_the_detail_draws_its_mark_and_not_for_another_task(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = inbox(cx, &tmp, BIG, &["Uno", "Dos"]);
    let one = row(&mut app, "Uno");
    click(&mut app, one);
    app.pass(DONE);
    click(&mut app, "detail-completed");
    app.cx.update(|window, cx| window.simulate_next_frame(cx));
    app.frame();
    assert!(
        app.cx
            .update(|window, cx| window.simulate_next_frame(cx) > 0)
    );
    assert!(!asks_for_frames(&mut app));
    // Another task, already drawn as it is: its box does not move.
    let two = row(&mut app, "Dos");
    click(&mut app, two);
    assert!(!asks_for_frames(&mut app));
}
