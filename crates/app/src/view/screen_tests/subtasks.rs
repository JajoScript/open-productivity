// SPDX-License-Identifier: GPL-3.0-or-later

//! The steps of a task: written, completed, renamed, moved and deleted in its detail, with the
//! pointer and the keyboard, kept on leaving it, and counted in the rows.

use gpui_kit::test::TestEventExt as _;
use gpui_kit::{ClipboardItem, MouseButton, Point, Role};
use open_productivity_core::{Language, TaskId};

use super::drag::{drag, hold, line, release, run_frames};
use super::sync::{SECOND, Spy, launch};
use super::tasks::{
    add_all, block_saving, click, has_focus, key, on_tasks, row, switch_windows, titles,
};
use super::*;
use crate::screens::tasks::list::row_id;
use crate::state::{Section, TaskList};
use crate::testing::{machine, open_on};

const WIDE: (f32, f32) = (1200., 760.);

/// A task "Uno" with these steps, and "Dos" with none, its detail open.
fn with_steps<'a>(
    cx: &'a mut TestAppContext,
    tmp: &tempfile::TempDir,
    window: (f32, f32),
    steps: &[&str],
) -> Started<'a> {
    let mut app = on_tasks(cx, tmp, "es", window);
    add_all(&mut app, &["Uno", "Dos"]);
    open(&mut app, "Uno");
    for step in steps {
        add_step(&mut app, step);
    }
    app
}

fn open(app: &mut Started, title: &str) {
    let id = row(app, title);
    click(app, id);
}

/// Writes in the field of the steps, without Enter.
fn write_step(app: &mut Started, text: &str) {
    click(app, "step-new");
    app.cx.update(|window, cx| window.input(text, cx));
    app.frame();
}

fn add_step(app: &mut Started, text: &str) {
    write_step(app, text);
    key(app, "enter");
}

/// The steps of a task, each with whether it is completed.
fn steps(app: &mut Started, task: &str) -> Vec<(String, bool)> {
    app.view.read_with(app.cx, |v, _| {
        v.session
            .tasks()
            .iter()
            .find(|t| t.title == task)
            .unwrap_or_else(|| panic!("no task {task:?}"))
            .subtasks
            .iter()
            .map(|step| (step.title.clone(), step.completed_at.is_some()))
            .collect()
    })
}

fn names(app: &mut Started, task: &str) -> Vec<String> {
    steps(app, task).into_iter().map(|(name, _)| name).collect()
}

/// The id of a control of the step with that text.
fn part(app: &mut Started, part: &str, step: &str) -> ElementId {
    let id: TaskId = app.view.read_with(app.cx, |v, _| {
        v.session
            .tasks()
            .iter()
            .flat_map(|task| &task.subtasks)
            .find(|s| s.title == step)
            .unwrap_or_else(|| panic!("no step {step:?}"))
            .id
    });
    ElementId::Name(format!("step-{part}-{id}").into())
}

/// What the field of the steps has.
fn field(app: &mut Started) -> String {
    app.view.read_with(app.cx, |v, cx| v.step_field(cx))
}

fn typing_step(app: &mut Started) -> bool {
    app.cx
        .update(|window, cx| app.view.read_with(cx, |v, cx| v.typing_step(window, cx)))
}

fn has_part_focus(app: &mut Started, control: &str, step: &str) -> bool {
    let id = part(app, control, step);
    has_focus(app, id)
}

fn click_part(app: &mut Started, control: &str, step: &str) {
    let id = part(app, control, step);
    click(app, id);
}

fn bounds(app: &mut Started, id: impl Into<ElementId>) -> Bounds<Pixels> {
    let id = id.into();
    app.cx.update(|window, _| window.find(id).bounds())
}

/// Something has the focus after Tab.
fn tab_reaches(app: &mut Started) -> bool {
    key(app, "tab");
    app.cx.update(|window, cx| window.focused(cx).is_some())
}

/// Writes over what the open field has.
fn retype(app: &mut Started, text: &str) {
    key(app, "ctrl-a");
    key(app, "backspace");
    if !text.is_empty() {
        app.cx.update(|window, cx| window.input(text, cx));
        app.frame();
    }
}

