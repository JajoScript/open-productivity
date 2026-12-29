// SPDX-License-Identifier: GPL-3.0-or-later

//! The week view: where it is offered, its columns and bar, moving a task to a day or to no
//! date with the pointer and the keyboard, taking it back, and the day changing at midnight.

use gpui_kit::{Bounds, Point};
use open_productivity_core::dates::{Date, Time};
use open_productivity_core::{
    Due, Every, Language, Recurrence, TaskChange, TaskId, TaskView, recurrence,
};

use super::drag::{drag, hold, release};
use super::tasks::{has_focus, key, row};
use super::*;
use crate::screens::tasks::week::days_that_fit;
use crate::state::cause::Cause;
use crate::state::{Section, TaskList};

const TODAY: Date = Date::constant(2026, 12, 12);

fn day(n: i8) -> Date {
    Date::constant(2026, 12, n)
}

fn daily() -> Recurrence {
    Recurrence {
        interval: 1,
        every: Every::Days,
        from: recurrence::From::Due,
    }
}

/// Today is 2026-12-12. Late, with no date, two for today (one at 18:00), tomorrow, one that
/// repeats, one far away and one completed.
fn seed(tmp: &tempfile::TempDir) {
    let mut session = Session::start(dirs(tmp), None);
    session.create(&tmp.path().join("ws").join("Mine"));
    let mut add = |title: &str, date: Option<Date>| session.add_task_in(title, None, date).unwrap();
    add("Vieja", Some(day(9)));
    add("Sin", None);
    add("Otra sin", None);
    add("Hoy", Some(TODAY));
    let timed = add("Con hora", Some(TODAY));
    add("Manana", Some(day(13)));
    let repeats = add("Repite", Some(day(14)));
    add("Lejana", Some(day(25)));
    let done = add("Hecha", Some(TODAY));
    session.set_task_completed(&done, true, &jiff::ZonedDateTime::now());
    session.update_task(
        &timed,
        TaskChange::Due(Some(Due {
            date: TODAY,
            time: Some(Time::constant(18, 0, 0, 0)),
        })),
    );
    session.set_task_recurrence(&repeats, Some(daily()), TODAY);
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
    app.view.update(app.cx, |v, cx| {
        v.choose_view(TaskList::All, TaskView::Week, cx)
    });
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

fn due_of(app: &mut Started, title: &str) -> Option<Due> {
    app.view.read_with(app.cx, |v, _| {
        v.session
            .tasks()
            .iter()
            .find(|task| task.title == title)
            .unwrap()
            .due
    })
}

/// The titles in each zone as the board drew them: late, no date, then the days.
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

fn bounds(app: &mut Started, id: impl Into<ElementId>) -> Bounds<Pixels> {
    let id = id.into();
    app.cx.update(|window, _| window.find(id).bounds())
}

fn centre(app: &mut Started, id: impl Into<ElementId>) -> Point<Pixels> {
    bounds(app, id).center()
}

fn centre_of_row(app: &mut Started, title: &str) -> Point<Pixels> {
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

fn announced(app: &mut Started) -> String {
    app.view
        .read_with(app.cx, |v, _| v.announcement.to_string())
}

fn offset(app: &mut Started) -> i64 {
    app.view.read_with(app.cx, |v, _| v.week_offset)
}

#[test]
fn the_days_that_fit_go_from_one_to_seven_with_the_first_column_counting() {
    assert_eq!(days_that_fit(0.), 1);
    assert_eq!(days_that_fit(150.), 1);
    assert_eq!(days_that_fit(449.), 1);
    assert_eq!(days_that_fit(450.), 2);
    assert_eq!(days_that_fit(536.), 2);
    assert_eq!(days_that_fit(816.), 4);
    assert_eq!(days_that_fit(1200.), 7);
    assert_eq!(days_that_fit(9000.), 7);
}

#[gpui_kit::test]
fn the_week_is_offered_in_every_list_but_today_and_a_saved_week_for_today_is_a_list(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    {
        let mut app = open(cx, &tmp, "es", BIG);
        assert!(app.present("view-Week"));
        assert_eq!(app.label("view-Week"), "Semana");
        for list in ["ctrl-2", "ctrl-3", "ctrl-4"] {
            key(&mut app, list);
            assert!(app.present("view-Week"), "{list}");
        }
        key(&mut app, "ctrl-1");
        assert!(app.present("view-List"));
        assert!(app.present("view-Eisenhower"));
        assert!(!app.present("view-Week"));
        let group = {
            app.view
                .update(app.cx, |v, _| v.session.add_group("Casa", None))
                .unwrap();
            app.view.read_with(app.cx, |v, _| v.session.groups()[0].id)
        };
        app.view.update(app.cx, |v, cx| {
            v.go_to(Section::Tasks(TaskList::Group(group)), cx)
        });
        app.frame();
        assert!(app.present("view-Week"));
        // The view is remembered by the list.
        app.view.update(app.cx, |v, cx| {
            v.choose_view(TaskList::Group(group), TaskView::Week, cx)
        });
        app.frame();
        assert!(app.present("week-bar"));
        key(&mut app, "ctrl-2");
        assert!(!app.present("week-bar"));
    }
    // Today with a week in the file, from another version or by hand: a list.
    let mut again = Session::start(dirs(&tmp), None);
    again.open(&tmp.path().join("ws").join("Mine"));
    again.set_task_view(TaskList::Today, TaskView::Week);
    assert_eq!(again.task_view(TaskList::Today), TaskView::List);
    assert_eq!(
        again.task_views(TaskList::Today),
        [TaskView::List, TaskView::Kanban, TaskView::Eisenhower]
    );
    assert_eq!(
        again.task_view(TaskList::Group(again.groups()[0].id)),
        TaskView::Week
    );
}

#[gpui_kit::test]
fn late_and_no_date_stack_in_the_first_column_and_each_day_has_its_column(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = open(cx, &tmp, locale, BIG);
        // 4 days at this width: today and the next three.
        assert_eq!(
            zones(&mut app),
            [
                titles(&["Vieja"]),
                titles(&["Sin", "Otra sin"]),
                titles(&["Hoy", "Con hora"]),
                titles(&["Manana"]),
                titles(&["Repite"]),
                titles(&[]),
            ]
        );
        let (late, none, today, next) = (
            bounds(&mut app, ("zone", 0usize)),
            bounds(&mut app, ("zone", 1usize)),
            bounds(&mut app, ("zone", 2usize)),
            bounds(&mut app, ("zone", 3usize)),
        );
        assert_eq!(late.left(), none.left());
        assert!(none.top() >= late.bottom() - px(1.));
        assert!(today.left() >= late.right() - px(1.));
        assert_eq!(today.top(), next.top());
        for zone in 2..6usize {
            assert!(bounds(&mut app, ("zone", zone)).size.width >= px(150.));
        }
        // Names, and today is said.
        assert_eq!(
            app.label(("zone", 0usize)),
            text::zone_name(language, text::overdue(language), "", 1)
        );
        assert_eq!(
            app.label(("zone", 1usize)),
            text::zone_name(language, text::week_undated(language), "", 2)
        );
        assert_eq!(
            app.label(("zone", 2usize)),
            text::zone_name(
                language,
                &text::week_day_said(language, TODAY),
                &text::week_day_note(language, TODAY, TODAY),
                2
            )
        );
        // Each pending task is in a column or counted as on another day.
        let shown: usize = zones(&mut app).iter().map(Vec::len).sum();
        let (_, said) = text::week_outside(language, 0, 1).unwrap();
        assert_eq!(app.label("week-outside"), said);
        assert_eq!(shown + 1, 8);
        // The bar reads the whole range.
        assert_eq!(
            app.label("week-range"),
            text::week_range(language, TODAY, day(15))
        );
        assert_eq!(app.label("week-bar"), text::week_bar(language));
    }
}

#[gpui_kit::test]
fn fewer_days_fit_in_a_narrow_window_and_nothing_is_cut(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", SMALL);
    assert_eq!(zones(&mut app).len(), 4);
    let window = 720.;
    for zone in 0..4usize {
        let b = bounds(&mut app, ("zone", zone));
        assert!(b.right() <= px(window) + px(1.));
        assert!(b.size.width >= px(150.), "{zone}: {:?}", b.size.width);
    }
    for id in [
        "week-previous",
        "week-today",
        "week-next",
        "week-range",
        "week-outside",
    ] {
        let b = bounds(&mut app, id);
        assert!(b.right() <= px(window), "{id}");
        assert!(b.size.width > px(0.));
    }
    // Repite and Lejana are on days out of view, and the bar says so.
    assert_eq!(
        app.label("week-outside"),
        text::week_outside(Language::Es, 0, 2).unwrap().1
    );
    // The selector is a menu here.
    assert!(!app.present("view-switch"));
    assert!(app.present("view-button"));
}

#[gpui_kit::test]
fn the_bar_goes_by_the_days_in_view_and_today_comes_back(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    let es = Language::Es;
    // Before today there is nothing to go to.
    app.click("week-previous");
    app.frame();
    assert_eq!(offset(&mut app), 0);

    app.click("week-next");
    app.frame();
    assert_eq!(offset(&mut app), 4);
    assert_eq!(
        app.label("week-range"),
        text::week_range(es, day(16), day(19))
    );
    assert_eq!(announced(&mut app), text::week_range(es, day(16), day(19)));
    // Late and no date stay; the days before the range are counted, and the ones after.
    assert_eq!(zones(&mut app)[0], titles(&["Vieja"]));
    assert_eq!(zones(&mut app)[1], titles(&["Sin", "Otra sin"]));
    assert_eq!(
        app.label("week-outside"),
        text::week_outside(es, 4, 1).unwrap().1
    );
    // The accent square only where today is.
    assert!(app.label(("zone", 2usize)).contains("2026-12-16"));

    app.click("week-next");
    app.click("week-next");
    app.frame();
    assert_eq!(offset(&mut app), 12);
    assert_eq!(zones(&mut app)[3], titles(&["Lejana"]));
    assert_eq!(
        app.label("week-outside"),
        text::week_outside(es, 4, 0).unwrap().1
    );
    app.click("week-previous");
    app.frame();
    assert_eq!(offset(&mut app), 8);
    app.click("week-today");
    app.frame();
    assert_eq!(offset(&mut app), 0);
    assert_eq!(announced(&mut app), text::week_range(es, TODAY, day(15)));
    // Choosing another view starts again from today.
    app.click("week-next");
    app.view.update(app.cx, |v, cx| {
        v.choose_view(TaskList::All, TaskView::List, cx)
    });
    app.view.update(app.cx, |v, cx| {
        v.choose_view(TaskList::All, TaskView::Week, cx)
    });
    assert_eq!(offset(&mut app), 0);
}

#[gpui_kit::test]
fn the_three_buttons_of_the_bar_are_reached_with_tab(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    let mut seen = Vec::new();
    for _ in 0..40 {
        key(&mut app, "tab");
        for id in ["week-previous", "week-today", "week-next"] {
            if has_focus(&mut app, id) && !seen.contains(&id) {
                seen.push(id);
            }
        }
    }
    assert_eq!(seen, ["week-previous", "week-today", "week-next"]);
    // Enter does what the pointer does.
    key(&mut app, "shift-tab");
    for _ in 0..40 {
        if has_focus(&mut app, "week-next") {
            break;
        }
        key(&mut app, "tab");
    }
    key(&mut app, "enter");
    assert_eq!(offset(&mut app), 4);
}

#[gpui_kit::test]
fn dragging_to_a_day_changes_the_date_and_keeps_the_time_and_it_is_undone(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = open(cx, &tmp, locale, BIG);
        let before = due_of(&mut app, "Con hora");
        let from = centre_of_row(&mut app, "Con hora");
        let to = centre(&mut app, ("zone-scroll", 4usize));
        hold(&mut app, from, to);
        // The column says it would take it, in its own words.
        assert!(app.present(("zone-drop", 4usize)));
        assert_eq!(
            app.label(("zone-drop", 4usize)),
            text::drop_on_day(language, &text::week_day_name(language, day(14)))
        );
        release(&mut app, to);
        let after = due_of(&mut app, "Con hora").unwrap();
        assert_eq!(after.date, day(14));
        assert_eq!(after.time, before.unwrap().time);
        assert_eq!(zones(&mut app)[4], titles(&["Con hora", "Repite"]));
        assert_eq!(
            toast_text(&mut app).unwrap(),
            text::cause(
                language,
                &Cause::Rescheduled {
                    count: 1,
                    date: day(14)
                }
            )
        );
        assert!(app.present("toast-undo"));
        app.click("toast-undo");
        app.frame();
        assert_eq!(due_of(&mut app, "Con hora"), before);

        // Ctrl+Z too, and a late one goes to a day.
        let from = centre_of_row(&mut app, "Vieja");
        let to = centre(&mut app, ("zone-scroll", 2usize));
        drag(&mut app, from, to);
        assert_eq!(due_of(&mut app, "Vieja").unwrap().date, TODAY);
        assert_eq!(zones(&mut app)[0], titles(&[]));
        key(&mut app, "ctrl-z");
        assert_eq!(due_of(&mut app, "Vieja").unwrap().date, day(9));
        assert_eq!(zones(&mut app)[0], titles(&["Vieja"]));
    }
}

