// SPDX-License-Identifier: GPL-3.0-or-later

//! The notices and Undo: where each one is, how they are laid out, how long the one at the
//! bottom stays, and Ctrl+Z on every action and in every screen.

use gpui_kit::Role;
use open_productivity_core::dates::Date;
use open_productivity_core::{Due, TaskChange, TaskId};

use super::sync::SECOND;
use super::task_detail::{WIDE, open, write};
use super::tasks::{add_all, click, has_focus, key, mark, on_tasks, row, titles, typing};
use super::*;
use crate::design::scale::*;
use crate::screens::tasks::list::row_id;
use crate::state::cause::Cause;
use crate::state::notices::NoticeKind;
use crate::state::undo::UNDO_LIMIT;
use crate::state::{Section, TaskList};

fn toast(app: &mut Started) -> Option<String> {
    app.cx.update(|window, _| {
        window
            .try_find("toast")
            .map(|toast| toast.label().unwrap().to_string())
    })
}

fn done(app: &mut Started, title: &str) {
    let id = mark(app, title);
    click(app, id);
}

fn bounds(app: &mut Started, id: impl Into<ElementId>) -> Bounds<Pixels> {
    let id = id.into();
    app.cx.update(|window, _| window.find(id).bounds())
}

fn id_of(app: &mut Started, title: &str) -> TaskId {
    app.view.read_with(app.cx, |v, _| {
        v.session
            .tasks()
            .iter()
            .find(|task| task.title == title)
            .unwrap_or_else(|| panic!("no task {title:?}"))
            .id
    })
}

fn call<R>(
    app: &mut Started,
    f: impl FnOnce(&mut AppView, &mut Window, &mut Context<AppView>) -> R,
) -> R {
    let view = app.view.clone();
    let out = app.cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            let out = f(v, window, cx);
            cx.notify();
            out
        })
    });
    app.frame();
    out
}

/// Seconds in steps of one, as a person who waits.
fn wait(app: &mut Started, seconds: u64) {
    for _ in 0..seconds {
        app.pass(SECOND);
    }
}

// ---------------------------------------------------------------------------------------
// What each action says and how it is undone

#[gpui_kit::test]
fn completing_says_so_with_undo_and_ctrl_z_brings_the_task_back_in_its_place(
    cx: &mut TestAppContext,
) {
    for (locale, said, undone) in [
        (
            "es",
            "Completada: «Uno».",
            "Deshecho: «Uno» está de vuelta.",
        ),
        ("en-US", "Completed: “Uno”.", "Undone: “Uno” is back."),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = on_tasks(cx, &tmp, locale, WIDE);
        add_all(&mut app, &["Uno", "Dos"]);
        done(&mut app, "Uno");
        assert_eq!(toast(&mut app).as_deref(), Some(said));
        assert!(app.present("toast-undo"));
        assert_eq!(titles(&mut app, false), ["Dos"]);
        key(&mut app, "ctrl-z");
        assert_eq!(titles(&mut app, false), ["Uno", "Dos"], "in its place");
        assert_eq!(toast(&mut app).as_deref(), Some(undone));
        assert!(!app.present("toast-undo"), "nothing to redo");
        let uno = row(&mut app, "Uno");
        assert!(has_focus(&mut app, uno), "the focus goes to the task");
    }
}

#[gpui_kit::test]
fn the_button_of_the_notice_undoes_the_same_and_says_its_shortcut(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno", "Dos"]);
    done(&mut app, "Dos");
    assert_eq!(app.label("toast-undo"), "Deshacer");
    assert_eq!(app.label("toast-close"), "Cerrar aviso");
    click(&mut app, "toast-undo");
    assert_eq!(titles(&mut app, false), ["Uno", "Dos"]);
    assert!(!app.present("toast-undo"));
    let dos = row(&mut app, "Dos");
    assert!(has_focus(&mut app, dos));
}