fn stored_steps(tmp: &tempfile::TempDir, task: &str) -> Vec<String> {
    let mut session = Session::start(dirs(tmp), Some("es".into()));
    session.go_to(Section::Tasks(TaskList::Inbox));
    session
        .tasks()
        .iter()
        .find(|t| t.title == task)
        .unwrap_or_else(|| panic!("no task {task:?}"))
        .subtasks
        .iter()
        .map(|step| step.title.clone())
        .collect()
}

#[gpui_kit::test]
fn enter_adds_at_the_end_and_leaves_the_field_ready(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = on_tasks(cx, &tmp, locale, WIDE);
        add_all(&mut app, &["Uno"]);
        open(&mut app, "Uno");
        assert!(app.present("step-add"));
        assert!(!app.present("steps-list"), "only the heading and the field");
        assert!(!app.present("steps-done"));
        // Over the group.
        assert!(bounds(&mut app, "steps").bottom() < bounds(&mut app, "detail-group").top());

        add_step(&mut app, "Medir");
        assert!(typing_step(&mut app));
        assert_eq!(field(&mut app), "");
        app.cx.update(|window, cx| window.input("Pedir cajas", cx));
        app.frame();
        key(&mut app, "enter");
        assert_eq!(names(&mut app, "Uno"), ["Medir", "Pedir cajas"]);
        assert_eq!(app.label("steps-done"), text::of_count(language, 0, 2));
        assert_eq!(app.label("steps-list"), text::subtasks(language));
        let medir = part(&mut app, "text", "Medir");
        assert_eq!(
            app.label(medir),
            text::subtask_name(language, "Medir", false, 1, 2)
        );
        let medir = part(&mut app, "row", "Medir");
        app.cx.update(|window, _| {
            assert_eq!(window.find(medir).role(), Some(Role::ListItem));
        });

        // Nothing is nothing.
        key(&mut app, "enter");
        app.cx.update(|window, cx| window.input("   ", cx));
        app.frame();
        key(&mut app, "enter");
        assert_eq!(names(&mut app, "Uno").len(), 2);
        assert!(!app.present("notice"));

        // A pasted text of several lines is one step.
        key(&mut app, "ctrl-a");
        app.cx
            .write_to_clipboard(ClipboardItem::new_string("Armar\nla mesa".into()));
        key(&mut app, "ctrl-v");
        key(&mut app, "enter");
        assert_eq!(names(&mut app, "Uno")[2], "Armar la mesa");

        // Steps are not tasks.
        assert_eq!(titles(&mut app, false), ["Uno"]);
        assert_eq!(
            app.label("tasks-count"),
            text::pending_with_shortcut(language, 1, TaskList::Inbox)
        );
    }
}

#[gpui_kit::test]
fn esc_empties_the_field_first_and_then_closes_the_detail(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = with_steps(cx, &tmp, WIDE, &[]);
    write_step(&mut app, "a medias");
    key(&mut app, "escape");
    assert_eq!(field(&mut app), "");
    assert!(app.present("detail"));
    assert!(typing_step(&mut app));
    key(&mut app, "escape");
    assert!(!app.present("detail"));
    let uno = row(&mut app, "Uno");
    assert!(has_focus(&mut app, uno));
    assert!(names(&mut app, "Uno").is_empty());
}

#[gpui_kit::test]
fn the_field_stays_in_view_as_the_list_grows(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = with_steps(cx, &tmp, SMALL, &[]);
    click(&mut app, "step-new");
    for n in 0..14 {
        app.cx
            .update(|window, cx| window.input(&format!("Paso {n}"), cx));
        app.frame();
        key(&mut app, "enter");
        app.frame();
    }
    assert!(typing_step(&mut app));
    let (add, footer) = (
        bounds(&mut app, "step-add"),
        bounds(&mut app, "detail-delete"),
    );
    assert!(add.bottom() <= footer.top(), "{add:?} {footer:?}");
    assert!(add.top() > px(0.));
}

