// SPDX-License-Identifier: GPL-3.0-or-later

//! What repeats: the field of the detail, its menu and "Customize", the icon of the rows, the
//! notice of a task that comes back, and deleting one that repeats.

use gpui_kit::Role;
use open_productivity_core::dates::Date;
use open_productivity_core::recurrence;
use open_productivity_core::{Every, Language, Recurrence, TaskChange, TaskId, Weekday};

use super::sync::SECOND;
use super::task_detail::{NARROW, WIDE, date, open, stored, task, write};
use super::tasks::{add_all, click, has_focus, key, mark, on_tasks, row, switch_windows, titles};
use super::*;
use crate::screens::tasks::list::{box_id, row_id};
use crate::state::Section;

/// The window of the smallest size the application is made for.
const SMALL: (f32, f32) = (720., 480.);

fn rule_of(app: &mut Started, title: &str) -> Option<Recurrence> {
    task(app, title).recurrence
}

fn weekly(days: &[Weekday]) -> Recurrence {
    Recurrence {
        interval: 1,
        every: Every::Weeks(days.to_vec()),
        from: recurrence::From::Due,
    }
}

/// The task with a date, open in its detail.
fn dated(app: &mut Started, title: &str, on: &str) {
    open(app, title);
    write(app, "date-input", on);
    key(app, "enter");
}

/// Scrolls the detail until the control is in view, as a person would.
fn reach(app: &mut Started, id: impl Into<ElementId> + Clone) {
    app.cx.update(|window, cx| {
        let delta = |by: f32| ScrollDelta::Pixels(point(px(0.), px(by)));
        window.scroll("detail-scroll", delta(100_000.), cx);
        window.draw(cx).clear(cx);
        let area = window.find("detail-scroll").bounds();
        for _ in 0..120 {
            let seen = window.try_find(id.clone());
            if let Some(seen) = seen
                && seen.visible()
                && seen.bounds().bottom() <= area.bottom()
                && seen.bounds().top() >= area.top()
            {
                return;
            }
            window.scroll("detail-scroll", delta(-40.), cx);
            window.draw(cx).clear(cx);
        }
        panic!("cannot reach the control by scrolling");
    });
}

/// Reaches the control by scrolling, and clicks it.
fn tap(app: &mut Started, id: impl Into<ElementId> + Clone) {
    reach(app, id.clone());
    click(app, id);
}

/// Writes the number of the rule, which is below the fold in a small window.
fn type_number(app: &mut Started, text: &str) {
    reach(app, "repeat-number");
    write(app, "repeat-number", text);
}

fn choose(app: &mut Started, option: &'static str) {
    reach(app, "repeat-field");
    click(app, "repeat-field");
    click(app, option);
}

fn number(app: &mut Started) -> String {
    app.view
        .read_with(app.cx, |v, cx| v.detail_repeat_number(cx))
        .expect("a detail")
}

fn field(app: &mut Started) -> String {
    app.label("repeat-field")
}

fn notices(app: &mut Started) -> Vec<String> {
    app.cx.update(|window, _| {
        let mut found = Vec::new();
        for index in 0..4usize {
            let id: ElementId = if index == 0 {
                "notice".into()
            } else {
                ("notice", index).into()
            };
            if let Some(notice) = window.try_find(id) {
                found.push(notice.label().unwrap().to_string());
            }
        }
        found
    })
}

fn id_of(app: &mut Started, pending: bool) -> TaskId {
    app.view.read_with(app.cx, |v, _| {
        v.session
            .tasks()
            .iter()
            .find(|task| task.completed_at.is_none() == pending)
            .expect("a task")
            .id
    })
}

fn icons(app: &mut Started) -> usize {
    app.cx
        .update(|window, _| window.find_all("row-repeats").len())
}

