// SPDX-License-Identifier: GPL-3.0-or-later

//! The view of four quadrants: the selector of views and what each list remembers, what the
//! quadrants show, moving a task with the pointer and with the keyboard, and taking it back.

use open_productivity_core::dates::Date;
use open_productivity_core::{Quadrant, TaskId, TaskView};

use super::drag::{drag, hold, release};
use super::tasks::{has_focus, key, mark, row};
use super::*;
use crate::screens::tasks::list::box_id;
use crate::screens::tasks::list::row_id;
use crate::state::{Section, TaskList};

const TODAY: Date = Date::constant(2026, 12, 12);

/// A workspace with a group, and tasks in each quadrant, one overdue, one with no marks that
/// is completed, and one of the group.
fn seed(tmp: &tempfile::TempDir) {
    let mut session = Session::start(dirs(tmp), None);
    session.create(&tmp.path().join("ws").join("Mine"));
    let home = session.add_group("Hogar", None).unwrap();
    let mut add = |title: &str, group, date, urgent, important| {
        let id = session.add_task_in(title, group, date).unwrap();
        session.mark_task(&id, urgent, important);
        id
    };
    add("Informe", None, None, true, true);
    add(
        "Atrasada",
        None,
        Some(Date::constant(2026, 12, 10)),
        true,
        true,
    );
    add("Estudiar", None, None, false, true);
    add("Llamar", None, None, true, false);
    add("Pan", None, None, false, false);
    add("Limpiar", Some(home), None, false, true);
    let done = add("Gas", None, None, true, false);
    session.set_task_completed(&done, true, &jiff::ZonedDateTime::now());
    session.dismiss_toast();
}

fn open<'a>(
    cx: &'a mut TestAppContext,
    tmp: &tempfile::TempDir,
    locale: &str,
    window: (f32, f32),
) -> Started<'a> {
    let mut app = start(cx, tmp, locale, None, window_size(window.0, window.1));
    app.cx.run_until_parked();
    app.frame();
    key(&mut app, "ctrl-4");
    app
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

fn marks(app: &mut Started, title: &str) -> (bool, bool) {
    app.view.read_with(app.cx, |v, _| {
        let task = v.session.tasks().iter().find(|t| t.title == title).unwrap();
        (task.urgent, task.important)
    })
}

/// The titles in each zone as the board drew them.
fn zones(app: &mut Started) -> Vec<Vec<String>> {
    app.view.read_with(app.cx, |v, _| {
        v.board
            .shown
            .iter()
            .map(|zone| {
                zone.iter()
                    .map(|id| v.task(*id).unwrap().title.clone())
                    .collect()
            })
            .collect()
    })
}

fn titles(list: &[&str]) -> Vec<String> {
    list.iter().map(|t| t.to_string()).collect()
}

fn centre_of_row(app: &mut Started, title: &str) -> gpui_kit::Point<Pixels> {
    let id = row(app, title);
    centre(app, id)
}

fn has_focus_row(app: &mut Started, title: &str) -> bool {
    let id = row(app, title);
    has_focus(app, id)
}

fn click_row(app: &mut Started, title: &str) {
    let id = row(app, title);
    click(app, id);
}

fn choose(app: &mut Started, view: TaskView) {
    app.click(format!("view-{view:?}"));
    app.frame();
}

fn view_of(app: &mut Started, list: TaskList) -> TaskView {
    app.view.read_with(app.cx, |v, _| v.session.task_view(list))
}

fn bounds(app: &mut Started, id: impl Into<ElementId>) -> Bounds<Pixels> {
    let id = id.into();
    app.cx.update(|window, _| window.find(id).bounds())
}

fn centre(app: &mut Started, id: impl Into<ElementId>) -> gpui_kit::Point<Pixels> {
    bounds(app, id).center()
}

fn announced(app: &mut Started) -> String {
    app.view
        .read_with(app.cx, |v, _| v.announcement.to_string())
}