#[gpui_kit::test]
fn a_task_that_repeats_keeps_its_rule_on_a_day_and_cannot_lose_its_date(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "en-US", BIG);
    let from = centre_of_row(&mut app, "Repite");
    let to = centre(&mut app, ("zone-scroll", 2usize));
    drag(&mut app, from, to);
    assert_eq!(due_of(&mut app, "Repite").unwrap().date, TODAY);
    let rule = app.view.read_with(app.cx, |v, _| {
        v.session
            .tasks()
            .iter()
            .find(|t| t.title == "Repite")
            .unwrap()
            .recurrence
            .clone()
    });
    assert_eq!(rule, Some(daily()));

    // To no date: refused, and the notice says why; nothing changes or can be undone.
    let from = centre_of_row(&mut app, "Repite");
    let to = centre(&mut app, ("zone-scroll", 1usize));
    drag(&mut app, from, to);
    assert_eq!(due_of(&mut app, "Repite").unwrap().date, TODAY);
    assert_eq!(
        toast_text(&mut app).unwrap(),
        text::cause(
            Language::En,
            &Cause::KeepsItsDate {
                title: "Repite".into()
            }
        )
    );
    assert!(!app.present("toast-undo"));
    assert_eq!(zones(&mut app)[1], titles(&["Sin", "Otra sin"]));
}