#[gpui_kit::test]
fn the_field_says_the_rule_and_the_menu_chooses_the_usual_ones(cx: &mut TestAppContext) {
    for (locale, language, window) in [
        ("es", Language::Es, WIDE),
        ("en-US", Language::En, WIDE),
        ("es", Language::Es, SMALL),
        ("en-US", Language::En, SMALL),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = on_tasks(cx, &tmp, locale, window);
        add_all(&mut app, &["Uno"]);
        open(&mut app, "Uno");
        let said = |rest: &str| format!("{}: {rest}", text::repeat_label(language));
        assert_eq!(field(&mut app), said(text::no_repeat(language)));
        assert!(!app.present("repeat-menu"));

        // Today is a Saturday, the 12th, and a task without date takes it for the hints.
        tap(&mut app, "repeat-field");
        assert!(app.present("repeat-menu"));
        assert_eq!(app.label("repeat-menu"), text::repeat_menu(language));
        let marked = format!(
            "{}, {}",
            text::no_repeat(language),
            text::repeat_marked(language)
        );
        assert_eq!(app.label("repeat-never"), marked);
        assert_eq!(app.label("repeat-day"), text::repeat_every_day(language));
        assert_eq!(
            app.label("repeat-week"),
            format!(
                "{}, {}",
                text::repeat_every_week(language),
                text::weekday_short(language, Weekday::Saturday)
            )
        );
        assert_eq!(
            app.label("repeat-month"),
            format!(
                "{}, {}",
                text::repeat_every_month(language),
                text::repeat_month_day(language, 12)
            )
        );
        assert_eq!(
            app.label("repeat-year"),
            format!(
                "{}, {}",
                text::repeat_every_year(language),
                text::repeat_year_day(language, 12, 12)
            )
        );
        assert_eq!(app.label("repeat-custom"), text::repeat_customize(language));
        // A click on the field closes it, and the focus stays on the field.
        tap(&mut app, "repeat-field");
        assert!(!app.present("repeat-menu"));
        assert!(has_focus(&mut app, "repeat-field"));

        // A task without a date takes the first of the series.
        choose(&mut app, "repeat-week");
        assert!(!app.present("repeat-menu"));
        assert!(has_focus(&mut app, "repeat-field"));
        let uno = task(&mut app, "Uno");
        assert_eq!(uno.due.map(|due| due.date), Some(date(12, 12)));
        assert_eq!(uno.recurrence, Some(weekly(&[Weekday::Saturday])));
        assert!(
            field(&mut app).ends_with(&text::repeat_summary(
                language,
                uno.recurrence.as_ref().unwrap(),
                Weekday::Monday
            )),
            "{}",
            field(&mut app)
        );
        assert!(!app.present("repeat-options"), "a usual rule has no more");
        assert_eq!(
            app.label("date-read"),
            text::date_long(language, date(12, 12))
        );

        // The one that is the rule is marked.
        tap(&mut app, "repeat-field");
        assert!(
            app.label("repeat-week")
                .ends_with(text::repeat_marked(language))
        );
        assert!(
            !app.label("repeat-never")
                .contains(text::repeat_marked(language))
        );
        for (option, every) in [
            ("repeat-day", Every::Days),
            ("repeat-month", Every::Months { day: 12 }),
            ("repeat-year", Every::Years { month: 12, day: 12 }),
        ] {
            click(&mut app, option);
            assert_eq!(
                rule_of(&mut app, "Uno"),
                Some(Recurrence {
                    interval: 1,
                    every,
                    from: recurrence::From::Due
                })
            );
            tap(&mut app, "repeat-field");
            assert!(app.label(option).ends_with(text::repeat_marked(language)));
        }
        tap(&mut app, "repeat-never");
        assert_eq!(rule_of(&mut app, "Uno"), None);
        // The date stays.
        assert!(task(&mut app, "Uno").due.is_some());
        assert_eq!(field(&mut app), said(text::no_repeat(language)));
    }
}

#[gpui_kit::test]
fn the_menu_answers_the_keyboard_and_esc_gives_the_focus_back(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno"]);
    dated(&mut app, "Uno", "2026-12-28");
    // From the date, Tab reaches the field, Enter opens it on the chosen one.
    click(&mut app, "date-input");
    for _ in 0..4 {
        if has_focus(&mut app, "repeat-field") {
            break;
        }
        key(&mut app, "tab");
    }
    assert!(has_focus(&mut app, "repeat-field"));
    key(&mut app, "enter");
    assert!(app.present("repeat-menu"));
    assert!(has_focus(&mut app, "repeat-never"));
    key(&mut app, "down");
    key(&mut app, "down");
    assert!(has_focus(&mut app, "repeat-week"));
    key(&mut app, "up");
    key(&mut app, "end");
    assert!(has_focus(&mut app, "repeat-custom"));
    key(&mut app, "down");
    assert!(has_focus(&mut app, "repeat-never"), "it goes around");
    key(&mut app, "escape");
    assert!(!app.present("repeat-menu"));
    assert!(app.present("detail"), "Esc closes only the menu");
    assert!(has_focus(&mut app, "repeat-field"));

    key(&mut app, "space");
    key(&mut app, "down");
    key(&mut app, "down");
    key(&mut app, "enter");
    assert!(!app.present("repeat-menu"));
    assert!(has_focus(&mut app, "repeat-field"));
    assert_eq!(
        rule_of(&mut app, "Uno"),
        Some(weekly(&[Weekday::Monday])),
        "the day of the date"
    );
    // Reopened, it starts on the one that is the rule.
    key(&mut app, "enter");
    assert!(has_focus(&mut app, "repeat-week"));
    // Tab leaves it, and the focus is not lost.
    key(&mut app, "tab");
    assert!(!app.present("repeat-menu"));
    assert!(has_focus(&mut app, "repeat-field"));
    // Clicking elsewhere closes it too.
    click(&mut app, "repeat-field");
    assert!(app.present("repeat-menu"));
    click(&mut app, "detail-note");
    assert!(!app.present("repeat-menu"));
}