#[gpui_kit::test]
fn a_long_text_wraps_and_is_not_cut(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let long = "una subtarea con un texto tan largo que no cabe en una sola linea del detalle";
    let mut app = with_steps(cx, &tmp, WIDE, &["Corta", long]);
    let short = part(&mut app, "row", "Corta");
    let tall = part(&mut app, "row", long);
    assert!(bounds(&mut app, tall).size.height > bounds(&mut app, short).size.height);
}

#[gpui_kit::test]
fn the_box_completes_in_place_by_click_space_and_enter(cx: &mut TestAppContext) {
    for window in [WIDE, SMALL] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = with_steps(cx, &tmp, window, &["Medir", "Pedir"]);
        click_part(&mut app, "check", "Medir");
        assert_eq!(
            steps(&mut app, "Uno"),
            [("Medir".into(), true), ("Pedir".into(), false)]
        );
        let check = part(&mut app, "check", "Medir");
        app.cx.update(|w, _| {
            assert_eq!(w.find(check.clone()).checked(), Some(true));
        });
        key(&mut app, "space");
        assert!(!steps(&mut app, "Uno")[0].1);
        key(&mut app, "enter");
        assert!(steps(&mut app, "Uno")[0].1);
        assert!(has_focus(&mut app, check));
        assert!(
            titles(&mut app, true).is_empty(),
            "the task is not completed"
        );
        assert_eq!(app.label("steps-done"), "1 de 2");
        click_part(&mut app, "check", "Pedir");
        assert!(titles(&mut app, true).is_empty(), "also with the last one");
        // Space on the text completes too, as in the rows, and opens nothing.
        key(&mut app, "tab");
        assert!(has_part_focus(&mut app, "text", "Pedir"));
        key(&mut app, "space");
        assert!(!steps(&mut app, "Uno")[1].1);
        assert!(!app.present("step-field"));
        key(&mut app, "space");
        click(&mut app, "detail-completed");
        assert_eq!(titles(&mut app, true), ["Uno"]);
        assert_eq!(
            steps(&mut app, "Uno"),
            [("Medir".into(), true), ("Pedir".into(), true)]
        );
    }
}

#[gpui_kit::test]
fn a_click_or_enter_edits_the_text_and_esc_takes_it_back(cx: &mut TestAppContext) {
    for window in [WIDE, SMALL] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = with_steps(cx, &tmp, window, &["Medir", "Pedir"]);
        let medir = part(&mut app, "row", "Medir");
        let height = bounds(&mut app, medir.clone()).size.height;
        click_part(&mut app, "text", "Medir");
        assert!(app.present("step-field"));
        app.frame();
        assert_eq!(
            bounds(&mut app, medir).size.height,
            height,
            "the row does not grow with the field"
        );
        app.cx.update(|window, cx| window.input(" la pared", cx));
        app.frame();
        key(&mut app, "enter");
        assert!(!app.present("step-field"), "Enter does not open it again");
        assert_eq!(names(&mut app, "Uno"), ["Medir la pared", "Pedir"]);
        assert!(has_part_focus(&mut app, "text", "Medir la pared"));

        key(&mut app, "enter");
        assert!(app.present("step-field"));
        retype(&mut app, "otra cosa");
        key(&mut app, "escape");
        assert!(!app.present("step-field"));
        assert!(app.present("detail"), "Esc only cancels");
        assert_eq!(names(&mut app, "Uno"), ["Medir la pared", "Pedir"]);
        assert!(has_part_focus(&mut app, "text", "Medir la pared"));
        assert!(tab_reaches(&mut app));

        // Empty, it goes back to the one before.
        click_part(&mut app, "text", "Pedir");
        retype(&mut app, "  ");
        key(&mut app, "enter");
        assert_eq!(names(&mut app, "Uno"), ["Medir la pared", "Pedir"]);
        assert!(!app.present("notice"));

        // Leaving it saves.
        click_part(&mut app, "text", "Pedir");
        retype(&mut app, "Pedir cajas");
        click(&mut app, "step-new");
        assert!(!app.present("step-field"));
        assert_eq!(names(&mut app, "Uno"), ["Medir la pared", "Pedir cajas"]);
        assert!(typing_step(&mut app), "the focus stays where it went");

        // Also going on to another step.
        click_part(&mut app, "text", "Pedir cajas");
        retype(&mut app, "Pedir");
        click_part(&mut app, "text", "Medir la pared");
        app.frame();
        assert_eq!(names(&mut app, "Uno"), ["Medir la pared", "Pedir"]);
        assert!(app.present("step-field"));
    }
}