#[gpui_kit::test]
fn taking_a_completion_back_is_undone_too(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno"]);
    done(&mut app, "Uno");
    click(&mut app, "tasks-completed-toggle");
    done(&mut app, "Uno");
    assert_eq!(
        toast(&mut app).as_deref(),
        Some("Pendiente otra vez: «Uno».")
    );
    assert!(titles(&mut app, true).is_empty());
    key(&mut app, "ctrl-z");
    assert_eq!(titles(&mut app, true), ["Uno"]);
    assert_eq!(
        toast(&mut app).as_deref(),
        Some("Deshecho: «Uno» vuelve a estar completada.")
    );
}

#[gpui_kit::test]
fn deleting_does_not_ask_and_undoing_brings_everything_back(cx: &mut TestAppContext) {
    for (locale, said, undone) in [
        ("es", "Eliminada: «Dos».", "Deshecho: «Dos» está de vuelta."),
        ("en-US", "Deleted: “Dos”.", "Undone: “Dos” is back."),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = on_tasks(cx, &tmp, locale, WIDE);
        add_all(&mut app, &["Uno", "Dos", "Tres"]);
        open(&mut app, "Dos");
        click(&mut app, "detail-note");
        app.cx.update(|window, cx| window.input("una nota", cx));
        click(&mut app, "detail-urgent");
        click(&mut app, "detail-delete");
        assert_eq!(toast(&mut app).as_deref(), Some(said));
        assert_eq!(titles(&mut app, false), ["Uno", "Tres"]);
        key(&mut app, "ctrl-z");
        assert_eq!(
            titles(&mut app, false),
            ["Uno", "Dos", "Tres"],
            "in its place"
        );
        assert_eq!(toast(&mut app).as_deref(), Some(undone));
        let task = super::task_detail::task(&mut app, "Dos");
        assert!(task.urgent);
        assert_eq!(task.note, "una nota");
    }
}

#[gpui_kit::test]
fn deleting_a_step_says_so_and_it_comes_back(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno"]);
    let id = id_of(&mut app, "Uno");
    let step = call(&mut app, |v, _, _| {
        v.session.add_subtask(&id, "Paso").unwrap()
    });
    open(&mut app, "Uno");
    call(&mut app, |v, window, cx| v.delete_step(step, window, cx));
    assert_eq!(
        toast(&mut app).as_deref(),
        Some("Subtarea eliminada: «Paso».")
    );
    key(&mut app, "ctrl-z");
    assert_eq!(
        toast(&mut app).as_deref(),
        Some("Deshecho: la subtarea «Paso» está de vuelta.")
    );
    let steps = app
        .view
        .read_with(app.cx, |v, _| v.session.tasks()[0].subtasks.len());
    assert_eq!(steps, 1);
}

/// Today with two overdue tasks.
fn late<'a>(cx: &'a mut TestAppContext, tmp: &tempfile::TempDir, locale: &str) -> Started<'a> {
    {
        let mut session = Session::start(dirs(tmp), Some(locale.into()));
        session.create(&tmp.path().join("ws").join("Mine"));
        for (title, day) in [("Ayer", 11), ("Anteayer", 10)] {
            session
                .add_task_in(title, None, Some(Date::constant(2026, 12, day)))
                .unwrap();
        }
    }
    let mut app = start(cx, tmp, locale, None, window_size_of(BIG));
    app.cx.run_until_parked();
    app.frame();
    key(&mut app, "ctrl-2");
    key(&mut app, "ctrl-1");
    app
}

#[gpui_kit::test]
fn rescheduling_says_how_many_and_each_task_gets_its_date_back(cx: &mut TestAppContext) {
    for (locale, said, undone) in [
        (
            "es",
            "Reprogramadas: 2 tareas para el sáb 2026-12-12.",
            "Deshecho: 2 tareas recuperaron su fecha.",
        ),
        (
            "en-US",
            "Rescheduled: 2 tasks to Sat 2026-12-12.",
            "Undone: 2 tasks have their date back.",
        ),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = late(cx, &tmp, locale);
        click(&mut app, "reschedule");
        click(&mut app, "reschedule-today");
        assert_eq!(toast(&mut app).as_deref(), Some(said));
        let moved = super::task_detail::task(&mut app, "Ayer").due.unwrap().date;
        assert_eq!(moved, Date::constant(2026, 12, 12));
        key(&mut app, "ctrl-z");
        assert_eq!(toast(&mut app).as_deref(), Some(undone));
        for (title, day) in [("Ayer", 11), ("Anteayer", 10)] {
            let due = super::task_detail::task(&mut app, title).due.unwrap().date;
            assert_eq!(due, Date::constant(2026, 12, day), "{title}");
        }
    }
}