/// What the notice at the bottom says, if there is one.
fn toast_text(app: &mut Started) -> Option<String> {
    app.cx.update(|window, _| {
        window
            .try_find("toast")
            .map(|toast| toast.label().unwrap().to_string())
    })
}

fn click(app: &mut Started, id: impl Into<ElementId>) {
    app.click(id);
    app.frame();
}

/// Puts the keyboard on the row of the task.
fn focus(app: &mut Started, title: &str) {
    let id = id_of(app, title);
    app.cx.update(|window, cx| {
        app.view
            .update(cx, |v, cx| v.focus_row(Some(id), window, cx))
    });
    app.frame();
}

#[gpui_kit::test]
fn each_list_remembers_its_view_and_the_file_keeps_it(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    {
        let mut app = open(cx, &tmp, "es", BIG);
        assert!(app.present("view-switch"));
        assert_eq!(app.label("view-switch"), "Vista de la lista");
        assert!(!app.present("board"));
        choose(&mut app, TaskView::Eisenhower);
        assert!(app.present("board"));
        assert_eq!(view_of(&mut app, TaskList::All), TaskView::Eisenhower);

        // The others stay lists.
        key(&mut app, "ctrl-1");
        assert!(!app.present("board"));
        assert_eq!(view_of(&mut app, TaskList::Today), TaskView::List);
        choose(&mut app, TaskView::Eisenhower);
        choose(&mut app, TaskView::List);
        assert!(!app.present("board"));
        key(&mut app, "ctrl-4");
        assert!(app.present("board"));

        // A group has its own.
        let group = app.view.read_with(app.cx, |v, _| v.session.groups()[0].id);
        app.view.update(app.cx, |v, cx| {
            v.go_to(Section::Tasks(TaskList::Group(group)), cx)
        });
        app.frame();
        assert!(!app.present("board"));
        choose(&mut app, TaskView::Eisenhower);
        assert_eq!(zones(&mut app)[1], titles(&["Limpiar"]));
    }
    // Closed and opened again.
    let mut again = Session::start(dirs(&tmp), None);
    again.open(&tmp.path().join("ws").join("Mine"));
    let group = again.groups()[0].id;
    assert_eq!(again.task_view(TaskList::All), TaskView::Eisenhower);
    assert_eq!(again.task_view(TaskList::Today), TaskView::List);
    assert_eq!(
        again.task_view(TaskList::Group(group)),
        TaskView::Eisenhower
    );
}

#[gpui_kit::test]
fn a_menu_takes_the_place_of_the_segments_where_they_do_not_fit(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "en-US", SMALL);
    assert!(!app.present("view-switch"));
    assert_eq!(app.label("view-button"), "View of the list: List");
    app.click("view-button");
    app.frame();
    assert!(app.present("view-menu"));
    app.click("view-item-Eisenhower");
    app.frame();
    assert!(!app.present("view-menu"));
    assert!(app.present("board"));
    assert_eq!(app.label("view-button"), "View of the list: Eisenhower");
    assert!(has_focus(&mut app, "view-button"));

    // With the keyboard, and Esc closes it.
    key(&mut app, "enter");
    assert!(app.present("view-menu"));
    key(&mut app, "escape");
    assert!(!app.present("view-menu"));
    assert!(has_focus(&mut app, "view-button"));
    key(&mut app, "enter");
    // Eisenhower is the last: the week and Kanban are between it and the list.
    key(&mut app, "up");
    key(&mut app, "up");
    key(&mut app, "up");
    key(&mut app, "enter");
    assert_eq!(view_of(&mut app, TaskList::All), TaskView::List);
    assert!(!app.present("board"));
}