#[gpui_kit::test]
fn delete_and_the_button_delete_and_the_focus_goes_on(cx: &mut TestAppContext) {
    for window in [WIDE, SMALL] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = with_steps(cx, &tmp, window, &["A", "B", "C", "D"]);
        click_part(&mut app, "check", "B");
        key(&mut app, "delete");
        assert_eq!(names(&mut app, "Uno"), ["A", "C", "D"]);
        assert!(has_part_focus(&mut app, "text", "C"), "to the next");
        click_part(&mut app, "delete", "D");
        assert!(has_part_focus(&mut app, "text", "C"), "else the one before");
        key(&mut app, "delete");
        assert!(has_part_focus(&mut app, "text", "A"));
        key(&mut app, "delete");
        assert!(names(&mut app, "Uno").is_empty());
        assert!(typing_step(&mut app), "else the field");
        assert!(tab_reaches(&mut app));

        // Not while its text is being changed.
        add_step(&mut app, "E");
        click_part(&mut app, "text", "E");
        key(&mut app, "delete");
        assert_eq!(names(&mut app, "Uno"), ["E"]);
    }
}

#[gpui_kit::test]
fn the_button_is_seen_under_the_pointer_and_with_the_focus_inside(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = with_steps(cx, &tmp, WIDE, &["A", "B"]);
    let shown_a = part(&mut app, "delete-shown", "A");
    let shown_b = part(&mut app, "delete-shown", "B");
    assert!(!app.present(shown_a.clone()));
    let row_b = part(&mut app, "row", "B");
    let at = bounds(&mut app, row_b).center();
    app.cx
        .update(|window, cx| window.pointer_move(at, None, cx));
    app.frame();
    app.frame();
    assert!(app.present(shown_b.clone()));
    assert!(!app.present(shown_a.clone()));
    click_part(&mut app, "check", "A");
    app.frame();
    assert!(app.present(shown_a));
    // Tab goes to it from the text.
    key(&mut app, "tab");
    assert!(has_part_focus(&mut app, "text", "A"));
    key(&mut app, "tab");
    assert!(has_part_focus(&mut app, "delete", "A"));
    key(&mut app, "enter");
    assert_eq!(names(&mut app, "Uno"), ["B"]);
}

#[gpui_kit::test]
fn the_arrows_walk_the_steps_and_alt_moves_them(cx: &mut TestAppContext) {
    for window in [WIDE, SMALL] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = with_steps(cx, &tmp, window, &["A", "B", "C"]);
        click_part(&mut app, "check", "B");
        click_part(&mut app, "check", "A");
        key(&mut app, "down");
        assert!(has_part_focus(&mut app, "check", "B"));
        key(&mut app, "down");
        key(&mut app, "down");
        assert!(has_part_focus(&mut app, "check", "C"));
        key(&mut app, "up");
        assert!(has_part_focus(&mut app, "check", "B"));
        key(&mut app, "tab");
        key(&mut app, "up");
        assert!(has_part_focus(&mut app, "text", "A"));

        // The completed ones count too.
        key(&mut app, "alt-down");
        app.frame();
        assert_eq!(names(&mut app, "Uno"), ["B", "A", "C"]);
        assert!(has_part_focus(&mut app, "text", "A"), "the focus follows");
        assert_eq!(said(&mut app), "A: posición 2 de 3");
        let a = part(&mut app, "text", "A");
        assert_eq!(app.label(a), "A, completada, 2 de 3");
        key(&mut app, "alt-down");
        key(&mut app, "alt-down");
        assert_eq!(names(&mut app, "Uno"), ["B", "C", "A"]);
        key(&mut app, "alt-up");
        assert_eq!(names(&mut app, "Uno"), ["B", "A", "C"]);
        assert_eq!(said(&mut app), "A: posición 2 de 3");
        // The order of the tasks is not touched.
        assert_eq!(titles(&mut app, false), ["Uno", "Dos"]);
    }
}

