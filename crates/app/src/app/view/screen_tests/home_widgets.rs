// SPDX-License-Identifier: GPL-3.0-or-later

//! The widgets of Home: what they count, what they say when there is nothing or the tasks
//! could not be read, where their links go, when they change, and that they fit.

use open_productivity_core::dates::Date;
use open_productivity_core::task_lists;
use open_productivity_core::{Language, TaskChange};

use super::*;
use crate::state::{Section, TaskList};

/// The injected clock of these tests says Saturday 12 December 2026.
const TODAY: Date = Date::constant(2026, 12, 12);

fn day(offset: i64) -> Date {
    use jiff::ToSpan as _;
    TODAY.checked_add(offset.days()).unwrap()
}

/// A workspace with these tasks, due `offset` days from today (`None`: no date), and nothing
/// open yet.
fn seed(tmp: &tempfile::TempDir, tasks: &[Option<i64>]) {
    let mut session = Session::start(dirs(tmp), None);
    session.create(&tmp.path().join("ws").join("Mine"));
    for (n, offset) in tasks.iter().enumerate() {
        session
            .add_task_on(&format!("Task {n}"), offset.map(day))
            .expect("added");
    }
}

fn open<'a>(
    cx: &'a mut TestAppContext,
    tmp: &tempfile::TempDir,
    locale: &str,
    window: (f32, f32),
) -> Started<'a> {
    start(cx, tmp, locale, None, window_size_of(window))
}

fn number(app: &mut Started, id: &'static str) -> String {
    app.label(id)
}

/// Some of each: 3 today, 1 tomorrow, 1 in five days, 1 later, 1 without a date, and overdue
/// ones from yesterday, 3 days ago and 12 days ago.
fn mixed() -> Vec<Option<i64>> {
    vec![
        Some(0),
        Some(0),
        Some(0),
        Some(1),
        Some(5),
        Some(9),
        None,
        Some(-1),
        Some(-3),
        Some(-12),
    ]
}

#[gpui_kit::test]
fn the_widgets_count_the_pending_and_the_overdue_in_both_languages(cx: &mut TestAppContext) {
    for (locale, l) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp, &mixed());
        let mut app = open(cx, &tmp, locale, BIG);
        assert_eq!(number(&mut app, "pending-number"), "10");
        assert_eq!(number(&mut app, "overdue-number"), "3");
        assert_eq!(
            app.label("pending-text"),
            [
                text::pending_next_days(l, 5),
                text::pending_rest(l, 1, 1, 3)
            ]
            .join(". ")
        );
        assert_eq!(
            app.label("overdue-text"),
            text::overdue_oldest(l, day(-12), false)
        );
        // The same number "All" shows.
        let all = app.view.read_with(app.cx, |v, _| {
            task_lists::all(v.session.tasks()).len().to_string()
        });
        assert_eq!(number(&mut app, "pending-number"), all);
        // A sentence with the numbers of each chart, for a screen reader.
        assert_eq!(
            app.label("pending-chart"),
            text::pending_chart_said(l, TODAY, &[3, 1, 0, 0, 0, 1, 0])
        );
        assert_eq!(
            app.label("overdue-chart"),
            text::overdue_chart_said(l, [1, 1, 1])
        );
        app.cx.update(|win, _| {
            assert_eq!(
                win.find("pending-title").label(),
                Some(text::pending_title(l))
            );
            assert_eq!(
                win.find("overdue-link").label().unwrap(),
                text::see_overdue(l)
            );
            assert_eq!(win.find("pending-link").label().unwrap(), text::see_all(l));
        });
    }
}

#[gpui_kit::test]
fn the_sentences_of_the_charts_follow_the_day(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &mixed());
    let mut app = open(cx, &tmp, "es", BIG);
    assert_eq!(
        app.label("pending-chart"),
        "Próximos 7 días: hoy 3, dom 1, lun 0, mar 0, mié 0, jue 1, vie 0."
    );
    assert_eq!(
        app.label("overdue-chart"),
        "Atrasadas por antigüedad: desde ayer 1, de 2 a 7 días 1, más de 7 días 1."
    );
}

#[gpui_kit::test]
fn without_tasks_the_widgets_say_so_and_the_overdue_one_has_no_alarm(cx: &mut TestAppContext) {
    for (locale, l) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp, &[]);
        let mut app = open(cx, &tmp, locale, BIG);
        assert_eq!(number(&mut app, "pending-number"), "0");
        assert_eq!(app.label("pending-text"), text::pending_none(l));
        assert_eq!(number(&mut app, "overdue-number"), "0");
        assert_eq!(app.label("overdue-text"), text::overdue_none(l));
        app.cx.update(|win, _| {
            // No chart and no link to nothing; the other one shows its days, all at zero.
            assert!(win.try_find("overdue-chart").is_none());
            assert!(win.try_find("overdue-link").is_none());
            assert!(win.try_find("pending-chart").is_some());
        });
    }
}