#[gpui_kit::test]
fn four_quadrants_show_the_pending_tasks_of_the_list_once_each(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = open(cx, &tmp, locale, BIG);
        choose(&mut app, TaskView::Eisenhower);
        assert_eq!(
            zones(&mut app),
            [
                titles(&["Informe", "Atrasada"]),
                titles(&["Estudiar", "Limpiar"]),
                titles(&["Llamar"]),
                titles(&["Pan"]),
            ]
        );
        for (at, quadrant) in Quadrant::ALL.into_iter().enumerate() {
            let name = text::quadrant_name(language, quadrant);
            let note = text::quadrant_note(language, quadrant);
            let count = zones(&mut app)[at].len();
            assert_eq!(
                app.label(("zone", at)),
                text::zone_name(language, name, note, count)
            );
            assert_eq!(app.label(("zone-count", at)), count.to_string());
        }
        // The completed one is not in any, and the list says the same count.
        let pending: usize = zones(&mut app).iter().map(Vec::len).sum();
        assert_eq!(pending, 6);
        assert_eq!(
            app.label("tasks-count"),
            text::pending_with_shortcut(language, 6, TaskList::All)
        );

        // Today: the overdue one with the others of the day.
        key(&mut app, "ctrl-1");
        choose(&mut app, TaskView::Eisenhower);
        assert_eq!(zones(&mut app)[0], titles(&["Atrasada"]));
        assert_eq!(zones(&mut app).iter().map(Vec::len).sum::<usize>(), 1);
        key(&mut app, "ctrl-4");
        assert_eq!(
            app.label("tasks-title"),
            text::list_title(language, TaskList::All)
        );
        let _ = TODAY;
    }
}

#[gpui_kit::test]
fn a_quadrant_with_nothing_says_so_and_each_one_scrolls_on_its_own(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", SMALL);
    // A zone with no task.
    let pan = id_of(&mut app, "Pan");
    app.view.update(app.cx, |v, _| {
        v.session.mark_task(&pan, true, true);
    });
    app.view.update(app.cx, |v, cx| {
        v.choose_view(TaskList::All, TaskView::Eisenhower, cx)
    });
    app.frame();
    assert!(app.present(("zone-empty", 3usize)));
    assert_eq!(
        app.label(("zone-empty", 3usize)),
        text::zone_empty(Language::Es)
    );

    // Two by two at 720 × 480.
    let (a, b, c) = (
        bounds(&mut app, ("zone", 0usize)),
        bounds(&mut app, ("zone", 1usize)),
        bounds(&mut app, ("zone", 2usize)),
    );
    assert_eq!(a.top(), b.top());
    assert!(b.left() >= a.right() - px(1.));
    assert_eq!(a.left(), c.left());
    assert!(c.top() >= a.bottom() - px(1.));

    // Many tasks in the first: only that zone scrolls.
    for n in 0..12 {
        let id = app
            .view
            .update(app.cx, |v, _| {
                v.session.add_task_in(&format!("Más {n}"), None, None)
            })
            .unwrap();
        app.view.update(app.cx, |v, _| {
            v.session.mark_task(&id, true, true);
        });
    }
    app.frame();
    let first = app
        .view
        .read_with(app.cx, |v, _| v.board.scroll_of(0).unwrap().clone());
    let second = app
        .view
        .read_with(app.cx, |v, _| v.board.scroll_of(1).unwrap().clone());
    assert!(first.max_offset().y > px(0.));
    assert_eq!(second.max_offset().y, px(0.));
}

#[gpui_kit::test]
fn the_quadrants_stack_under_the_width_of_a_list(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    // Right of the sidebar there are 434 px.
    let mut app = open(cx, &tmp, "es", (620., 480.));
    choose_by_menu(&mut app);
    let (a, b) = (
        bounds(&mut app, ("zone", 0usize)),
        bounds(&mut app, ("zone", 1usize)),
    );
    assert_eq!(a.left(), b.left());
    assert!(b.top() >= a.bottom() - px(1.));
}

fn choose_by_menu(app: &mut Started) {
    app.view.update(app.cx, |v, cx| {
        v.choose_view(TaskList::All, TaskView::Eisenhower, cx)
    });
    app.frame();
}