fn said(app: &mut Started) -> String {
    app.view
        .read_with(app.cx, |v, _| v.announcement.to_string())
}

/// A point `fraction` of the way down the row of a step, over its text.
fn over(app: &mut Started, step: &str, fraction: f32) -> Point<Pixels> {
    let id = part(app, "row", step);
    let row = bounds(app, id);
    point(row.center().x, row.top() + row.size.height * fraction)
}

#[gpui_kit::test]
fn steps_are_ordered_by_dragging(cx: &mut TestAppContext) {
    for window in [WIDE, SMALL] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = with_steps(cx, &tmp, window, &["A", "B", "C"]);
        click_part(&mut app, "check", "C");
        let from = over(&mut app, "C", 0.5);
        let to = over(&mut app, "A", 0.2);
        hold(&mut app, from, to);
        assert!(line(&mut app).is_some());
        let copy = bounds(&mut app, "drag-copy");
        assert!(copy.right() <= px(window.0), "{copy:?}");
        let trash = part(&mut app, "delete-shown", "C");
        assert!(!app.present(trash));
        release(&mut app, to);
        assert_eq!(names(&mut app, "Uno"), ["C", "A", "B"]);
        assert!(!app.present("step-field"), "a drop is not a click");
        assert!(has_part_focus(&mut app, "text", "C"));
        assert_eq!(said(&mut app), "C: posición 1 de 3");
        assert!(tab_reaches(&mut app));

        // Esc cancels and leaves the detail.
        let from = over(&mut app, "C", 0.5);
        let to = over(&mut app, "B", 0.8);
        hold(&mut app, from, to);
        assert!(line(&mut app).is_some());
        key(&mut app, "escape");
        release(&mut app, to);
        assert!(app.present("detail"));
        assert_eq!(names(&mut app, "Uno"), ["C", "A", "B"]);
        assert!(tab_reaches(&mut app));

        // Out of the section nothing changes.
        let from = over(&mut app, "C", 0.5);
        let header = bounds(&mut app, "detail-close").center();
        hold(&mut app, from, header);
        assert!(line(&mut app).is_none());
        release(&mut app, header);
        let outside = point(px(window.0 + 50.), px(300.));
        let from = over(&mut app, "C", 0.5);
        drag(&mut app, from, outside);
        assert_eq!(names(&mut app, "Uno"), ["C", "A", "B"]);
        assert_eq!(titles(&mut app, false), ["Uno", "Dos"]);
    }
}

#[gpui_kit::test]
fn a_step_does_not_go_to_the_list_nor_a_task_to_the_steps(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = with_steps(cx, &tmp, WIDE, &["A", "B"]);
    let dos = row(&mut app, "Dos");
    let onto = bounds(&mut app, dos.clone()).center();
    let from = over(&mut app, "A", 0.5);
    hold(&mut app, from, onto);
    assert!(line(&mut app).is_none());
    release(&mut app, onto);
    let inbox = point(px(250.), bounds(&mut app, "tasks-title").center().y);
    let from = over(&mut app, "A", 0.5);
    drag(&mut app, from, inbox);
    assert_eq!(names(&mut app, "Uno"), ["A", "B"]);
    assert!(names(&mut app, "Dos").is_empty());

    let from = bounds(&mut app, dos).center();
    let to = over(&mut app, "A", 0.2);
    hold(&mut app, from, to);
    assert!(line(&mut app).is_none());
    release(&mut app, to);
    assert_eq!(titles(&mut app, false), ["Uno", "Dos"]);
    assert_eq!(names(&mut app, "Uno"), ["A", "B"]);
}

#[gpui_kit::test]
fn a_click_with_a_wobble_still_edits(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = with_steps(cx, &tmp, WIDE, &["A", "B"]);
    let from = over(&mut app, "A", 0.5);
    app.cx.update(|window, cx| {
        window.pointer_move(from, None, cx);
        window.pointer_down(from, MouseButton::Left, cx);
        window.pointer_move(point(from.x + px(1.), from.y), Some(MouseButton::Left), cx);
        assert!(!cx.has_active_drag());
    });
    release(&mut app, from);
    assert!(app.present("step-field"));
}