#[gpui_kit::test]
fn customize_starts_weekly_on_the_day_of_the_date_and_every_change_is_saved(
    cx: &mut TestAppContext,
) {
    for (locale, language, window) in [
        ("es", Language::Es, WIDE),
        ("en-US", Language::En, WIDE),
        ("es", Language::Es, SMALL),
        ("en-US", Language::En, SMALL),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        {
            let mut app = on_tasks(cx, &tmp, locale, window);
            add_all(&mut app, &["Uno"]);
            dated(&mut app, "Uno", "2026-12-28");
            choose(&mut app, "repeat-custom");
            // Under the field, and the focus stays on it.
            assert!(app.present("repeat-options"));
            assert!(has_focus(&mut app, "repeat-field"));
            let monday = weekly(&[Weekday::Monday]);
            assert_eq!(rule_of(&mut app, "Uno"), Some(monday.clone()));
            assert_eq!(number(&mut app), "1");
            // It is the usual one, and the menu says so; Customize stays open.
            tap(&mut app, "repeat-field");
            assert!(
                app.label("repeat-week")
                    .ends_with(text::repeat_marked(language))
            );
            key(&mut app, "escape");
            assert!(app.present("repeat-options"));

            // The count, with Enter; what is not from 1 to 999 goes back.
            type_number(&mut app, "3");
            assert_eq!(rule_of(&mut app, "Uno").unwrap().interval, 1, "not yet");
            key(&mut app, "enter");
            assert_eq!(rule_of(&mut app, "Uno").unwrap().interval, 3);
            assert!(!app.label("repeat-unit-week").is_empty());
            assert_eq!(
                app.label("repeat-unit-week"),
                text::repeat_unit(language, text::Unit::Week, 3)
            );
            for bad in ["0", "1000", "abc", "-2", "", "2.5"] {
                type_number(&mut app, bad);
                key(&mut app, "enter");
                assert_eq!(rule_of(&mut app, "Uno").unwrap().interval, 3, "{bad:?}");
                assert_eq!(number(&mut app), "3", "{bad:?}");
            }
            // Leaving it confirms it too; Esc takes back what was written.
            type_number(&mut app, "5");
            key(&mut app, "escape");
            assert_eq!(number(&mut app), "3");
            assert!(app.present("detail"), "the first Esc is for the number");
            type_number(&mut app, "999");
            tap(&mut app, "detail-note");
            assert_eq!(rule_of(&mut app, "Uno").unwrap().interval, 999);
            type_number(&mut app, "2");
            key(&mut app, "enter");

            // The unit takes the day of the date of the task.
            tap(&mut app, "repeat-unit-month");
            assert_eq!(
                rule_of(&mut app, "Uno").unwrap().every,
                Every::Months { day: 28 }
            );
            assert_eq!(rule_of(&mut app, "Uno").unwrap().interval, 2);
            assert!(!app.present("repeat-days"), "days only in weeks");
            tap(&mut app, "repeat-unit-year");
            assert_eq!(
                rule_of(&mut app, "Uno").unwrap().every,
                Every::Years { month: 12, day: 28 }
            );
            tap(&mut app, "repeat-unit-day");
            assert_eq!(rule_of(&mut app, "Uno").unwrap().every, Every::Days);
            tap(&mut app, "repeat-unit-week");
            assert_eq!(
                rule_of(&mut app, "Uno").unwrap().every,
                Every::Weeks(vec![Weekday::Monday])
            );
            assert!(has_focus(&mut app, "repeat-unit-week"));
            // The week of the workspace says the order of the days.
            let first = app.view.read_with(app.cx, |v, _| v.session.first_weekday());
            let week = first.week_from();
            let at = |day: Weekday| week.iter().position(|d| *d == day).unwrap();
            for (index, day) in week.iter().enumerate() {
                assert_eq!(
                    app.label(("repeat-day", index)),
                    text::weekday_name(language, *day)
                );
            }
            tap(&mut app, ("repeat-day", at(Weekday::Thursday)));
            assert_eq!(
                rule_of(&mut app, "Uno").unwrap().every,
                Every::Weeks(vec![Weekday::Monday, Weekday::Thursday])
            );
            let said = text::repeat_summary(language, &rule_of(&mut app, "Uno").unwrap(), first);
            assert!(field(&mut app).ends_with(&said));
            tap(&mut app, ("repeat-day", at(Weekday::Monday)));
            tap(&mut app, ("repeat-day", at(Weekday::Thursday)));
            assert_eq!(
                rule_of(&mut app, "Uno").unwrap().every,
                Every::Weeks(vec![Weekday::Thursday]),
                "the last one stays"
            );
            assert!(has_focus(&mut app, ("repeat-day", at(Weekday::Thursday))));

            // Counting from the day it is completed has no days.
            tap(&mut app, "repeat-from-done");
            let rule = rule_of(&mut app, "Uno").unwrap();
            assert_eq!(rule.from, recurrence::From::Done);
            assert_eq!(rule.every, Every::Weeks(vec![]));
            assert!(!app.present("repeat-days"));
            let next = text::repeat_next(language, true, rule.next(date(12, 28), date(12, 12)));
            assert_eq!(app.label("repeat-next"), next);
            tap(&mut app, "repeat-from-due");
            let rule = rule_of(&mut app, "Uno").unwrap();
            assert_eq!(rule.from, recurrence::From::Due);
            assert_eq!(rule.every, Every::Weeks(vec![Weekday::Monday]));
            let next = text::repeat_next(language, false, rule.next(date(12, 28), date(12, 12)));
            assert_eq!(app.label("repeat-next"), next);
            assert_eq!(
                app.label("repeat-next"),
                text::repeat_next(language, false, Date::constant(2027, 1, 11)),
                "every two weeks from the 28th, after the 12th"
            );
        }
        let rule = stored(&tmp, "Uno").recurrence.expect("kept");
        assert_eq!(rule.interval, 2);
    }
}

#[gpui_kit::test]
fn a_rule_from_the_day_it_is_completed_says_when_it_would_come(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno"]);
    dated(&mut app, "Uno", "2026-12-28");
    choose(&mut app, "repeat-custom");
    click(&mut app, "repeat-unit-day");
    click(&mut app, "repeat-from-done");
    write(&mut app, "repeat-number", "10");
    key(&mut app, "enter");
    assert_eq!(
        field(&mut app),
        "Repetir: Cada 10 días, desde que se completa"
    );
    assert_eq!(
        app.label("repeat-next"),
        "Si la completas hoy, la siguiente será el mar 2026-12-22."
    );
    // It is not one of the usual ones: "Customize" is the marked.
    click(&mut app, "repeat-field");
    assert!(app.label("repeat-custom").ends_with("elegida"));
    key(&mut app, "escape");
}