#[gpui_kit::test]
fn pending_without_overdue_leaves_the_red_out(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &[Some(0), None]);
    let mut app = open(cx, &tmp, "es", BIG);
    assert_eq!(number(&mut app, "pending-number"), "2");
    assert_eq!(number(&mut app, "overdue-number"), "0");
    app.cx
        .update(|win, _| assert!(win.try_find("overdue-link").is_none()));
}

#[gpui_kit::test]
fn unreadable_tasks_are_said_and_not_shown_as_zeros(cx: &mut TestAppContext) {
    for (locale, l) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp, &[]);
        let mut app = open(cx, &tmp, locale, BIG);
        app.view.update(app.cx, |v, cx| {
            v.session.finish_task_read(Err("disk".into()));
            cx.notify();
        });
        app.frame();
        for id in ["pending-message", "overdue-message"] {
            assert_eq!(app.label(id), text::tasks_unknown(l), "{id}");
        }
        app.cx.update(|win, _| {
            for id in [
                "pending-number",
                "overdue-number",
                "pending-chart",
                "overdue-chart",
            ] {
                assert!(win.try_find(id).is_none(), "{id}");
            }
        });
        // Read again, they are back.
        app.view.update(app.cx, |v, cx| {
            v.session.finish_task_read(Ok(Vec::new()));
            cx.notify();
        });
        app.frame();
        assert_eq!(number(&mut app, "pending-number"), "0");
    }
}

#[gpui_kit::test]
fn see_all_opens_all(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &mixed());
    let mut app = open(cx, &tmp, "es", BIG);
    app.click("pending-link");
    app.frame();
    let section = app.view.read_with(app.cx, |v, _| v.session.section);
    assert_eq!(section, Section::Tasks(TaskList::All));
}

#[gpui_kit::test]
fn see_overdue_opens_today_with_its_overdue_group_open(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &mixed());
    let mut app = open(cx, &tmp, "es", BIG);
    // It was left closed.
    app.view.update(app.cx, |v, _| v.overdue_open = false);
    app.click("overdue-link");
    app.frame();
    let (section, open, shown) = app.view.read_with(app.cx, |v, _| {
        (
            v.session.section,
            v.overdue_open,
            v.shown_rows()
                .iter()
                .filter(|(part, _)| *part == crate::screens::tasks::list::Part::Overdue)
                .count(),
        )
    });
    assert_eq!(section, Section::Tasks(TaskList::Today));
    assert!(open);
    assert_eq!(shown, 3, "the three overdue tasks are in the rows");
}

#[gpui_kit::test]
fn the_links_work_from_the_keyboard(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &mixed());
    let mut app = open(cx, &tmp, "es", BIG);
    // Tab reaches both, in the order they are read.
    let mut reached = Vec::new();
    for _ in 0..12 {
        app.press("tab");
        app.frame();
        for id in ["pending-link", "overdue-link", "change"] {
            let focused = app.cx.update(|win, _| win.find(id).focused());
            if focused == Some(true) && !reached.contains(&id) {
                reached.push(id);
            }
        }
        if reached.len() == 3 {
            break;
        }
    }
    assert_eq!(reached, ["pending-link", "overdue-link", "change"]);
    app.press("shift-tab");
    app.press("shift-tab");
    app.press("enter");
    app.frame();
    let section = app.view.read_with(app.cx, |v, _| v.session.section);
    assert_eq!(section, Section::Tasks(TaskList::All));
}

#[gpui_kit::test]
fn the_numbers_follow_a_change_of_task_of_day_and_of_data(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &[Some(0), Some(0), Some(-2), None]);
    let mut app = open(cx, &tmp, "es", BIG);
    assert_eq!(number(&mut app, "pending-number"), "4");
    assert_eq!(number(&mut app, "overdue-number"), "1");

    // A task changed: one of today goes more than a week back.
    let id = app.view.read_with(app.cx, |v, _| v.session.tasks()[0].id);
    app.view.update(app.cx, |v, cx| {
        v.session.update_task(
            &id,
            TaskChange::Due(Some(open_productivity_core::Due {
                date: day(-9),
                time: None,
            })),
        );
        cx.notify();
    });
    app.frame();
    assert_eq!(number(&mut app, "overdue-number"), "2");

    // The day changes at midnight: what was due today is behind now.
    app.time.set(Moment::new(2026, 12, 13, 0, 0, 5).unwrap());
    app.pass(Duration::from_secs(60));
    assert_eq!(number(&mut app, "pending-number"), "4");
    assert_eq!(number(&mut app, "overdue-number"), "3");

    // Data arrived from another computer, with a single task.
    let mut arrived = app
        .view
        .read_with(app.cx, |v, _| v.session.tasks().to_vec());
    arrived.truncate(1);
    app.view.update(app.cx, |v, cx| {
        v.session.finish_task_read(Ok(arrived));
        cx.notify();
    });
    app.frame();
    assert_eq!(number(&mut app, "pending-number"), "1");
    assert_eq!(number(&mut app, "overdue-number"), "1");
}