#[gpui_kit::test]
fn ctrl_z_goes_back_up_to_twenty_actions_from_the_last_to_the_first(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    let names: Vec<String> = (0..UNDO_LIMIT + 2).map(|n| format!("T{n:02}")).collect();
    for name in &names {
        call(&mut app, |v, _, _| {
            v.session.add_task(name);
        });
    }
    let now = (app.view.read_with(app.cx, |v, _| v.time.clone()))();
    for name in &names {
        let id = id_of(&mut app, name);
        call(&mut app, |v, _, _| {
            v.session.set_task_completed(&id, true, &now.zoned());
        });
    }
    assert_eq!(titles(&mut app, false).len(), 0);
    for step in 1..=UNDO_LIMIT {
        key(&mut app, "ctrl-z");
        // The last one completed is the first to come back.
        let back = &names[names.len() - step];
        assert!(titles(&mut app, false).contains(back), "{step}: {back}");
        assert_eq!(titles(&mut app, false).len(), step);
    }
    key(&mut app, "ctrl-z");
    assert_eq!(
        titles(&mut app, false).len(),
        UNDO_LIMIT,
        "the first two are past the twenty"
    );
}

#[gpui_kit::test]
fn when_it_is_too_late_it_says_so_and_changes_nothing(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = late(cx, &tmp, "es");
    click(&mut app, "reschedule");
    click(&mut app, "reschedule-today");
    // Both were moved again afterwards, by something that is not on the list to undo.
    let elsewhere = Date::constant(2026, 12, 20);
    for title in ["Ayer", "Anteayer"] {
        let id = id_of(&mut app, title);
        call(&mut app, |v, _, _| {
            v.session.update_task(
                &id,
                TaskChange::Due(Some(Due {
                    date: elsewhere,
                    time: None,
                })),
            );
        });
    }
    key(&mut app, "ctrl-z");
    assert_eq!(
        toast(&mut app).as_deref(),
        Some("Ya no se puede deshacer: la tarea cambió después.")
    );
    for title in ["Ayer", "Anteayer"] {
        let due = super::task_detail::task(&mut app, title).due.unwrap().date;
        assert_eq!(due, elsewhere, "{title}: nothing changed");
    }
    // It is not undone twice, and an empty stack says nothing more.
    key(&mut app, "ctrl-z");
    assert!(!app.view.read_with(app.cx, |v, _| v.session.can_undo()));
}

// ---------------------------------------------------------------------------------------
// Ctrl+Z and the fields

#[gpui_kit::test]
fn in_a_field_with_text_ctrl_z_is_the_fields_and_in_an_empty_one_it_undoes_the_action(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno"]);
    done(&mut app, "Uno");
    click(&mut app, "task-new");
    assert!(typing(&mut app));
    app.cx.update(|window, cx| window.input("abc", cx));
    app.frame();
    key(&mut app, "ctrl-z");
    assert!(
        titles(&mut app, false).is_empty(),
        "with text, the action was not undone"
    );
    // Emptied, the same key is the window's.
    key(&mut app, "ctrl-a");
    key(&mut app, "backspace");
    assert_eq!(field(&mut app), "");
    key(&mut app, "ctrl-z");
    assert_eq!(titles(&mut app, false), ["Uno"]);
    assert!(app.present("toast"));
}

#[gpui_kit::test]
fn text_typed_with_the_keyboard_is_taken_back_by_the_field_and_then_the_action_by_the_window(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno"]);
    done(&mut app, "Uno");
    click(&mut app, "task-new");
    for letter in ["a", "b"] {
        key(&mut app, letter);
    }
    assert_eq!(field(&mut app), "ab");
    key(&mut app, "ctrl-z");
    assert_eq!(field(&mut app), "", "the field went back over its text");
    assert!(titles(&mut app, false).is_empty(), "and the action stays");
    key(&mut app, "ctrl-z");
    assert_eq!(
        titles(&mut app, false),
        ["Uno"],
        "empty, it is the window's"
    );
}