#[gpui_kit::test]
fn the_detail_scrolls_by_itself_while_a_step_is_dragged(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let names_of: Vec<String> = (0..14).map(|n| format!("Paso {n}")).collect();
    let listed: Vec<&str> = names_of.iter().map(String::as_str).collect();
    let mut app = with_steps(cx, &tmp, SMALL, &listed);
    click(&mut app, "detail-close");
    open(&mut app, "Uno");
    let from = over(&mut app, "Paso 0", 0.5);
    let footer = bounds(&mut app, "detail-delete");
    let near = point(from.x, footer.top() - px(16.));
    hold(&mut app, from, near);
    let before = offset(&mut app);
    run_frames(&mut app, Duration::from_millis(400));
    assert!(offset(&mut app) < before - px(50.));
    key(&mut app, "escape");
    release(&mut app, near);
}

fn offset(app: &mut Started) -> Pixels {
    app.view.read_with(app.cx, |v, _| v.detail_offset())
}

/// Leaves a step being edited and another one written and not added.
fn leave_both(app: &mut Started) {
    write_step(app, "agregada");
    click_part(app, "text", "A");
    retype(app, "cambiada");
}

#[gpui_kit::test]
fn what_is_written_is_kept_on_leaving_and_goes_to_its_task(cx: &mut TestAppContext) {
    for window in [WIDE, SMALL] {
        // By closing, by another task, by another list and by another section.
        for way in 0..5 {
            let tmp = tempfile::tempdir().unwrap();
            let mut app = with_steps(cx, &tmp, window, &["A"]);
            leave_both(&mut app);
            match way {
                0 => click(&mut app, "detail-close"),
                1 => {
                    let dos = row_of(&mut app, "Dos");
                    app.cx.update(|window, cx| {
                        app.view.update(cx, |v, cx| v.open_detail(dos, window, cx))
                    });
                    app.frame();
                }
                2 => key(&mut app, "ctrl-1"),
                3 => click(&mut app, "nav-home"),
                _ => {
                    // The window is closed.
                    app.cx.update(|window, cx| {
                        app.view.update(cx, |v, cx| v.request_close(window, cx))
                    });
                    app.frame();
                }
            }
            app.frame();
            assert_eq!(
                stored_steps(&tmp, "Uno"),
                ["cambiada", "agregada"],
                "way {way}"
            );
            assert!(stored_steps(&tmp, "Dos").is_empty());
            assert!(tab_reaches(&mut app), "way {way}");
        }
    }
}

fn row_of(app: &mut Started, title: &str) -> TaskId {
    app.view.read_with(app.cx, |v, _| {
        v.session
            .tasks()
            .iter()
            .find(|task| task.title == title)
            .unwrap()
            .id
    })
}

#[gpui_kit::test]
fn the_rows_say_how_many_are_done_in_every_list(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = on_tasks(cx, &tmp, locale, WIDE);
        add_all(&mut app, &["Uno", "Dos"]);
        open(&mut app, "Uno");
        add_step(&mut app, "A");
        add_step(&mut app, "B");
        click_part(&mut app, "check", "A");
        let uno = row(&mut app, "Uno");
        let dos = row(&mut app, "Dos");
        let said = |done, count| format!("Uno, {}", text::subtasks_done(language, done, count));
        assert_eq!(app.label(uno.clone()), said(1, 2));
        assert_eq!(app.label(dos), "Dos");
        click(&mut app, "detail-close");
        key(&mut app, "ctrl-4");
        assert_eq!(app.label(uno.clone()), said(1, 2), "All");
        assert!(app.present("row-steps"));
        open(&mut app, "Uno");
        click_part(&mut app, "check", "B");
        assert_eq!(app.label(uno.clone()), said(2, 2));
        // The counts of pending tasks leave the steps out.
        assert_eq!(
            app.label("tasks-count"),
            text::pending_with_shortcut(language, 2, TaskList::All)
        );
    }
}