#[gpui_kit::test]
fn the_field_advancing_does_not_build_the_widgets_again(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &mixed());
    let app = open(cx, &tmp, "es", BIG);
    let (pending, overdue) = app.view.read_with(app.cx, |v, cx| {
        (
            v.pending.read(cx).render_counter(),
            v.overdue.read(cx).render_counter(),
        )
    });
    app.cx.update(|window, cx| window.draw(cx).clear(cx));
    let before = (pending.get(), overdue.get());
    for _ in 0..24 {
        app.cx.executor().advance_clock(Duration::from_millis(84));
        app.cx.run_until_parked();
        app.cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    assert_eq!((pending.get(), overdue.get()), before);
}

/// Many tasks on each day, so that no column and no row of squares fits whole.
fn crowded() -> Vec<Option<i64>> {
    let mut tasks = Vec::new();
    for (offset, count) in [(0, 40), (1, 3), (3, 25), (-1, 3), (-4, 60), (-30, 20)] {
        tasks.extend(std::iter::repeat_n(Some(offset), count));
    }
    tasks
}

#[gpui_kit::test]
fn the_widgets_fit_at_the_three_sizes_in_both_languages_with_few_and_many_tasks(
    cx: &mut TestAppContext,
) {
    let ids = [
        "pending-title",
        "pending-number",
        "pending-text",
        "pending-chart",
        "pending-link",
        "overdue-title",
        "overdue-number",
        "overdue-text",
        "overdue-chart",
        "overdue-link",
        "workspace-title",
        "workspace-path",
        "change",
    ];
    for locale in ["es", "en-US"] {
        for window in [BIG, MEDIUM, SMALL] {
            for (which, tasks) in [("mixed", mixed()), ("crowded", crowded())] {
                let tmp = tempfile::tempdir().unwrap();
                seed(&tmp, &tasks);
                let mut app = open(cx, &tmp, locale, window);
                let what = format!("home widgets {which} {locale} {window:?}");
                assert_laid_out(&mut app, "home", &super::ids(&ids), window, &what);
                let (w, h) = layout::content(window.0, window.1, false);
                let wide = layout::widgets(w, h, layout::home(w, h).top_h);
                app.cx.update(|win, _| {
                    for (widget, id, count) in [
                        ("pending", "pending-text", "pending-number"),
                        ("overdue", "overdue-text", "overdue-number"),
                    ] {
                        let cell = win.find(widget).bounds();
                        let line = win.find(id).bounds();
                        let number = win.find(count).bounds();
                        // The text stays in its widget, beside the number and whole.
                        assert!(line.right() <= cell.right(), "{what}: {id} {line:?}");
                        if widget == "pending" && wide.text_below {
                            assert!(line.top() >= number.bottom(), "{what}: {id}");
                        } else {
                            assert!(line.left() >= number.right(), "{what}: {id}");
                        }
                        // It was not broken more than the room reserved for it.
                        assert!(f32::from(line.size.height) <= 69.5, "{what}: {id} {line:?}");
                    }
                    // The charts and the link end inside the widget.
                    for (widget, chart, link) in [
                        ("pending", "pending-chart", "pending-link"),
                        ("overdue", "overdue-chart", "overdue-link"),
                    ] {
                        let cell = win.find(widget).bounds();
                        let chart = win.find(chart).bounds();
                        let link = win.find(link).bounds();
                        assert!(chart.bottom() <= link.top(), "{what}: {chart:?} {link:?}");
                        assert!(link.bottom() <= cell.bottom(), "{what}");
                        assert!(chart.left() >= cell.left() && chart.right() <= cell.right());
                    }
                    let cell = win.find("pending").bounds();
                    assert!((f32::from(cell.size.height) - wide.h).abs() < 1., "{what}");
                });
            }
        }
    }
}

#[gpui_kit::test]
fn the_widgets_stack_in_a_very_narrow_window(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &mixed());
    let window = (560., 600.);
    let mut app = open(cx, &tmp, "es", window);
    app.view
        .update(app.cx, |v, cx| v.set_sidebar_collapsed(true, cx));
    app.frame();
    let (w, h) = layout::content(window.0, window.1, true);
    assert!(layout::widgets(w, h, layout::home(w, h).top_h).stacked || w >= 500.);
    let narrow = (480., 600.);
    let mut app = open(cx, &tmp, "es", narrow);
    app.view
        .update(app.cx, |v, cx| v.set_sidebar_collapsed(true, cx));
    app.frame();
    app.cx.update(|win, _| {
        let pending = win.find("pending").bounds();
        let overdue = win.find("overdue").bounds();
        assert!(
            overdue.top() >= pending.bottom() - px(1.),
            "{pending:?} {overdue:?}"
        );
        assert!((f32::from(pending.size.width) - f32::from(overdue.size.width)).abs() < 1.);
    });
}