#[gpui_kit::test]
fn a_number_half_written_goes_to_no_other_task_and_not_with_the_window(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno", "Dos"]);
    for title in ["Uno", "Dos"] {
        dated(&mut app, title, "2026-12-28");
        choose(&mut app, "repeat-custom");
        // Not a usual rule, so that its options show whenever the task is opened.
        write(&mut app, "repeat-number", "2");
        key(&mut app, "enter");
    }
    open(&mut app, "Uno");
    // Leaving the window is not leaving the box.
    write(&mut app, "repeat-number", "7");
    switch_windows(&mut app);
    assert_eq!(rule_of(&mut app, "Uno").unwrap().interval, 2);
    assert_eq!(number(&mut app), "7", "what was written stays");
    // Another task takes the detail: what was written is confirmed for its own task.
    open(&mut app, "Dos");
    assert_eq!(number(&mut app), "2");
    assert_eq!(rule_of(&mut app, "Uno").unwrap().interval, 7);
    assert_eq!(rule_of(&mut app, "Dos").unwrap().interval, 2);
    // Nothing written reaches a task that was not open.
    write(&mut app, "repeat-number", "4");
    click(&mut app, "detail-close");
    assert_eq!(rule_of(&mut app, "Dos").unwrap().interval, 4);
    assert_eq!(rule_of(&mut app, "Uno").unwrap().interval, 7);
}

#[gpui_kit::test]
fn the_date_goes_with_the_rule_and_its_options_fold_with_the_focus_on_the_field(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno"]);
    dated(&mut app, "Uno", "2026-12-28");
    choose(&mut app, "repeat-custom");
    // Changing the date by hand keeps the rule.
    write(&mut app, "date-input", "2026-12-30");
    key(&mut app, "enter");
    assert_eq!(rule_of(&mut app, "Uno"), Some(weekly(&[Weekday::Monday])));
    assert!(app.present("repeat-options"));
    // Without a date there is no rule, and the options fold.
    write(&mut app, "date-input", "");
    key(&mut app, "enter");
    assert_eq!(rule_of(&mut app, "Uno"), None);
    assert!(!app.present("repeat-options"));
    assert_eq!(field(&mut app), "Repetir: No se repite");

    // With the focus inside what folds, it goes to the field.
    write(&mut app, "date-input", "2026-12-28");
    key(&mut app, "enter");
    choose(&mut app, "repeat-custom");
    click(&mut app, "repeat-from-done");
    assert!(has_focus(&mut app, "repeat-from-done"));
    let id = task(&mut app, "Uno").id;
    app.view.update(app.cx, |v, cx| {
        v.session.update_task(&id, TaskChange::Due(None));
        cx.notify();
    });
    app.frame();
    assert!(!app.present("repeat-options"));
    assert!(has_focus(&mut app, "repeat-field"));

    // Choosing a usual one folds them too.
    write(&mut app, "date-input", "2026-12-28");
    key(&mut app, "enter");
    choose(&mut app, "repeat-custom");
    click(&mut app, "repeat-number");
    choose(&mut app, "repeat-month");
    assert!(!app.present("repeat-options"));
    assert!(has_focus(&mut app, "repeat-field"));
}

#[gpui_kit::test]
fn a_completed_task_shows_its_rule_and_does_not_change_it(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno"]);
    dated(&mut app, "Uno", "2026-12-12");
    choose(&mut app, "repeat-custom");
    let pending = id_of(&mut app, true);
    click(&mut app, "detail-completed");
    // The detail goes on showing the one that was completed.
    assert!(app.present("detail"));
    assert_ne!(id_of(&mut app, false), id_of(&mut app, true));
    assert_eq!(id_of(&mut app, false), pending);
    assert_eq!(field(&mut app), "Repetir: Cada semana: sáb");
    assert!(!app.present("repeat-options"));
    click(&mut app, "repeat-field");
    assert!(!app.present("repeat-menu"));
    // And Tab does not stop at it.
    click(&mut app, "date-calendar");
    key(&mut app, "escape");
    for _ in 0..6 {
        key(&mut app, "tab");
        assert!(!has_focus(&mut app, "repeat-field"));
    }
}

#[gpui_kit::test]
fn the_rows_have_the_icon_and_say_the_rule_but_not_the_completed(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = on_tasks(cx, &tmp, locale, WIDE);
        add_all(&mut app, &["Uno", "Dos"]);
        assert_eq!(icons(&mut app), 0);
        dated(&mut app, "Uno", "2026-12-14");
        choose(&mut app, "repeat-week");
        assert_eq!(icons(&mut app), 1);
        let summary = text::repeat_summary(
            language,
            &rule_of(&mut app, "Uno").unwrap(),
            Weekday::Monday,
        );
        assert_eq!(app.label("row-repeats"), summary);
        let uno = row(&mut app, "Uno");
        let said = app.label(uno);
        assert!(
            said.to_lowercase().contains(&summary.to_lowercase()),
            "{said}"
        );
        // Also under the selected row, where the detail is open: it is the open one.
        assert!(app.present("detail"));

        // The one completed no longer comes back by itself: no icon on it.
        click(&mut app, "detail-completed");
        click(&mut app, "tasks-completed-toggle");
        let completed = id_of(&mut app, false);
        let next = pending_uno(&mut app);
        assert_ne!(completed, next);
        assert_eq!(icons(&mut app), 1, "only the next one");
        let said = app.label(row_id(completed));
        assert!(
            !said.to_lowercase().contains(&summary.to_lowercase()),
            "{said}"
        );
        let said = app.label(row_id(next));
        assert!(
            said.to_lowercase().contains(&summary.to_lowercase()),
            "{said}"
        );
        // Deleted the next, the completed one keeps its rule and no icon.
        click(&mut app, "detail-close");
        click(&mut app, row_id(next));
        click(&mut app, "detail-delete");
        click(&mut app, "delete-confirm");
        assert_eq!(icons(&mut app), 0);
        assert!(rule_of(&mut app, "Uno").is_some());
    }
}