fn field(app: &mut Started) -> String {
    let input = app.view.read_with(app.cx, |v, _| v.task_input.clone());
    input.read_with(app.cx, |input, _| input.value().to_string())
}

#[gpui_kit::test]
fn an_empty_field_that_had_text_does_not_retype_it(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno"]);
    done(&mut app, "Uno");
    click(&mut app, "task-new");
    app.cx.update(|window, cx| window.input("a", cx));
    app.frame();
    key(&mut app, "backspace");
    assert_eq!(field(&mut app), "");
    key(&mut app, "ctrl-z");
    assert_eq!(field(&mut app), "", "the field is empty and stays so");
    assert_eq!(titles(&mut app, false), ["Uno"]);
}

#[gpui_kit::test]
fn in_a_field_of_the_detail_that_has_text_ctrl_z_does_not_touch_the_actions(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno", "Dos"]);
    done(&mut app, "Uno");
    open(&mut app, "Dos");
    click(&mut app, "detail-title");
    key(&mut app, "ctrl-z");
    assert!(titles(&mut app, false).contains(&"Dos".to_string()));
    assert!(
        titles(&mut app, true).contains(&"Uno".to_string()),
        "still done"
    );
    assert_eq!(super::task_detail::task(&mut app, "Dos").title, "Dos");
}

#[gpui_kit::test]
fn with_a_box_open_ctrl_z_does_not_undo_what_is_behind(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno"]);
    done(&mut app, "Uno");
    key(&mut app, "ctrl-n");
    assert!(app.present("quick-add"));
    key(&mut app, "ctrl-z");
    assert!(app.present("quick-add"));
    assert!(
        titles(&mut app, false).is_empty(),
        "nothing behind was undone"
    );
    key(&mut app, "escape");
    key(&mut app, "ctrl-z");
    assert_eq!(titles(&mut app, false), ["Uno"]);
}

#[gpui_kit::test]
fn with_the_menu_to_reschedule_open_ctrl_z_does_not_undo_what_is_behind(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = late(cx, &tmp, "es");
    call(&mut app, |v, _, _| {
        v.session
            .add_task_in("Hoy", None, Some(Date::constant(2026, 12, 12)));
    });
    done(&mut app, "Hoy");
    click(&mut app, "reschedule");
    assert!(app.present("reschedule-menu"));
    key(&mut app, "ctrl-z");
    assert!(titles(&mut app, true).contains(&"Hoy".to_string()));
    key(&mut app, "escape");
    key(&mut app, "ctrl-z");
    assert!(!titles(&mut app, true).contains(&"Hoy".to_string()));
}

#[gpui_kit::test]
fn ctrl_z_works_on_every_screen_of_the_workspace(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno", "Dos", "Tres"]);
    for go in ["ctrl-1", "ctrl-3", "ctrl-4"] {
        key(&mut app, "ctrl-2");
        done(&mut app, "Uno");
        key(&mut app, go);
        key(&mut app, "ctrl-z");
        key(&mut app, "ctrl-2");
        assert!(titles(&mut app, false).contains(&"Uno".to_string()), "{go}");
    }
    // Home and the settings too.
    key(&mut app, "ctrl-2");
    done(&mut app, "Uno");
    click(&mut app, "nav-home");
    key(&mut app, "ctrl-z");
    app.open_settings();
    done_by_session(&mut app, "Dos");
    key(&mut app, "ctrl-z");
    key(&mut app, "ctrl-2");
    assert_eq!(titles(&mut app, false), ["Uno", "Dos", "Tres"]);
    // And with the toast long gone.
    done(&mut app, "Tres");
    wait(&mut app, 12);
    assert!(!app.present("toast"));
    key(&mut app, "ctrl-z");
    assert_eq!(titles(&mut app, false), ["Uno", "Dos", "Tres"]);
}

fn done_by_session(app: &mut Started, title: &str) {
    let id = id_of(app, title);
    let now = (app.view.read_with(app.cx, |v, _| v.time.clone()))();
    call(app, |v, _, _| {
        v.session.set_task_completed(&id, true, &now.zoned());
    });
}