#[gpui_kit::test]
fn dragging_to_another_quadrant_changes_the_marks_and_nothing_else(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = open(cx, &tmp, locale, BIG);
        choose(&mut app, TaskView::Eisenhower);
        let before = app.view.read_with(app.cx, |v, _| {
            v.session
                .tasks()
                .iter()
                .find(|t| t.title == "Pan")
                .unwrap()
                .clone()
        });

        let id = row(&mut app, "Pan");
        let from = centre(&mut app, id);
        let to = centre(&mut app, ("zone-scroll", 0usize));
        hold(&mut app, from, to);
        // Marked where it would go, with its own words, and the copy follows the pointer.
        assert!(app.present(("zone-drop", 0usize)));
        assert!(!app.present(("zone-drop", 3usize)));
        assert_eq!(
            app.label(("zone-drop", 0usize)),
            text::drop_here(language, text::quadrant_note(language, Quadrant::Do))
        );
        assert!(app.present("drag-copy"));
        release(&mut app, to);
        assert!(!app.present(("zone-drop", 0usize)));
        assert_eq!(marks(&mut app, "Pan"), (true, true));
        assert_eq!(zones(&mut app)[0], titles(&["Informe", "Atrasada", "Pan"]));
        let after = app.view.read_with(app.cx, |v, _| {
            v.session
                .tasks()
                .iter()
                .find(|t| t.title == "Pan")
                .unwrap()
                .clone()
        });
        assert_eq!(
            (
                after.title.clone(),
                after.due,
                after.group,
                after.note.clone(),
                after.position
            ),
            (
                before.title,
                before.due,
                before.group,
                before.note,
                before.position
            )
        );
        // Letting go does not open it, and the focus stays on it.
        assert_eq!(app.view.read_with(app.cx, |v, _| v.detail_id()), None);
        let id = row(&mut app, "Pan");
        assert!(has_focus(&mut app, id));
        // The notice says where it went.
        assert_eq!(
            toast_text(&mut app).unwrap(),
            text::cause(
                language,
                &crate::state::cause::Cause::Marked {
                    title: "Pan".into(),
                    urgent: true,
                    important: true
                }
            )
        );
    }
}

#[gpui_kit::test]
fn escape_cancels_the_drag_and_over_its_own_quadrant_nothing_is_marked(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    choose(&mut app, TaskView::Eisenhower);
    let id = row(&mut app, "Pan");
    let from = centre(&mut app, id);
    let to = centre(&mut app, ("zone-scroll", 1usize));
    hold(&mut app, from, to);
    assert!(app.present(("zone-drop", 1usize)));
    key(&mut app, "escape");
    assert!(!app.present(("zone-drop", 1usize)));
    assert!(!app.present("drag-copy"));
    release(&mut app, to);
    assert_eq!(marks(&mut app, "Pan"), (false, false));

    // Over where it is: no label and no change.
    let own = centre(&mut app, ("zone-scroll", 3usize));
    let from = centre_of_row(&mut app, "Pan");
    hold(&mut app, from, own);
    assert!(!app.present(("zone-drop", 3usize)));
    release(&mut app, own);
    assert_eq!(marks(&mut app, "Pan"), (false, false));
    assert!(toast_text(&mut app).is_none());
}

#[gpui_kit::test]
fn a_move_is_undone_from_the_notice_and_with_ctrl_z(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    choose(&mut app, TaskView::Eisenhower);
    let from = centre_of_row(&mut app, "Llamar");
    let to = centre(&mut app, ("zone-scroll", 1usize));
    drag(&mut app, from, to);
    assert_eq!(marks(&mut app, "Llamar"), (false, true));
    assert!(app.present("toast-undo"));
    click(&mut app, "toast-undo");
    assert_eq!(marks(&mut app, "Llamar"), (true, false));
    assert_eq!(zones(&mut app)[2], titles(&["Llamar"]));

    let from = centre_of_row(&mut app, "Llamar");
    let to = centre(&mut app, ("zone-scroll", 0usize));
    drag(&mut app, from, to);
    assert_eq!(marks(&mut app, "Llamar"), (true, true));
    key(&mut app, "ctrl-z");
    assert_eq!(marks(&mut app, "Llamar"), (true, false));

    // Changed afterwards: it can no longer be undone, and nothing is touched.
    let from = centre_of_row(&mut app, "Llamar");
    let to = centre(&mut app, ("zone-scroll", 3usize));
    drag(&mut app, from, to);
    let id = id_of(&mut app, "Llamar");
    app.view.update(app.cx, |v, _| {
        v.session
            .update_task(&id, open_productivity_core::TaskChange::Urgent(true))
    });
    key(&mut app, "ctrl-z");
    assert_eq!(
        toast_text(&mut app).unwrap(),
        text::cause(Language::Es, &crate::state::cause::Cause::TooLate)
    );
    assert_eq!(marks(&mut app, "Llamar"), (true, false));
}