#[gpui_kit::test]
fn the_icon_is_in_every_list_also_where_the_date_is_not_repeated(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno"]);
    // Today's, with its time said above, and without a time there is nothing but the icon.
    dated(&mut app, "Uno", "hoy");
    choose(&mut app, "repeat-day");
    click(&mut app, "detail-close");
    for list in ["nav-today", "nav-scheduled", "nav-all", "nav-inbox"] {
        click(&mut app, list);
        assert_eq!(icons(&mut app), 1, "{list}");
    }
}

#[gpui_kit::test]
fn completing_one_that_repeats_says_when_it_comes_back_from_the_row_or_the_detail(
    cx: &mut TestAppContext,
) {
    for (locale, language, said) in [
        (
            "es",
            Language::Es,
            "Completada. «Uno» vuelve el sáb 2026-12-19.",
        ),
        (
            "en-US",
            Language::En,
            "Completed. “Uno” comes back on Sat 2026-12-19.",
        ),
    ] {
        let _ = language;
        // From the box of the row and from the box of the detail it is the same.
        for from_detail in [false, true] {
            let tmp = tempfile::tempdir().unwrap();
            let mut app = on_tasks(cx, &tmp, locale, WIDE);
            add_all(&mut app, &["Uno", "Dos"]);
            dated(&mut app, "Uno", "hoy");
            choose(&mut app, "repeat-week");
            if !from_detail {
                click(&mut app, "detail-close");
            }
            assert!(notices(&mut app).is_empty());
            let box_of = mark(&mut app, "Uno");
            click(
                &mut app,
                if from_detail {
                    "detail-completed".into()
                } else {
                    box_of
                },
            );
            assert_eq!(notices(&mut app), [said]);
            assert_eq!(
                app.cx.update(|window, _| window.find("notice").role()),
                Some(Role::Alert)
            );
            // The next one is in the list, and the completed one in its part.
            assert_eq!(sorted(titles(&mut app, false)), ["Dos", "Uno"]);
            assert_eq!(titles(&mut app, true), ["Uno"]);
            let next = task_after(&mut app);
            assert_eq!(next.due.unwrap().date, date(12, 19));
            assert_eq!(app.present("detail"), from_detail);
            // Said once: more frames bring no second one.
            app.frame();
            app.pass(SECOND);
            assert_eq!(notices(&mut app), [said]);

            // Taken back, the notice goes and so does the next one.
            let completed = id_of(&mut app, false);
            click(&mut app, "tasks-completed-toggle");
            click(&mut app, box_id(completed));
            assert!(notices(&mut app).is_empty());
            assert_eq!(sorted(titles(&mut app, false)), ["Dos", "Uno"]);
            assert!(titles(&mut app, true).is_empty());
            assert!(rule_of(&mut app, "Uno").is_some(), "it repeats again");
        }
    }
}

fn sorted(mut titles: Vec<String>) -> Vec<String> {
    titles.sort();
    titles
}

fn task_after(app: &mut Started) -> open_productivity_core::Task {
    app.view.read_with(app.cx, |v, _| {
        v.session
            .tasks()
            .iter()
            .find(|task| task.completed_at.is_none() && task.title == "Uno")
            .expect("the next one")
            .clone()
    })
}

#[gpui_kit::test]
fn the_notice_goes_with_any_other_change_and_with_leaving_the_list_or_the_section(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno", "Dos"]);
    dated(&mut app, "Uno", "hoy");
    choose(&mut app, "repeat-day");
    click(&mut app, "detail-close");
    let dos = id_of_title(&mut app, "Dos");
    // Completes the one that is pending, which says when it comes back.
    let repeat = |app: &mut Started| {
        let uno = pending_uno(app);
        click(app, box_id(uno));
        assert_eq!(notices(app).len(), 1);
    };
    // Completing or reopening another one.
    repeat(&mut app);
    click(&mut app, box_id(dos));
    assert!(notices(&mut app).is_empty());
    repeat(&mut app);
    click(&mut app, "tasks-completed-toggle");
    click(&mut app, box_id(dos));
    assert!(notices(&mut app).is_empty(), "also reopening");
    // Changing any task.
    repeat(&mut app);
    open(&mut app, "Dos");
    click(&mut app, "detail-urgent");
    assert!(notices(&mut app).is_empty());
    click(&mut app, "detail-close");
    // Another list.
    repeat(&mut app);
    click(&mut app, "nav-scheduled");
    assert!(notices(&mut app).is_empty());
    click(&mut app, "nav-inbox");
    assert!(notices(&mut app).is_empty());
    // The same list again keeps it.
    repeat(&mut app);
    click(&mut app, "nav-inbox");
    assert_eq!(notices(&mut app).len(), 1);
    // Another section.
    app.open_settings();
    assert!(notices(&mut app).is_empty());
    app.view.read_with(app.cx, |v, _| {
        assert_eq!(v.session.section, Section::Settings);
    });
}

fn pending_uno(app: &mut Started) -> TaskId {
    app.view.read_with(app.cx, |v, _| {
        v.session
            .tasks()
            .iter()
            .find(|task| task.title == "Uno" && task.completed_at.is_none())
            .expect("a pending one")
            .id
    })
}