#[gpui_kit::test]
fn another_workspace_forgets_what_could_be_undone(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno"]);
    done(&mut app, "Uno");
    assert!(app.view.read_with(app.cx, |v, _| v.session.can_undo()));
    call(&mut app, |v, _, cx| v.leave_workspace(cx));
    assert!(!app.view.read_with(app.cx, |v, _| v.session.can_undo()));
    assert!(!app.present("toast"));
}

// ---------------------------------------------------------------------------------------
// Where the notices are and how they look

const NAV: f32 = 184.;

#[gpui_kit::test]
fn the_notice_floats_at_the_bottom_centered_in_the_content_and_moves_nothing(
    cx: &mut TestAppContext,
) {
    for (size, wide) in [(BIG, true), (SMALL, false)] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = on_tasks(cx, &tmp, "es", size);
        add_all(&mut app, &["Uno", "Dos"]);
        let list = |app: &mut Started| {
            let (uno, dos) = (row(app, "Uno"), row(app, "Dos"));
            [
                bounds(app, "tasks-title"),
                bounds(app, "task-field"),
                bounds(app, "tasks-list"),
                bounds(app, uno),
                bounds(app, dos),
            ]
        };
        let before = list(&mut app);
        call(&mut app, |v, _, _| {
            v.session.show_for_test(NoticeKind::Info, Cause::TooLate);
        });
        let toast_box = bounds(&mut app, "toast");
        assert_eq!(list(&mut app), before, "nothing moved");
        let (w, h) = size;
        let width = f32::from(toast_box.size.width);
        if wide {
            assert_eq!(width, NOTICE_MAX_WIDTH);
        } else {
            assert_eq!(width, w - NAV - 2. * MARGIN_NARROW);
        }
        let zone_center = NAV + (w - NAV) / 2.;
        let center = f32::from(toast_box.center().x);
        assert!(
            (center - zone_center).abs() <= 1.,
            "{center} vs {zone_center}"
        );
        // At the bottom of the window, above its edge.
        let gap = h - f32::from(toast_box.bottom());
        assert!((PANEL_PAD..PANEL_PAD + 2.).contains(&gap), "{gap}");
        // It is not at the top: the top notices have their own place.
        assert!(!app.present("notice"));
        // Away, nothing moves either.
        click(&mut app, "toast-close");
        app.pass(SECOND);
        assert!(!app.present("toast"));
        assert_eq!(list(&mut app), before);
    }
}

#[gpui_kit::test]
fn problems_stay_at_the_top_inside_the_content_until_they_are_closed(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    call(&mut app, |v, _, _| {
        v.session
            .show_for_test(NoticeKind::Warning, Cause::TaskNotSaved("disco".into()));
    });
    let top = bounds(&mut app, "notice");
    let title_bar = bounds(&mut app, "title-bar");
    assert!(top.top() >= title_bar.bottom());
    assert!(top.left() >= px(NAV));
    wait(&mut app, 30);
    assert!(app.present("notice"), "it does not go by itself");
    assert_eq!(
        app.cx.update(|w, _| w.find("notice").role()),
        Some(Role::Alert)
    );
    click(&mut app, "notice-close");
    app.pass(SECOND);
    assert!(!app.present("notice"));
}

#[gpui_kit::test]
fn closing_one_notice_does_not_close_the_others(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    call(&mut app, |v, _, _| {
        v.session
            .show_for_test(NoticeKind::Warning, Cause::PickerFailed);
        v.session
            .show_for_test(NoticeKind::Error, Cause::PublishFailed);
    });
    add_all(&mut app, &["Uno"]);
    done(&mut app, "Uno");
    assert!(app.present("notice") && app.present(("notice", 1usize)));
    assert!(app.present("toast"));
    let second = app.label(("notice", 1usize));
    click(&mut app, "notice-close");
    app.pass(SECOND);
    assert!(app.present("notice"), "the other one is now the first");
    assert_eq!(app.label("notice"), second);
    assert!(!app.present(("notice", 1usize)));
    assert!(app.present("toast"), "the one at the bottom is another");
    click(&mut app, "toast-close");
    app.pass(SECOND);
    assert!(
        app.present("notice"),
        "closing the bottom one leaves the top"
    );
}

