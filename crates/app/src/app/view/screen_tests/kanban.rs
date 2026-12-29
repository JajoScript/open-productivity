// SPDX-License-Identifier: GPL-3.0-or-later

//! The Kanban view: the three columns of a list, moving a task between them with the pointer
//! and the keyboard, taking it back, and the progress outside the board (the row and the
//! detail).

use open_productivity_core::dates::Date;
use open_productivity_core::recurrence::{Every, From, Recurrence};
use open_productivity_core::{Column, Progress, TaskChange, TaskId, TaskView};

use super::drag::drag;
use super::tasks::{has_focus, key, mark, row};
use super::*;
use crate::state::TaskList;

/// A workspace with a group; "Uno" and "Dos" to do, "Tres" and "Cuatro" in progress, one of the
/// group, and one done a moment ago.
fn seed(tmp: &tempfile::TempDir) {
    let mut session = Session::start(dirs(tmp), None);
    session.create(&tmp.path().join("ws").join("Mine"));
    let home = session.add_group("Hogar", None).unwrap();
    // The day the clock of the tests says it is.
    let now = jiff::civil::date(2026, 12, 12)
        .at(9, 0, 0, 0)
        .in_tz("UTC")
        .unwrap();
    for title in ["Uno", "Dos", "Tres", "Cuatro"] {
        session.add_task_in(title, None, None).unwrap();
    }
    session.add_task_in("Limpiar", Some(home), None).unwrap();
    let id = |session: &Session, title: &str| {
        session
            .tasks()
            .iter()
            .find(|task| task.title == title)
            .unwrap()
            .id
    };
    for title in ["Tres", "Cuatro"] {
        let task = id(&session, title);
        session.move_task_to(&task, Column::Doing, &now);
    }
    let done = session.add_task_in("Hecha", None, None).unwrap();
    session.set_task_completed(&done, true, &now);
    // Done ten days ago: it is not in Done any more.
    let old = session.add_task_in("Vieja", None, None).unwrap();
    let ago = jiff::civil::date(2026, 12, 2)
        .at(9, 0, 0, 0)
        .in_tz("UTC")
        .unwrap();
    session.set_task_completed(&old, true, &ago);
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
    if app.present("view-switch") {
        app.click(format!("view-{:?}", TaskView::Kanban));
    } else {
        app.click("view-button");
        app.frame();
        app.click(format!("view-item-{:?}", TaskView::Kanban));
    }
    app.frame();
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

fn task_of(app: &mut Started, title: &str) -> open_productivity_core::Task {
    let id = id_of(app, title);
    app.view
        .read_with(app.cx, |v, _| v.task(id).unwrap().clone())
}

fn columns(app: &mut Started) -> Vec<Vec<String>> {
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

fn centre(app: &mut Started, id: impl Into<ElementId>) -> gpui_kit::Point<Pixels> {
    let id = id.into();
    app.cx.update(|window, _| window.find(id).bounds().center())
}

fn centre_of_row(app: &mut Started, title: &str) -> gpui_kit::Point<Pixels> {
    let id = row(app, title);
    centre(app, id)
}

fn toast_text(app: &mut Started) -> Option<String> {
    app.cx.update(|window, _| {
        window
            .try_find("toast")
            .map(|toast| toast.label().unwrap().to_string())
    })
}

fn focus(app: &mut Started, title: &str) {
    let id = id_of(app, title);
    app.cx.update(|window, cx| {
        app.view
            .update(cx, |v, cx| v.focus_row(Some(id), window, cx))
    });
    app.frame();
}

#[gpui_kit::test]
fn the_three_columns_share_the_tasks_of_each_list_and_name_the_days_of_done(
    cx: &mut TestAppContext,
) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = open(cx, &tmp, locale, BIG);
        assert!(app.present("view-Kanban"));
        assert_eq!(
            columns(&mut app),
            vec![
                titles(&["Uno", "Dos", "Limpiar"]),
                titles(&["Tres", "Cuatro"]),
                titles(&["Hecha"])
            ]
        );
        assert_eq!(
            app.label(("zone", 0usize)),
            text::zone_name(
                language,
                text::progress_column(language, Column::Todo),
                "",
                3
            )
        );
        assert_eq!(
            app.label(("zone", 2usize)),
            text::zone_name(
                language,
                text::progress_column(language, Column::Done),
                text::done_days(language),
                1
            )
        );
        // The heading of Done says it is seven days.
        assert!(text::done_days(language).contains('7'));
        assert!(app.present(("zone-count", 2usize)));

        // The group has its own: the one of the group, and none of the others.
        let group = app.view.read_with(app.cx, |v, _| v.session.groups()[0].id);
        app.view.update(app.cx, |v, cx| {
            v.session
                .set_task_view(TaskList::Group(group), TaskView::Kanban);
            v.go_to(crate::state::Section::Tasks(TaskList::Group(group)), cx);
        });
        app.frame();
        assert_eq!(
            columns(&mut app),
            vec![titles(&["Limpiar"]), titles(&[]), titles(&[])]
        );
    }
}