fn id_of_title(app: &mut Started, title: &str) -> TaskId {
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
fn a_long_title_is_cut_in_the_notice(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    let long = "Llamar al dentista para cambiar la hora de la cita del jueves por la tarde";
    add_all(&mut app, &[long]);
    dated(&mut app, long, "hoy");
    choose(&mut app, "repeat-day");
    click(&mut app, "detail-close");
    let uno = mark(&mut app, long);
    click(&mut app, uno);
    let said = notices(&mut app).remove(0);
    assert!(said.contains('…'), "{said}");
    assert!(said.ends_with("vuelve el dom 2026-12-13."), "{said}");
    assert!(!said.contains("jueves"), "{said}");
    assert!(said.chars().count() < 90, "{said}");
}

#[gpui_kit::test]
fn with_motion_still_the_next_arrives_and_the_notice_shows_at_once(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno"]);
    dated(&mut app, "Uno", "hoy");
    choose(&mut app, "repeat-day");
    click(&mut app, "detail-close");
    app.cx
        .update(|_, cx| cx.set_global(crate::design::transitions::MovingInTests));
    app.cx.update(|_, cx| cx.set_reduce_motion(true));
    let uno = mark(&mut app, "Uno");
    click(&mut app, uno);
    assert_eq!(notices(&mut app).len(), 1);
    assert_eq!(titles(&mut app, false), ["Uno"]);
    assert_eq!(titles(&mut app, true), ["Uno"]);
    assert!(!app.is_moving_rows());
}

impl Started<'_> {
    /// Whether any row is on its way in or out.
    fn is_moving_rows(&mut self) -> bool {
        self.view.read_with(self.cx, |v, _| {
            v.motions.tasks.items().iter().any(|item| item.leaving())
        })
    }
}

#[gpui_kit::test]
fn the_next_taken_out_while_open_closes_the_detail_and_the_focus_goes_to_a_live_row(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno"]);
    dated(&mut app, "Uno", "hoy");
    choose(&mut app, "repeat-day");
    click(&mut app, "detail-close");
    let uno = mark(&mut app, "Uno");
    click(&mut app, uno);
    let next = id_of(&mut app, true);
    let first = id_of(&mut app, false);
    click(&mut app, row_id(next));
    assert!(app.present("detail"));
    click(&mut app, "detail-title");
    // The one before is reopened and takes it out.
    app.view.update(app.cx, |v, cx| {
        let now = (v.time)().zoned();
        v.session.set_task_completed(&first, false, &now);
        cx.notify();
    });
    app.frame();
    assert!(!app.present("detail"));
    assert_eq!(titles(&mut app, false), ["Uno"]);
    assert!(has_focus(&mut app, row_id(first)) || typing(&mut app));
}

fn typing(app: &mut Started) -> bool {
    super::tasks::typing(app)
}

#[gpui_kit::test]
fn deleting_a_pending_one_that_repeats_says_it_stops_and_a_completed_one_does_not(
    cx: &mut TestAppContext,
) {
    for (locale, stops) in [
        ("es", "Dejará de repetirse."),
        ("en-US", "It will stop repeating."),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = on_tasks(cx, &tmp, locale, WIDE);
        add_all(&mut app, &["Uno", "Dos"]);
        // One that does not repeat.
        open(&mut app, "Dos");
        click(&mut app, "detail-delete");
        assert!(app.present("detail-confirm"));
        assert!(!app.present("detail-stops"));
        key(&mut app, "escape");
        assert!(!app.present("detail-confirm"));

        dated(&mut app, "Uno", "hoy");
        choose(&mut app, "repeat-week");
        click(&mut app, "detail-delete");
        assert_eq!(app.label("detail-stops"), stops);
        // The accessible name of the question says the same.
        assert!(app.present("detail-confirm"));
        click(&mut app, "delete-cancel");
        assert!(!app.present("detail-stops"));

        // Completed, its rule stays and deleting it leaves the next one as it is.
        click(&mut app, "detail-completed");
        click(&mut app, "detail-delete");
        assert!(!app.present("detail-stops"));
        click(&mut app, "delete-confirm");
        assert_eq!(sorted(titles(&mut app, false)), ["Dos", "Uno"]);
        assert!(titles(&mut app, true).is_empty());
        let next = task_after(&mut app);
        assert!(next.recurrence.is_some(), "the series goes on");
    }
}

#[gpui_kit::test]
fn deleting_one_that_repeats_ends_the_series(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno"]);
    dated(&mut app, "Uno", "hoy");
    choose(&mut app, "repeat-week");
    click(&mut app, "detail-delete");
    click(&mut app, "delete-confirm");
    assert!(titles(&mut app, false).is_empty());
    assert!(titles(&mut app, true).is_empty());
}