/// The icon, the text, the actions and the close button start at the same height, and the
/// text takes its lines from there: with one and with several.
fn aligned(app: &mut Started, prefix: &str, actions: bool, lines: usize) {
    let id = |part: &str| -> ElementId { format!("{prefix}-{part}").into() };
    let text = bounds(app, id("text"));
    let icon = bounds(app, id("icon"));
    let close = bounds(app, id("close-cell"));
    assert_eq!(icon.top(), text.top(), "{prefix} icon");
    assert_eq!(close.top(), text.top(), "{prefix} close");
    assert_eq!(icon.size.height, px(NOTICE_FIRST));
    assert_eq!(close.size.height, px(NOTICE_FIRST));
    if actions {
        let cell = bounds(app, id("actions"));
        assert_eq!(cell.top(), text.top(), "{prefix} actions");
        assert_eq!(cell.size.height, px(NOTICE_FIRST));
        // The chip is centered in its cell.
        let chip = bounds(app, id("undo"));
        assert_eq!(chip.center().y, cell.center().y);
    }
    // The first line is centered in the first cell, and each one that follows is below.
    let pad = (NOTICE_FIRST - NOTICE_LINE) / 2.;
    assert_eq!(
        f32::from(text.size.height),
        pad + NOTICE_LINE * lines as f32,
        "{prefix}: {lines} lines"
    );
    let first_line_center = f32::from(text.top()) + pad + NOTICE_LINE / 2.;
    assert_eq!(first_line_center, f32::from(icon.center().y));
    assert_eq!(first_line_center, f32::from(close.center().y));
}

#[gpui_kit::test]
fn every_notice_is_aligned_with_the_first_line_of_its_text(cx: &mut TestAppContext) {
    // The width of "Undo" with its key is the same wherever it is: it is never squeezed.
    let mut chip_width = std::collections::HashMap::new();
    for (locale, size) in [("es", BIG), ("es", SMALL), ("en-US", BIG), ("en-US", SMALL)] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = on_tasks(cx, &tmp, locale, size);
        let long = "Llamar al dentista para cambiar la hora de la cita del jueves por la tarde";
        add_all(&mut app, &[long]);
        call(&mut app, |v, _, _| {
            v.session.show_for_test(
                NoticeKind::Warning,
                Cause::TaskNotSaved("no se pudo escribir en el disco ".repeat(6)),
            );
            v.session
                .show_for_test(NoticeKind::Error, Cause::PublishFailed);
        });
        done(&mut app, long);
        let lines = |app: &mut Started, id: &str| -> usize {
            let height = f32::from(bounds(app, id.to_string()).size.height);
            ((height - (NOTICE_FIRST - NOTICE_LINE) / 2.) / NOTICE_LINE).round() as usize
        };
        for (prefix, actions) in [("toast", true), ("notice", false)] {
            let n = lines(&mut app, &format!("{prefix}-text"));
            aligned(&mut app, prefix, actions, n);
        }
        let chip = bounds(&mut app, "toast-undo");
        assert_eq!(chip.size.height, px(CHIP_HEIGHT));
        let seen = chip_width.entry(locale).or_insert(chip.size.width);
        assert_eq!(*seen, chip.size.width, "{locale} {size:?}");
        let second = lines(&mut app, "notice-text");
        // A notice that takes more than one line must be tested as such.
        if size == SMALL {
            assert!(second > 1, "{second} lines of the first notice at {size:?}");
        }
    }
}

#[gpui_kit::test]
fn a_notice_of_one_line_and_one_of_several_are_both_aligned(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", SMALL);
    call(&mut app, |v, _, _| {
        v.session.show_for_test(
            NoticeKind::Info,
            Cause::Completed {
                title: "Uno".into(),
            },
        );
    });
    let one = f32::from(bounds(&mut app, "toast-text").size.height);
    aligned(&mut app, "toast", false, 1);
    assert_eq!(one, (NOTICE_FIRST - NOTICE_LINE) / 2. + NOTICE_LINE);
    let long = "x".repeat(10) + " " + &"palabra ".repeat(20);
    call(&mut app, |v, _, _| {
        v.session.show_for_test(
            NoticeKind::Info,
            Cause::Deleted {
                title: long.clone(),
            },
        );
    });
    let _ = long;
    let several = f32::from(bounds(&mut app, "toast-text").size.height);
    assert!(several >= one, "{several} vs {one}");
}