#[gpui_kit::test]
fn moving_to_no_date_drops_date_and_time_and_is_undone(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    let before = due_of(&mut app, "Con hora");
    let from = centre_of_row(&mut app, "Con hora");
    let to = centre(&mut app, ("zone-scroll", 1usize));
    hold(&mut app, from, to);
    assert_eq!(
        app.label(("zone-drop", 1usize)),
        text::week_drop_undated(Language::Es)
    );
    release(&mut app, to);
    assert_eq!(due_of(&mut app, "Con hora"), None);
    assert_eq!(zones(&mut app)[1], titles(&["Sin", "Otra sin", "Con hora"]));
    assert_eq!(
        toast_text(&mut app).unwrap(),
        text::cause(
            Language::Es,
            &Cause::Unscheduled {
                title: "Con hora".into()
            }
        )
    );
    app.click("toast-undo");
    app.frame();
    assert_eq!(due_of(&mut app, "Con hora"), before);
    assert_eq!(zones(&mut app)[2], titles(&["Hoy", "Con hora"]));
}

#[gpui_kit::test]
fn the_late_column_is_where_a_task_is_not_where_it_goes(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    let from = centre_of_row(&mut app, "Hoy");
    let to = centre(&mut app, ("zone-scroll", 0usize));
    hold(&mut app, from, to);
    assert!(!app.present(("zone-drop", 0usize)));
    release(&mut app, to);
    assert_eq!(due_of(&mut app, "Hoy").unwrap().date, TODAY);
    assert!(toast_text(&mut app).is_none());

    // With the keyboard: from the first day, left is no date; up from there is late: nothing.
    focus(&mut app, "Hoy");
    key(&mut app, "alt-left");
    assert_eq!(due_of(&mut app, "Hoy"), None);
    key(&mut app, "alt-up");
    assert_eq!(due_of(&mut app, "Hoy"), None);
}