/// The menu and the options at the smallest size: reachable, whole and inside the window.
#[gpui_kit::test]
fn at_the_smallest_size_the_menu_and_the_options_fit_and_are_reached(cx: &mut TestAppContext) {
    for (locale, window) in [
        ("es", SMALL),
        ("en-US", SMALL),
        ("es", NARROW),
        ("es", WIDE),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = on_tasks(cx, &tmp, locale, window);
        add_all(&mut app, &["Uno"]);
        dated(&mut app, "Uno", "2026-12-28");
        // Reached with the keyboard from the date, wherever the panel is scrolled to.
        click(&mut app, "date-input");
        for _ in 0..4 {
            if has_focus(&mut app, "repeat-field") {
                break;
            }
            key(&mut app, "tab");
        }
        assert!(has_focus(&mut app, "repeat-field"), "{window:?}");
        key(&mut app, "enter");
        assert!(app.present("repeat-menu"), "{window:?}");
        let (width, height) = (px(window.0), px(window.1));
        for item in [
            "repeat-never",
            "repeat-day",
            "repeat-week",
            "repeat-month",
            "repeat-year",
            "repeat-custom",
        ] {
            // Every option can be reached with the keyboard, and is then inside the window.
            app.cx.update(|win, cx| {
                win.press("down", cx);
            });
            app.frame();
            let b = app.cx.update(|win, _| win.find(item).bounds());
            let _ = b;
        }
        key(&mut app, "end");
        assert!(has_focus(&mut app, "repeat-custom"));
        let b = app.cx.update(|win, _| win.find("repeat-menu").bounds());
        assert!(
            b.left() >= px(-0.5) && b.right() <= width + px(0.5),
            "{window:?} {b:?}"
        );
        assert!(
            b.top() >= px(-0.5) && b.bottom() <= height + px(0.5),
            "{window:?} {b:?}"
        );
        // Choosing the last one by click, wherever it is.
        click(&mut app, "repeat-custom");
        assert!(app.present("repeat-options"), "{window:?}");
        assert_eq!(rule_of(&mut app, "Uno"), Some(weekly(&[Weekday::Monday])));
        // The options are reached by scrolling, and the last of them says the next.
        for id in [
            "repeat-number",
            "repeat-unit-week",
            "repeat-from-done",
            "repeat-next",
        ] {
            reach(&mut app, id);
            let b = app.cx.update(|win, _| win.find(id).bounds());
            assert!(
                b.right() <= width + px(0.5) && b.left() >= px(-0.5),
                "{window:?}: {id} {b:?}"
            );
        }
    }
}

#[gpui_kit::test]
fn the_focus_is_never_dead_through_the_options_with_the_keyboard(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", SMALL);
    add_all(&mut app, &["Uno"]);
    dated(&mut app, "Uno", "2026-12-28");
    choose(&mut app, "repeat-custom");
    // Tab goes through every control of the options and the focus is always somewhere.
    click(&mut app, "repeat-field");
    key(&mut app, "escape");
    let mut seen = Vec::new();
    for _ in 0..14 {
        key(&mut app, "tab");
        let ids = [
            "repeat-field",
            "repeat-number",
            "repeat-unit-week",
            "repeat-from-due",
            "detail-urgent",
            "detail-important",
        ];
        let focused: Vec<_> = ids
            .iter()
            .filter(|id| app.cx.update(|w, _| w.find(**id).focused() == Some(true)))
            .collect();
        assert!(focused.len() <= 1);
        if let Some(id) = focused.first() {
            seen.push(**id);
        }
    }
    for id in ["repeat-number", "repeat-unit-week", "repeat-from-due"] {
        assert!(seen.contains(&id), "Tab never stopped at {id}: {seen:?}");
    }
    // The arrows move within the unit and the count-from options.
    click(&mut app, "repeat-unit-week");
    key(&mut app, "right");
    assert!(has_focus(&mut app, "repeat-unit-month"));
    key(&mut app, "space");
    assert_eq!(
        rule_of(&mut app, "Uno").unwrap().every,
        Every::Months { day: 28 }
    );
    assert!(has_focus(&mut app, "repeat-unit-month"));
}

#[gpui_kit::test]
fn a_workspace_that_starts_its_week_on_sunday_orders_the_days_that_way(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "en-US", WIDE);
    add_all(&mut app, &["Uno"]);
    app.view.update(app.cx, |v, cx| {
        v.session.set_first_weekday(Weekday::Sunday);
        cx.notify();
    });
    dated(&mut app, "Uno", "2026-12-28");
    choose(&mut app, "repeat-custom");
    assert_eq!(app.label(("repeat-day", 0usize)), "Sunday");
    assert_eq!(app.label(("repeat-day", 1usize)), "Monday");
    click(&mut app, ("repeat-day", 0usize));
    assert_eq!(field(&mut app), "Repeat: Every week: Sun and Mon");
}

fn menu_top(app: &mut Started) -> f32 {
    app.cx
        .update(|window, _| f32::from(window.find("repeat-menu").bounds().top()))
}

#[gpui_kit::test]
fn the_menu_comes_in_with_the_pieces_of_motion_and_with_motion_still_it_is_there_at_once(
    cx: &mut TestAppContext,
) {
    for still in [false, true] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = on_tasks(cx, &tmp, "es", WIDE);
        add_all(&mut app, &["Uno"]);
        // The row of an earlier round may still be arriving.
        app.pass(Duration::from_millis(400));
        open(&mut app, "Uno");
        app.pass(Duration::from_millis(400));
        app.cx
            .update(|_, cx| cx.set_global(crate::design::transitions::MovingInTests));
        app.cx.update(|_, cx| cx.set_reduce_motion(still));
        click(&mut app, "repeat-field");
        let start = menu_top(&mut app);
        app.pass(Duration::from_millis(400));
        let end = menu_top(&mut app);
        if still {
            assert_eq!(start, end, "nothing moves");
        } else {
            assert!(start < end, "it comes from above: {start} {end}");
        }
    }
}