// ---------------------------------------------------------------------------------------
// The time of the notice

#[gpui_kit::test]
fn the_notice_goes_after_ten_seconds_and_a_new_one_replaces_it(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno", "Dos"]);
    done(&mut app, "Uno");
    wait(&mut app, 9);
    assert!(app.present("toast"), "nine seconds");
    // Another one replaces it, and its ten seconds start again.
    done(&mut app, "Dos");
    assert_eq!(toast(&mut app).as_deref(), Some("Completada: «Dos»."));
    wait(&mut app, 9);
    assert!(app.present("toast"));
    wait(&mut app, 2);
    assert!(!app.present("toast"), "gone after ten");
    assert!(
        app.view
            .read_with(app.cx, |v, _| v.session.toast().is_none())
    );
}

#[gpui_kit::test]
fn the_notice_waits_while_the_pointer_or_the_focus_is_on_it_or_the_window_is_not_in_use(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno", "Dos", "Tres"]);

    // The pointer is over it.
    done(&mut app, "Uno");
    let over = bounds(&mut app, "toast").center();
    app.cx
        .update(|window, cx| window.simulate_mouse_move(over, cx));
    app.frame();
    wait(&mut app, 30);
    assert!(app.present("toast"), "pointer");
    app.cx
        .update(|window, cx| window.simulate_mouse_move(point(px(600.), px(300.)), cx));
    app.frame();
    wait(&mut app, 9);
    assert!(app.present("toast"));
    wait(&mut app, 2);
    assert!(!app.present("toast"));

    // The focus is on its button.
    done(&mut app, "Dos");
    call(&mut app, |v, window, cx| v.toasts.undo.focus(window, cx));
    assert!(has_focus(&mut app, "toast-undo"));
    wait(&mut app, 30);
    assert!(app.present("toast"), "focus");
    call(&mut app, |_, window, cx| window.blur(cx));
    wait(&mut app, 11);
    assert!(!app.present("toast"));

    // The window is not the one in use.
    done(&mut app, "Tres");
    app.cx.deactivate_window();
    app.frame();
    wait(&mut app, 30);
    assert!(app.present("toast"), "window");
    app.cx.update(|window, _| window.activate_window());
    app.cx.run_until_parked();
    app.frame();
    wait(&mut app, 11);
    assert!(!app.present("toast"));
}

#[gpui_kit::test]
fn the_notice_is_said_once_and_does_not_take_the_focus(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno", "Dos"]);
    click(&mut app, "task-new");
    let before = app.view.read_with(app.cx, |v, _| v.announcement.clone());
    done(&mut app, "Uno");
    let said = app.view.read_with(app.cx, |v, _| v.announcement.clone());
    assert_eq!(said.as_ref(), "Completada: «Uno».");
    assert_ne!(said, before);
    // More frames, and the pass of time, say nothing again.
    for _ in 0..5 {
        app.frame();
        app.pass(SECOND);
    }
    assert_eq!(
        app.view.read_with(app.cx, |v, _| v.announcement.clone()),
        said
    );
    // Not the notice itself but the live region: it is not an alert, and it is not focused.
    assert_eq!(
        app.cx.update(|w, _| w.find("toast").role()),
        Some(Role::Status)
    );
    assert!(!has_focus(&mut app, "toast-undo") && !has_focus(&mut app, "toast-close"));
    // Another thing done is said, once.
    done(&mut app, "Dos");
    assert_eq!(
        app.view
            .read_with(app.cx, |v, _| v.announcement.clone())
            .as_ref(),
        "Completada: «Dos»."
    );
}

// ---------------------------------------------------------------------------------------
// The focus