#[gpui_kit::test]
fn deleting_the_task_says_how_many_steps_go_with_it(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = with_steps(cx, &tmp, WIDE, &[]);
    for (step, asked) in [
        (None, "¿Eliminar la tarea?"),
        (Some("A"), "¿Eliminar esta tarea y su subtarea?"),
        (Some("B"), "¿Eliminar esta tarea y sus 2 subtareas?"),
    ] {
        if let Some(step) = step {
            add_step(&mut app, step);
        }
        click(&mut app, "detail-delete");
        assert_eq!(app.label("detail-confirm"), asked);
        click(&mut app, "delete-cancel");
    }
    assert_eq!(
        text::delete_question(Language::En, 2),
        "Delete this task and its 2 subtasks?"
    );
    write_step(&mut app, "a medias");
    click(&mut app, "detail-delete");
    click(&mut app, "delete-confirm");
    assert_eq!(titles(&mut app, false), ["Dos"]);
    let dos: ElementId = row(&mut app, "Dos");
    assert!(has_focus(&mut app, dos));
}

#[gpui_kit::test]
fn a_change_of_steps_is_published(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let spy = Spy::default();
    let computer = machine(tmp.path(), "a");
    let root = tmp.path().join("ws").join("Mine");
    let mut session = open_on(&computer, &root);
    session.create(&root);
    let id = session.add_task_in("Uno", None, None).unwrap();
    session.go_to(Section::Tasks(TaskList::Inbox));
    drop(session);
    let mut app = launch(cx, computer.dirs.clone(), "es", &spy, WIDE);
    app.cx.run_until_parked();
    app.frame();
    key(&mut app, "ctrl-2");
    app.pass(5 * SECOND);
    let before = spy.started().len();
    click(&mut app, row_id(id));
    add_step(&mut app, "A");
    app.pass(5 * SECOND);
    assert_eq!(spy.started().len(), before + 1);
}

#[gpui_kit::test]
fn switching_windows_keeps_the_step_being_edited(cx: &mut TestAppContext) {
    for window in [WIDE, SMALL] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = with_steps(cx, &tmp, window, &["A"]);
        click_part(&mut app, "text", "A");
        app.cx.update(|window, cx| window.input(" med", cx));
        app.frame();
        switch_windows(&mut app);
        assert!(app.present("step-field"));
        app.cx.update(|window, cx| window.input("io", cx));
        app.frame();
        key(&mut app, "enter");
        assert_eq!(names(&mut app, "Uno"), ["A medio"]);
        assert!(has_part_focus(&mut app, "text", "A medio"));
    }
}

#[gpui_kit::test]
fn a_step_that_cannot_be_saved_stays_in_its_field(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = with_steps(cx, &tmp, WIDE, &["A", "B"]);
    let lock = block_saving(&tmp);
    click_part(&mut app, "text", "A");
    retype(&mut app, "cambiada");
    key(&mut app, "enter");
    assert!(app.present("step-field"));
    assert!(
        app.label("notice")
            .starts_with("No se pudo guardar la tarea")
    );
    // Also leaving it, and going to another step: what was written is still there.
    click(&mut app, "step-new");
    click_part(&mut app, "text", "B");
    assert_eq!(
        app.view.read_with(app.cx, |v, cx| v.step_edited(cx)),
        "cambiada"
    );
    std::fs::remove_dir(&lock).unwrap();
    click(&mut app, "step-field");
    key(&mut app, "enter");
    assert!(!app.present("step-field"));
    assert_eq!(names(&mut app, "Uno"), ["cambiada", "B"]);
    assert!(!app.present("notice"));
}

#[gpui_kit::test]
fn closing_with_a_step_that_cannot_be_saved_closes_as_with_the_note(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = with_steps(cx, &tmp, WIDE, &["A"]);
    let _lock = block_saving(&tmp);
    click_part(&mut app, "text", "A");
    retype(&mut app, "cambiada");
    click(&mut app, "detail-close");
    assert!(!app.present("detail"));
    assert!(app.present("notice"));
    assert_eq!(names(&mut app, "Uno"), ["A"]);
}