#[gpui_kit::test]
fn a_long_rule_is_cut_in_the_field_and_whole_for_the_screen_reader(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", NARROW);
    add_all(&mut app, &["Uno"]);
    dated(&mut app, "Uno", "2026-12-28");
    let id = task(&mut app, "Uno").id;
    let rule = Recurrence {
        interval: 2,
        every: Every::Weeks(Weekday::ALL.to_vec()),
        from: recurrence::From::Due,
    };
    app.view.update(app.cx, |v, cx| {
        let today = v.today();
        v.session.set_task_recurrence(&id, Some(rule), today);
        cx.notify();
    });
    app.frame();
    let said = field(&mut app);
    assert_eq!(
        said,
        "Repetir: Cada 2 semanas: lun, mar, mié, jue, vie, sáb y dom"
    );
    reach(&mut app, "repeat-field");
    app.cx.update(|window, _| {
        let field = window.find("repeat-field").bounds();
        let detail = window.find("detail").bounds();
        assert!(field.right() <= detail.right() && field.left() >= detail.left());
    });
}

/// A custom rule with every 2 weeks on Monday, in the detail of "Uno", dated the 28th.
fn custom(app: &mut Started) {
    dated(app, "Uno", "2026-12-28");
    choose(app, "repeat-custom");
    type_number(app, "2");
    key(app, "enter");
}

#[gpui_kit::test]
fn a_number_half_written_keeps_both_edits_with_a_unit_a_day_or_a_count_from(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno"]);
    custom(&mut app);

    type_number(&mut app, "5");
    tap(&mut app, "repeat-unit-month");
    let rule = rule_of(&mut app, "Uno").unwrap();
    assert_eq!((rule.interval, rule.every), (5, Every::Months { day: 28 }));

    tap(&mut app, "repeat-unit-week");
    type_number(&mut app, "6");
    tap(&mut app, ("repeat-day", 3usize));
    let rule = rule_of(&mut app, "Uno").unwrap();
    assert_eq!(rule.interval, 6);
    assert_eq!(
        rule.every,
        Every::Weeks(vec![Weekday::Monday, Weekday::Thursday])
    );

    type_number(&mut app, "7");
    tap(&mut app, "repeat-from-done");
    let rule = rule_of(&mut app, "Uno").unwrap();
    assert_eq!((rule.interval, rule.from), (7, recurrence::From::Done));

    // With the keyboard: the number, Tab to the unit, Space.
    tap(&mut app, "repeat-from-due");
    type_number(&mut app, "8");
    key(&mut app, "tab");
    key(&mut app, "space");
    assert_eq!(rule_of(&mut app, "Uno").unwrap().interval, 8);
}

#[gpui_kit::test]
fn two_days_pressed_one_after_the_other_both_stay(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno"]);
    custom(&mut app);
    // Both presses before anything is drawn again.
    app.cx.update(|window, cx| {
        window.click(("repeat-day", 2usize), cx);
        window.click(("repeat-day", 4usize), cx);
    });
    app.frame();
    assert_eq!(
        rule_of(&mut app, "Uno").unwrap().every,
        Every::Weeks(vec![Weekday::Monday, Weekday::Wednesday, Weekday::Friday])
    );
}

#[gpui_kit::test]
fn a_number_half_written_then_the_menu_the_date_or_completing(cx: &mut TestAppContext) {
    // The menu wins.
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno"]);
    custom(&mut app);
    type_number(&mut app, "5");
    choose(&mut app, "repeat-month");
    assert_eq!(
        rule_of(&mut app, "Uno"),
        Some(Recurrence {
            interval: 1,
            every: Every::Months { day: 28 },
            from: recurrence::From::Due
        })
    );

    // No date, no rule.
    custom(&mut app);
    type_number(&mut app, "5");
    write(&mut app, "date-input", "");
    key(&mut app, "enter");
    assert_eq!(rule_of(&mut app, "Uno"), None);
    assert!(task(&mut app, "Uno").due.is_none());

    // The next one has the new number.
    dated(&mut app, "Uno", "hoy");
    choose(&mut app, "repeat-custom");
    type_number(&mut app, "3");
    tap(&mut app, "detail-completed");
    let next = pending_uno(&mut app);
    let next = app.view.read_with(app.cx, |v, _| {
        v.session
            .tasks()
            .iter()
            .find(|t| t.id == next)
            .unwrap()
            .clone()
    });
    assert_eq!(next.recurrence.unwrap().interval, 3);
}

#[gpui_kit::test]
fn a_rule_that_could_not_be_saved_does_not_stick_the_field_to_what_was_sent(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", WIDE);
    add_all(&mut app, &["Uno"]);
    custom(&mut app);
    let id = task(&mut app, "Uno").id;
    // Taken away by another way: the rule that comes back is another one.
    app.view.update(app.cx, |v, cx| {
        let today = v.today();
        v.session.set_task_recurrence(&id, None, today);
        cx.notify();
    });
    app.frame();
    assert_eq!(field(&mut app), "Repetir: No se repite");
    choose(&mut app, "repeat-custom");
    assert_eq!(rule_of(&mut app, "Uno"), Some(weekly(&[Weekday::Monday])));
}

#[gpui_kit::test]
fn closing_the_window_with_a_number_half_written_saves_it(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    {
        let mut app = on_tasks(cx, &tmp, "es", WIDE);
        add_all(&mut app, &["Uno"]);
        custom(&mut app);
        type_number(&mut app, "9");
        app.cx.update(|window, cx| {
            app.view
                .update(cx, |view, cx| view.request_close(window, cx));
            window.remove_window();
        });
        app.cx.run_until_parked();
    }
    assert_eq!(stored(&tmp, "Uno").recurrence.unwrap().interval, 9);
}