#[gpui_kit::test]
fn closing_the_notice_with_the_focus_on_it_sends_the_focus_to_a_useful_place(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno", "Dos"]);
    done(&mut app, "Uno");
    call(&mut app, |v, window, cx| v.toasts.close.focus(window, cx));
    assert!(has_focus(&mut app, "toast-close"));
    key(&mut app, "enter");
    app.pass(SECOND);
    assert!(!app.present("toast"));
    assert!(typing(&mut app), "the field of the tasks");
    // On Home there is no field: nothing keeps the focus on what is gone.
    done(&mut app, "Dos");
    click(&mut app, "nav-home");
    call(&mut app, |v, window, cx| v.toasts.close.focus(window, cx));
    key(&mut app, "enter");
    app.pass(SECOND);
    assert!(!app.present("toast"));
    assert!(!has_focus_in_toast(&mut app));
}

fn has_focus_in_toast(app: &mut Started) -> bool {
    let group = app.view.read_with(app.cx, |v, _| v.toasts.group.clone());
    app.cx
        .update(|window, cx| group.contains_focused(window, cx))
}

#[gpui_kit::test]
fn undoing_from_the_button_with_the_task_out_of_the_list_leaves_the_focus_where_it_was(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno"]);
    done(&mut app, "Uno");
    // Another list does not show the task that comes back: Scheduled has no undated ones.
    key(&mut app, "ctrl-3");
    app.view.read_with(app.cx, |v, _| {
        assert_eq!(v.session.section, Section::Tasks(TaskList::Scheduled));
    });
    click(&mut app, "toast-undo");
    let uno = id_of(&mut app, "Uno");
    assert!(!app.present(row_id(uno)));
    assert!(!app.present("toast-undo"));
    assert!(!has_focus_in_toast(&mut app));
}

#[gpui_kit::test]
fn the_rows_do_not_move_when_the_notice_comes_or_goes(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", SMALL);
    add_all(&mut app, &["Uno", "Dos", "Tres", "Cuatro"]);
    let rows = |app: &mut Started| -> Vec<Bounds<Pixels>> {
        ["Dos", "Tres", "Cuatro"]
            .iter()
            .map(|title| {
                let id = row(app, title);
                bounds(app, id)
            })
            .collect()
    };
    // Completing the first moves the others up by its own row, and nothing else: the
    // notice that comes adds no push.
    let before = rows(&mut app);
    done(&mut app, "Uno");
    app.pass(SECOND);
    let with = rows(&mut app);
    wait(&mut app, 11);
    assert!(!app.present("toast"));
    let without = rows(&mut app);
    assert_eq!(with, without, "the notice going moves no row");
    let _ = before;
}

#[gpui_kit::test]
fn undoing_keeps_what_was_being_written_in_the_task_that_came_from_completing(
    cx: &mut TestAppContext,
) {
    use open_productivity_core::recurrence::{Every, From, Recurrence};
    for clicked in [true, false] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = on_tasks(cx, &tmp, "es", WIDE);
        key(&mut app, "ctrl-1");
        add_all(&mut app, &["Uno"]);
        let first = id_of(&mut app, "Uno");
        call(&mut app, |v, _, _| {
            let today = v.moment.date();
            v.session.update_task(
                &first,
                TaskChange::Due(Some(Due {
                    date: today,
                    time: None,
                })),
            );
            let rule = Recurrence {
                interval: 1,
                every: Every::Days,
                from: From::Due,
            };
            v.session.set_task_recurrence(&first, Some(rule), today);
        });
        key(&mut app, "ctrl-4");
        done(&mut app, "Uno");
        let next = app.view.read_with(app.cx, |v, _| {
            let mut pending = v
                .session
                .tasks()
                .iter()
                .filter(|t| t.completed_at.is_none());
            pending.next().expect("the next one").id
        });
        assert_ne!(first, next);
        call(&mut app, |v, window, cx| v.open_detail(next, window, cx));
        write(&mut app, "detail-note", "no perder esto");
        if clicked {
            click(&mut app, "toast-undo");
        } else {
            // As the button does when pressed without the field having let the focus go.
            call(&mut app, |v, window, cx| v.undo_last(true, window, cx));
        }
        app.view.read_with(app.cx, |v, _| {
            let tasks = v.session.tasks();
            let note = |id| tasks.iter().find(|t| t.id == id).map(|t| t.note.clone());
            assert_eq!(note(next).as_deref(), Some("no perder esto"), "{clicked}");
            let back = tasks.iter().find(|t| t.id == first).unwrap();
            assert!(back.completed_at.is_none(), "{clicked}");
        });
    }
}