#[gpui_kit::test]
fn alt_and_the_arrows_move_a_task_between_days_and_stop_at_the_edge_of_the_range(
    cx: &mut TestAppContext,
) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = open(cx, &tmp, locale, BIG);
        focus(&mut app, "Sin");
        // Right of the first column is the first day.
        key(&mut app, "alt-right");
        assert_eq!(due_of(&mut app, "Sin").unwrap().date, TODAY);
        let sin = row(&mut app, "Sin");
        assert!(has_focus(&mut app, sin));
        assert_eq!(
            announced(&mut app),
            text::cause(
                language,
                &Cause::Rescheduled {
                    count: 1,
                    date: TODAY
                }
            )
        );
        for expected in [13, 14, 15] {
            key(&mut app, "alt-right");
            assert_eq!(due_of(&mut app, "Sin").unwrap().date, day(expected));
        }
        // The last day in view: no other week is brought in, and nothing changes.
        let toast = toast_text(&mut app);
        key(&mut app, "alt-right");
        assert_eq!(due_of(&mut app, "Sin").unwrap().date, day(15));
        assert_eq!(offset(&mut app), 0);
        assert_eq!(toast_text(&mut app), toast);
        // And back, down to no date.
        for expected in [14, 13, 12] {
            key(&mut app, "alt-left");
            assert_eq!(due_of(&mut app, "Sin").unwrap().date, day(expected));
        }
        key(&mut app, "alt-left");
        assert_eq!(due_of(&mut app, "Sin"), None);
        let sin = row(&mut app, "Sin");
        assert!(has_focus(&mut app, sin));
        key(&mut app, "ctrl-z");
        assert_eq!(due_of(&mut app, "Sin").unwrap().date, TODAY);
    }
}