#[gpui_kit::test]
fn the_row_of_a_long_step_is_as_tall_while_it_is_edited(cx: &mut TestAppContext) {
    let two = "una subtarea con un texto tan largo que no cabe en una sola linea";
    let many = [two; 9].join(" ");
    for window in [WIDE, SMALL] {
        for long in [two, many.as_str()] {
            let tmp = tempfile::tempdir().unwrap();
            let mut app = with_steps(cx, &tmp, window, &[long]);
            let row = part(&mut app, "row", long);
            let height = bounds(&mut app, row.clone()).size.height;
            // Over the start of the text: the middle of a tall row may be out of view.
            let from = bounds(&mut app, row.clone()).origin + point(px(80.), px(12.));
            app.cx.update(|window, cx| {
                window.pointer_move(from, None, cx);
                window.pointer_down(from, MouseButton::Left, cx);
                window.pointer_up(from, MouseButton::Left, cx);
            });
            app.cx.run_until_parked();
            run_frames(&mut app, Duration::from_millis(100));
            assert!(app.present("step-field"));
            let edited = bounds(&mut app, row).size.height;
            assert!(
                (edited - height).abs() <= px(1.),
                "{window:?}: {edited:?} and not {height:?}"
            );
        }
    }
}

#[gpui_kit::test]
fn the_box_and_the_button_of_the_step_being_edited_work(cx: &mut TestAppContext) {
    for window in [WIDE, SMALL] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = with_steps(cx, &tmp, window, &["A", "B"]);
        click_part(&mut app, "text", "A");
        retype(&mut app, "cambiada");
        click_part(&mut app, "check", "A");
        assert_eq!(
            steps(&mut app, "Uno"),
            [("cambiada".into(), true), ("B".into(), false)]
        );
        assert!(!app.present("step-field"));
        click_part(&mut app, "text", "cambiada");
        retype(&mut app, "otra");
        click_part(&mut app, "delete", "cambiada");
        assert_eq!(names(&mut app, "Uno"), ["B"]);
        assert!(has_part_focus(&mut app, "text", "B"));
    }
}

#[gpui_kit::test]
fn the_rows_of_today_scheduled_and_a_group_say_the_steps_done(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let group = {
        let mut session = Session::start(dirs(&tmp), Some("es".into()));
        session.create(&tmp.path().join("ws").join("Mine"));
        let group = session.add_group("Hogar", None).unwrap();
        // The day of the clock of the tests.
        let today = open_productivity_core::dates::Date::constant(2026, 12, 12);
        let task = session
            .add_task_in("Uno", Some(group), Some(today))
            .unwrap();
        let step = session.add_subtask(&task, "A").unwrap();
        session.add_subtask(&task, "B").unwrap();
        session.set_subtask_completed(&step, true);
        group
    };
    let mut app = start(cx, &tmp, "es", None, window_size(WIDE.0, WIDE.1));
    app.cx.run_until_parked();
    app.frame();
    key(&mut app, "ctrl-2");
    let steps = text::subtasks_done(Language::Es, 1, 2);
    let group_row = crate::screens::tasks::task_panel::group_row_id(group);
    for (list, keys) in [
        ("today", Some("ctrl-1")),
        ("scheduled", Some("ctrl-3")),
        ("group", None),
    ] {
        match keys {
            Some(keys) => key(&mut app, keys),
            None => click(&mut app, group_row.clone()),
        }
        let uno = row(&mut app, "Uno");
        assert!(app.label(uno).ends_with(&steps), "{list}");
        assert!(app.present("row-steps"), "{list}");
    }
}

#[gpui_kit::test]
fn the_copy_of_a_step_stays_inside_the_window(cx: &mut TestAppContext) {
    for (w, h) in [WIDE, SMALL] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = with_steps(cx, &tmp, (w, h), &["A", "B", "C"]);
        let from = over(&mut app, "A", 0.5);
        for to in [point(px(w - 4.), from.y), point(px(w - 4.), px(h - 4.))] {
            hold(&mut app, from, to);
            let copy = bounds(&mut app, "drag-copy");
            assert!(
                copy.right() <= px(w) && copy.bottom() <= px(h),
                "{to:?}: {copy:?}"
            );
            assert!(!copy.contains(&to), "{to:?}: {copy:?}");
            key(&mut app, "escape");
            release(&mut app, to);
        }
    }
}