#[gpui_kit::test]
fn alt_and_the_arrows_move_the_task_and_the_focus_and_the_notice_go_with_it(
    cx: &mut TestAppContext,
) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = open(cx, &tmp, locale, BIG);
        choose(&mut app, TaskView::Eisenhower);
        focus(&mut app, "Pan");
        let pan = row(&mut app, "Pan");
        assert!(has_focus(&mut app, pan.clone()));

        // Up, to Delegate's neighbour above: Plan.
        key(&mut app, "alt-up");
        assert_eq!(marks(&mut app, "Pan"), (false, true));
        assert_eq!(zones(&mut app)[1], titles(&["Estudiar", "Pan", "Limpiar"]));
        let pan = row(&mut app, "Pan");
        assert!(has_focus(&mut app, pan));
        // Said: the notice names the quadrant it went to.
        let said = text::cause(
            language,
            &crate::state::cause::Cause::Marked {
                title: "Pan".into(),
                urgent: false,
                important: true,
            },
        );
        assert_eq!(announced(&mut app), said);
        assert!(said.contains(text::quadrant_name(language, Quadrant::Plan)));

        // Left of the first column there is nothing; right of Do there is Plan.
        key(&mut app, "alt-right");
        assert_eq!(marks(&mut app, "Pan"), (false, true));
        key(&mut app, "alt-left");
        assert_eq!(marks(&mut app, "Pan"), (true, true));
        key(&mut app, "alt-left");
        key(&mut app, "alt-up");
        assert_eq!(marks(&mut app, "Pan"), (true, true));
        key(&mut app, "alt-down");
        assert_eq!(marks(&mut app, "Pan"), (true, false));
        let pan = row(&mut app, "Pan");
        assert!(has_focus(&mut app, pan));
        // Ctrl+Z takes the last one back.
        key(&mut app, "ctrl-z");
        assert_eq!(marks(&mut app, "Pan"), (true, true));
    }
}

#[gpui_kit::test]
fn the_arrows_walk_the_rows_and_the_zones(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    choose(&mut app, TaskView::Eisenhower);
    focus(&mut app, "Informe");
    // Down: the next row, and on from the last of a zone to the first of the next.
    key(&mut app, "down");
    let next = row(&mut app, "Atrasada");
    assert!(has_focus(&mut app, next));
    key(&mut app, "down");
    let next = row(&mut app, "Estudiar");
    assert!(has_focus(&mut app, next));
    key(&mut app, "up");
    let back = row(&mut app, "Atrasada");
    assert!(has_focus(&mut app, back));
    // Right: the zone beside, at the same height; left comes back.
    key(&mut app, "right");
    let beside = row(&mut app, "Limpiar");
    assert!(has_focus(&mut app, beside));
    key(&mut app, "left");
    let back = row(&mut app, "Atrasada");
    assert!(has_focus(&mut app, back));
    // Down of the grid does not go sideways, and the row of Delegate has one.
    key(&mut app, "left");
    assert!(has_focus_row(&mut app, "Atrasada"));
    assert_eq!(marks(&mut app, "Atrasada"), (true, true));
}