#[gpui_kit::test]
fn dragging_to_in_progress_changes_only_the_progress_and_back(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    let before = task_of(&mut app, "Uno");
    let from = centre_of_row(&mut app, "Uno");
    let to = centre(&mut app, ("zone-scroll", 1usize));
    drag(&mut app, from, to);
    let after = task_of(&mut app, "Uno");
    assert_eq!(after.progress, Progress::Doing);
    assert_eq!(after.completed_at, None);
    assert_eq!(
        (after.title.clone(), after.due, after.group, after.urgent),
        (before.title, before.due, before.group, before.urgent)
    );
    assert_eq!(
        columns(&mut app)[1],
        titles(&["Uno", "Tres", "Cuatro"])
            .into_iter()
            .filter(|_| true)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        toast_text(&mut app).unwrap(),
        text::cause(
            Language::Es,
            &crate::state::cause::Cause::Progressed {
                title: "Uno".into(),
                column: Column::Doing
            }
        )
    );
    // And back to To do.
    let from = centre_of_row(&mut app, "Uno");
    let to = centre(&mut app, ("zone-scroll", 0usize));
    drag(&mut app, from, to);
    assert_eq!(task_of(&mut app, "Uno").progress, Progress::Todo);
}

#[gpui_kit::test]
fn done_completes_and_leaving_it_reopens_and_the_box_of_a_done_row_reopens(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    // Alt and the arrows: from In progress to Done, with the keyboard only.
    focus(&mut app, "Tres");
    key(&mut app, "alt-right");
    assert!(task_of(&mut app, "Tres").completed_at.is_some());
    assert_eq!(columns(&mut app)[2], titles(&["Tres", "Hecha"]));
    let tres = row(&mut app, "Tres");
    assert!(has_focus(&mut app, tres));
    assert!(toast_text(&mut app).unwrap().contains("Tres"));
    // Out of Done, to To do: reopened.
    key(&mut app, "alt-left");
    key(&mut app, "alt-left");
    let reopened = task_of(&mut app, "Tres");
    assert!(reopened.completed_at.is_none());
    assert_eq!(reopened.progress, Progress::Todo);
    // The box of a done row reopens it, where it was.
    let check = mark(&mut app, "Hecha");
    app.click(check);
    app.frame();
    assert!(task_of(&mut app, "Hecha").completed_at.is_none());
    assert!(columns(&mut app)[2].is_empty());
}

#[gpui_kit::test]
fn a_task_that_repeats_gets_its_next_one_in_to_do_when_it_goes_to_done(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    let id = id_of(&mut app, "Tres");
    app.view.update(app.cx, |v, _| {
        let today = v.moment.date();
        v.session.update_task(
            &id,
            TaskChange::Due(Some(open_productivity_core::Due {
                date: today,
                time: None,
            })),
        );
        let rule = Recurrence {
            interval: 1,
            every: Every::Days,
            from: From::Due,
        };
        v.session.set_task_recurrence(&id, Some(rule), today);
    });
    app.frame();
    focus(&mut app, "Tres");
    key(&mut app, "alt-right");
    let shown = columns(&mut app);
    // Done has the one that was completed; the next one starts in To do, not in progress.
    assert!(shown[2].contains(&"Tres".to_string()));
    assert_eq!(shown[0].iter().filter(|t| *t == "Tres").count(), 1);
    assert!(!shown[1].contains(&"Tres".to_string()));
    // Taking it back removes the next one.
    key(&mut app, "ctrl-z");
    let shown = columns(&mut app);
    assert_eq!(shown[1], titles(&["Tres", "Cuatro"]));
    assert!(!shown[0].contains(&"Tres".to_string()));
}