#[gpui_kit::test]
fn the_arrows_walk_the_rows_and_the_columns(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    focus(&mut app, "Vieja");
    key(&mut app, "down");
    let next = row(&mut app, "Sin");
    assert!(has_focus(&mut app, next));
    key(&mut app, "right");
    let beside = row(&mut app, "Hoy");
    assert!(has_focus(&mut app, beside));
    key(&mut app, "right");
    let beside = row(&mut app, "Manana");
    assert!(has_focus(&mut app, beside));
    key(&mut app, "left");
    key(&mut app, "left");
    let back = row(&mut app, "Sin");
    assert!(has_focus(&mut app, back));
    // Left of the first column there is nothing.
    key(&mut app, "left");
    let again = row(&mut app, "Sin");
    assert!(has_focus(&mut app, again));
}

#[gpui_kit::test]
fn a_task_is_completed_and_opened_from_the_week(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    let check = super::tasks::mark(&mut app, "Hoy");
    super::tasks::click(&mut app, check);
    assert_eq!(zones(&mut app)[2], titles(&["Con hora"]));
    key(&mut app, "ctrl-z");
    assert_eq!(zones(&mut app)[2], titles(&["Hoy", "Con hora"]));
    let id = row(&mut app, "Manana");
    super::tasks::click(&mut app, id);
    assert_eq!(
        app.view.read_with(app.cx, |v, _| v.detail_id()),
        Some(id_of(&mut app, "Manana"))
    );
    assert!(app.present("board"));
}