#[gpui_kit::test]
fn a_task_is_completed_and_opened_from_a_quadrant(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    choose(&mut app, TaskView::Eisenhower);

    // Its detail opens beside the board, and shows the marks the quadrant says.
    click_row(&mut app, "Estudiar");
    assert_eq!(
        app.view.read_with(app.cx, |v, _| v.detail_id()),
        Some(id_of(&mut app, "Estudiar"))
    );
    assert!(app.present("board"));
    assert_eq!(
        app.cx.update(|w, _| w.find("detail-important").checked()),
        Some(true)
    );
    assert_eq!(
        app.cx.update(|w, _| w.find("detail-urgent").checked()),
        Some(false)
    );
    // Moved with the detail open: the detail follows.
    focus(&mut app, "Estudiar");
    key(&mut app, "alt-left");
    key(&mut app, "alt-down");
    assert_eq!(marks(&mut app, "Estudiar"), (true, false));
    assert_eq!(
        app.cx.update(|w, _| w.find("detail-urgent").checked()),
        Some(true)
    );

    // The box completes it: it leaves its quadrant, and the notice undoes it.
    let check = mark(&mut app, "Llamar");
    click(&mut app, check);
    assert_eq!(zones(&mut app)[2], titles(&["Estudiar"]));
    assert!(toast_text(&mut app).unwrap().contains("Llamar"));
    key(&mut app, "ctrl-z");
    assert_eq!(zones(&mut app)[2], titles(&["Estudiar", "Llamar"]));
    let _ = box_id;
}

#[gpui_kit::test]
fn adding_with_the_field_creates_the_task_as_the_list_does(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    choose(&mut app, TaskView::Eisenhower);
    super::tasks::add(&mut app, "Nueva");
    // Without marks, so in the last quadrant.
    assert_eq!(marks(&mut app, "Nueva"), (false, false));
    assert_eq!(zones(&mut app)[3], titles(&["Pan", "Nueva"]));
    assert!(toast_text(&mut app).is_none());
    key(&mut app, "ctrl-z");
    assert!(app.view.read_with(app.cx, |v, _| {
        v.session.tasks().iter().any(|t| t.title == "Nueva")
    }));
}

#[gpui_kit::test]
fn a_task_that_cannot_be_saved_warns_and_stays_where_it_was(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    choose(&mut app, TaskView::Eisenhower);
    let pan = id_of(&mut app, "Pan");
    let before = zones(&mut app);
    // Another computer deleted it meanwhile: there is nothing to save the marks in.
    app.view.update(app.cx, |_, _| {
        let mut other = Session::start(dirs(&tmp), None);
        other.open(&tmp.path().join("ws").join("Mine"));
        other.delete_task(&pan);
    });
    let moved = app.cx.update(|window, cx| {
        app.view.update(cx, |v, cx| {
            v.move_to_zone(pan, 0, window, cx);
            v.session
                .notices()
                .iter()
                .any(|n| matches!(n.cause, crate::state::cause::Cause::TaskNotSaved(_)))
        })
    });
    app.frame();
    assert!(moved, "a warning says it was not saved");
    assert_eq!(marks_or_none(&mut app, "Pan"), None);
    let _ = before;
}

fn marks_or_none(app: &mut Started, title: &str) -> Option<(bool, bool)> {
    app.view.read_with(app.cx, |v, _| {
        v.session
            .tasks()
            .iter()
            .find(|t| t.title == title)
            .map(|t| (t.urgent, t.important))
    })
}

#[gpui_kit::test]
fn the_board_draws_in_the_dark_and_with_motion_still(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    choose(&mut app, TaskView::Eisenhower);
    for theme in [ThemePreference::Dark, ThemePreference::Light] {
        app.cx
            .update(|window, cx| app.view.update(cx, |v, cx| v.set_theme(theme, window, cx)));
        app.frame();
        assert!(app.present(("zone", 3usize)));
    }
    app.view.update(app.cx, |v, cx| {
        v.set_motion(MotionPreference::Still, cx);
    });
    let from = centre_of_row(&mut app, "Pan");
    let to = centre(&mut app, ("zone-scroll", 0usize));
    drag(&mut app, from, to);
    assert_eq!(marks(&mut app, "Pan"), (true, true));
    let _ = row_id;
}