#[gpui_kit::test]
fn a_move_is_undone_from_the_notice_and_with_ctrl_z(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    let from = centre_of_row(&mut app, "Dos");
    let to = centre(&mut app, ("zone-scroll", 1usize));
    drag(&mut app, from, to);
    assert_eq!(task_of(&mut app, "Dos").progress, Progress::Doing);
    assert!(app.present("toast-undo"));
    app.click("toast-undo");
    app.frame();
    assert_eq!(task_of(&mut app, "Dos").progress, Progress::Todo);

    focus(&mut app, "Dos");
    key(&mut app, "alt-right");
    assert_eq!(task_of(&mut app, "Dos").progress, Progress::Doing);
    key(&mut app, "ctrl-z");
    assert_eq!(task_of(&mut app, "Dos").progress, Progress::Todo);
}

#[gpui_kit::test]
fn the_row_and_the_detail_say_in_progress_and_change_it(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = open(cx, &tmp, locale, BIG);
        // Back to the list: In progress is said with words in the row.
        app.click(format!("view-{:?}", TaskView::List));
        app.frame();
        let tres = row(&mut app, "Tres");
        assert!(
            app.label(tres.clone())
                .ends_with(&text::doing(language).to_lowercase())
        );
        let uno = row(&mut app, "Uno");
        assert!(
            !app.label(uno)
                .contains(&text::doing(language).to_lowercase())
        );

        // The detail has the field of a pending task, and not of a done one.
        app.click(tres);
        app.frame();
        assert!(app.present("detail-progress"));
        assert_eq!(app.label("detail-progress"), text::progress_label(language));
        assert_eq!(
            app.cx
                .update(|w, _| w.find("detail-progress-Doing").checked()),
            Some(true)
        );
        // What is being written is not lost by changing it.
        super::task_detail::write(&mut app, "detail-title", "Tres y medio");
        app.click("detail-progress-Todo");
        app.frame();
        let task = task_of(&mut app, "Tres y medio");
        assert_eq!(task.progress, Progress::Todo);
        assert_eq!(
            app.view.read_with(app.cx, |v, cx| v.detail_title(cx)),
            Some("Tres y medio".to_string())
        );
        // From the detail the notice is the same, and undoes it.
        assert!(app.present("toast-undo"));
        key(&mut app, "escape");
    }
}

#[gpui_kit::test]
fn a_done_task_has_no_progress_field(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    let hecha = row(&mut app, "Hecha");
    app.click(hecha);
    app.frame();
    assert!(app.present("detail-completed"));
    assert!(!app.present("detail-progress"));
}

#[gpui_kit::test]
fn three_columns_at_the_smallest_window_and_in_the_dark_with_motion_still(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", SMALL);
    for theme in [ThemePreference::Dark, ThemePreference::Light] {
        app.cx
            .update(|window, cx| app.view.update(cx, |v, cx| v.set_theme(theme, window, cx)));
        app.frame();
        assert!(app.present(("zone", 2usize)));
    }
    let bounds = |app: &mut Started, at: usize| {
        app.cx
            .update(|window, _| window.find(("zone", at)).bounds())
    };
    let (a, b, c) = (
        bounds(&mut app, 0),
        bounds(&mut app, 1),
        bounds(&mut app, 2),
    );
    assert_eq!(a.top(), b.top());
    assert_eq!(b.top(), c.top());
    assert!(b.left() >= a.right() - px(1.));
    assert!(c.left() >= b.right() - px(1.));
    assert!(c.right() <= px(SMALL.0) + px(1.));
    app.view.update(app.cx, |v, cx| {
        v.set_motion(MotionPreference::Still, cx);
    });
    let from = centre_of_row(&mut app, "Uno");
    let to = centre(&mut app, ("zone-scroll", 1usize));
    drag(&mut app, from, to);
    assert_eq!(task_of(&mut app, "Uno").progress, Progress::Doing);
    let _: Option<Date> = None;
}

#[gpui_kit::test]
fn the_title_keeps_its_room_beside_the_four_views(cx: &mut TestAppContext) {
    for (locale, width) in [("es", 1200.), ("en-US", 1200.), ("es", 1100.)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = open(cx, &tmp, locale, (width, 760.));
        for list in ["ctrl-1", "ctrl-2", "ctrl-3", "ctrl-4"] {
            key(&mut app, list);
            let title = app
                .cx
                .update(|window, _| window.find("tasks-title").bounds());
            assert!(f32::from(title.size.height) < 45., "{list} {title:?}");
            if width == 1200. {
                assert!(app.present("view-switch"), "{list}");
                let switch = app
                    .cx
                    .update(|window, _| window.find("view-switch").bounds());
                assert!(title.right() <= switch.left(), "{title:?} {switch:?}");
            }
        }
    }
}