#[gpui_kit::test]
fn the_day_changes_by_itself_at_midnight(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    app.time.set(at(23, 59, 30));
    app.pass(Duration::from_secs(60));
    assert_eq!(zones(&mut app)[2], titles(&["Hoy", "Con hora"]));
    app.time
        .set(Moment::new(2026, 12, 13, 0, 0, 5).expect("a date"));
    app.pass(Duration::from_secs(60));
    // What was for today is late now, and the first column of days is the 13th.
    assert_eq!(zones(&mut app)[0], titles(&["Vieja", "Hoy", "Con hora"]));
    assert_eq!(zones(&mut app)[2], titles(&["Manana"]));
    assert_eq!(
        app.label("week-range"),
        text::week_range(Language::Es, day(13), day(16))
    );
}

#[gpui_kit::test]
fn the_week_draws_in_the_dark_and_with_motion_still(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "en-US", BIG);
    for theme in [ThemePreference::Dark, ThemePreference::Light] {
        app.cx
            .update(|window, cx| app.view.update(cx, |v, cx| v.set_theme(theme, window, cx)));
        app.frame();
        assert!(app.present(("zone", 5usize)));
        assert!(app.present("week-bar"));
    }
    app.view.update(app.cx, |v, cx| {
        v.set_motion(MotionPreference::Still, cx);
    });
    let from = centre_of_row(&mut app, "Sin");
    let to = centre(&mut app, ("zone-scroll", 3usize));
    drag(&mut app, from, to);
    assert_eq!(due_of(&mut app, "Sin").unwrap().date, day(13));
}

#[gpui_kit::test]
fn a_date_changed_outside_the_open_detail_stays_when_the_detail_closes(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    let close = |app: &mut Started| {
        app.cx
            .update(|window, cx| app.view.update(cx, |v, cx| v.close_detail(window, cx)));
        app.frame();
    };
    let open_task = |app: &mut Started, title: &str| {
        let id = id_of(app, title);
        app.cx
            .update(|window, cx| app.view.update(cx, |v, cx| v.open_detail(id, window, cx)));
        app.frame();
        id
    };
    let to = |app: &mut Started, id: TaskId, zone: usize| {
        app.cx.update(|window, cx| {
            app.view
                .update(cx, |v, cx| v.move_to_zone(id, zone, window, cx))
        });
        app.frame();
    };
    // To another day, with its time.
    let id = open_task(&mut app, "Con hora");
    let before = due_of(&mut app, "Con hora").unwrap();
    to(&mut app, id, 3);
    let moved = Due {
        date: day(13),
        ..before
    };
    assert_eq!(due_of(&mut app, "Con hora"), Some(moved));
    close(&mut app);
    assert_eq!(due_of(&mut app, "Con hora"), Some(moved));
    // To no date, and taken back with the detail open.
    let id = open_task(&mut app, "Con hora");
    to(&mut app, id, 1);
    assert_eq!(due_of(&mut app, "Con hora"), None);
    app.cx
        .update(|window, cx| app.view.update(cx, |v, cx| v.undo_last(true, window, cx)));
    app.frame();
    assert_eq!(due_of(&mut app, "Con hora"), Some(moved));
    close(&mut app);
    assert_eq!(due_of(&mut app, "Con hora"), Some(moved));
    let id = open_task(&mut app, "Con hora");
    to(&mut app, id, 1);
    close(&mut app);
    assert_eq!(due_of(&mut app, "Con hora"), None);
    // From the menu of dates of the list.
    let id = open_task(&mut app, "Hoy");
    app.cx.update(|_, cx| {
        app.view.update(cx, |v, cx| {
            v.session.reschedule(&[id], day(20));
            cx.notify();
        })
    });
    app.frame();
    close(&mut app);
    assert_eq!(due_of(&mut app, "Hoy").unwrap().date, day(20));
}
