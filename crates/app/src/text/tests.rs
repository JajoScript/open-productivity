// SPDX-License-Identifier: GPL-3.0-or-later

use super::repeat::ordinal;
use super::*;
use crate::design::scenes::Scene;
use crate::state::cause::{Cause, ProblemKind};
use crate::state::undo::Undoable;
use open_productivity_core::dates::Date;
use open_productivity_core::recurrence;
use open_productivity_core::{Every, Language, Recurrence, Weekday};
use std::path::PathBuf;

#[test]
fn the_motion_option_is_written_in_both_languages() {
    for (es, en) in [
        (motion_label(Language::Es), motion_label(Language::En)),
        (
            motion_description(Language::Es),
            motion_description(Language::En),
        ),
        (motion_still(Language::Es), motion_still(Language::En)),
        (system_option(Language::Es), system_option(Language::En)),
    ] {
        assert!(!es.is_empty() && !en.is_empty());
    }
    assert_eq!(motion_label(Language::Es), "Movimiento");
    assert_eq!(motion_still(Language::Es), "Detenido");
    assert_eq!(motion_still(Language::En), "Still");
    assert_eq!(system_option(Language::Es), "Sistema");
}

#[test]
fn the_recent_list_is_written_in_both_languages() {
    for l in Language::ALL {
        assert!(!recent_title(l).is_empty() && !recent_list(l).is_empty());
        let said = recent_open(l, "Mine", "/a/b", false, 1);
        assert!(said.contains("Mine") && said.contains("/a/b") && said.ends_with("Ctrl+2"));
        assert!(!said.contains(folder_missing(l)));
        assert!(recent_open(l, "Mine", "/a/b", true, 0).contains(folder_missing(l)));
        assert!(recent_forget(l, "Mine").contains("Mine"));
    }
    assert_ne!(
        recent_forget(Language::Es, "x"),
        recent_forget(Language::En, "x")
    );
    assert_eq!(recent_title(Language::Es), "Recientes");
    assert_ne!(recent_intro(Language::Es), recent_intro(Language::En));
    assert_eq!(recent_count(1), "1 workspace");
    assert_eq!(recent_count(4), "4 workspaces");
}

#[test]
fn every_weekday_has_distinct_names_in_both_languages() {
    for l in Language::ALL {
        let full: Vec<_> = Weekday::ALL.iter().map(|d| weekday_name(l, *d)).collect();
        let short: Vec<_> = Weekday::ALL.iter().map(|d| weekday_short(l, *d)).collect();
        for list in [full, short] {
            let mut sorted = list.clone();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(sorted.len(), 7, "{list:?}");
        }
    }
    assert_eq!(weekday_name(Language::Es, Weekday::Wednesday), "Miércoles");
    assert_eq!(weekday_short(Language::En, Weekday::Wednesday), "Wed");
}

#[test]
fn a_due_date_is_written_short_for_a_row_in_both_languages() {
    use open_productivity_core::dates::{Date, Time};
    let today = Date::constant(2026, 12, 31);
    let evening = Some(Time::constant(18, 0, 0, 0));
    for (date, time, es, en) in [
        (today, None, "hoy", "today"),
        (today, evening, "hoy · 18:00", "today · 6:00 PM"),
        (Date::constant(2027, 1, 1), None, "mañana", "tomorrow"),
        (
            Date::constant(2027, 1, 8),
            None,
            "vie 2027-01-08",
            "Fri 2027-01-08",
        ),
        (
            Date::constant(2026, 12, 30),
            evening,
            "mié 2026-12-30 · 18:00",
            "Wed 2026-12-30 · 6:00 PM",
        ),
    ] {
        assert_eq!(due_short(Language::Es, date, time, today), es);
        assert_eq!(due_short(Language::En, date, time, today), en);
    }
    assert_eq!(date_long(Language::Es, today), "jueves 2026-12-31");
    assert_eq!(date_long(Language::En, today), "Thursday 2026-12-31");
}

#[test]
fn the_time_is_24_hours_in_spanish_and_12_in_english() {
    use open_productivity_core::dates::Time;
    for (hour, minute, es, en) in [
        (0, 0, "00:00", "12:00 AM"),
        (9, 5, "09:05", "9:05 AM"),
        (12, 0, "12:00", "12:00 PM"),
        (21, 30, "21:30", "9:30 PM"),
    ] {
        let time = Time::constant(hour, minute, 0, 0);
        assert_eq!(time_of_day(Language::Es, time), es);
        assert_eq!(time_of_day(Language::En, time), en);
    }
}

#[test]
fn every_cause_reads_differently_in_each_language() {
    let p = PathBuf::from("/some/folder");
    let causes = [
        Cause::PickerFailed,
        Cause::ExportPathEmpty,
        Cause::ExportPathNotAbsolute("rel".into()),
        Cause::ExportIsFolder(p.clone()),
        Cause::ExportFailed("disk".into()),
        Cause::Exported {
            count: 1,
            path: p.clone(),
        },
        Cause::Exported {
            count: 48,
            path: p.clone(),
        },
        Cause::PathEmpty,
        Cause::PathNoHome,
        Cause::PathNotAbsolute("rel".into()),
        Cause::NotFound(p.clone()),
        Cause::NotEmpty(p.clone()),
        Cause::NotAWorkspace(p.clone()),
        Cause::NewerFormat,
        Cause::InvalidManifest("bad".into()),
        Cause::WorkspaceIo("disk".into()),
        Cause::NewerSchema,
        Cause::UpgradeBackup("disk".into()),
        Cause::DatabaseOpen("sqlite".into()),
        Cause::DatabaseIo("disk".into()),
        Cause::LastWorkspaceFailed {
            path: p.clone(),
            reason: Box::new(Cause::NewerFormat),
        },
        Cause::LastWorkspaceFailed {
            path: p.clone(),
            reason: Box::new(Cause::NotFound(p)),
        },
        Cause::LastWorkspaceNotSaved("denied".into()),
        Cause::SettingNotSaved("denied".into()),
        Cause::FirstWeekdayNotSaved("denied".into()),
        Cause::GroupNotSaved("denied".into()),
        Cause::GroupNameTaken,
        Cause::DeviceUnavailable("denied".into()),
        Cause::DatabaseOtherWorkspace,
        Cause::WorkspaceUnavailable,
        Cause::StaleArrival,
        Cause::InvalidChoice,
        Cause::DamagedCopy,
        Cause::NotInWal,
        Cause::Loaded {
            device: "Laptop".into(),
            when: None,
        },
        Cause::CopyProblem {
            kind: ProblemKind::Damaged,
            file: "data/x.db".into(),
        },
        Cause::CopyProblem {
            kind: ProblemKind::NewerVersion,
            file: "data/x.db".into(),
        },
        Cause::CopyProblem {
            kind: ProblemKind::Unreadable,
            file: "data/x.db".into(),
        },
        Cause::CopyProblem {
            kind: ProblemKind::OtherWorkspace,
            file: "data/x.db".into(),
        },
        Cause::CopyProblems { count: 3 },
        Cause::PublishFailed,
        Cause::Repeats {
            title: "Sacar la basura".into(),
            next: Date::constant(2026, 12, 31),
        },
        Cause::Created {
            title: "Comprar pan".into(),
            place: Some("Hogar › Cocina".into()),
            due: None,
            today: Date::constant(2026, 12, 12),
            recurrence: None,
            first: Weekday::Monday,
        },
        Cause::Completed {
            title: "Comprar pan".into(),
        },
        Cause::Reopened {
            title: "Comprar pan".into(),
        },
        Cause::Deleted {
            title: "Comprar pan".into(),
        },
        Cause::StepDeleted {
            title: "Pagar".into(),
        },
        Cause::Rescheduled {
            count: 3,
            date: Date::constant(2026, 12, 30),
        },
        Cause::Marked {
            title: "Comprar pan".into(),
            urgent: true,
            important: false,
        },
        Cause::Unscheduled {
            title: "Comprar pan".into(),
        },
        Cause::KeepsItsDate {
            title: "Comprar pan".into(),
        },
        Cause::Progressed {
            title: "Comprar pan".into(),
            column: open_productivity_core::Column::Doing,
        },
        Cause::Undone(Undoable::Marked("Comprar pan".into())),
        Cause::Undone(Undoable::Progressed("Comprar pan".into())),
        Cause::Undone(Undoable::Completed("Comprar pan".into())),
        Cause::Undone(Undoable::Reopened("Comprar pan".into())),
        Cause::Undone(Undoable::Deleted("Comprar pan".into())),
        Cause::Undone(Undoable::StepDeleted("Pagar".into())),
        Cause::Undone(Undoable::Rescheduled(1)),
        Cause::Undone(Undoable::Rescheduled(3)),
        Cause::TooLate,
    ];
    for c in &causes {
        let es = cause(Language::Es, c);
        let en = cause(Language::En, c);
        assert!(!es.is_empty() && !en.is_empty(), "{c:?}");
        assert_ne!(es, en, "{c:?}");
    }
    // Details and paths are carried into the text in both languages.
    for l in Language::ALL {
        assert!(cause(l, &Cause::InvalidManifest("bad".into())).contains("bad"));
        assert!(cause(l, &Cause::NotFound("/some/folder".into())).contains("/some/folder"));
        assert!(cause(l, &Cause::SettingNotSaved("denied".into())).contains("denied"));
    }
    assert!(cause(Language::En, &Cause::NotAWorkspace("/x".into())).contains("Create workspace"));
}

#[test]
fn the_last_workspace_path_is_not_repeated_when_the_reason_has_it() {
    let path = PathBuf::from("/gone");
    let named = Cause::LastWorkspaceFailed {
        path: path.clone(),
        reason: Box::new(Cause::NotFound(path.clone())),
    };
    assert_eq!(cause(Language::En, &named).matches("/gone").count(), 1);
    let unnamed = Cause::LastWorkspaceFailed {
        path,
        reason: Box::new(Cause::NewerFormat),
    };
    assert!(cause(Language::En, &unnamed).contains("(/gone)"));
}

#[test]
fn a_rule_is_summarized_naturally_in_both_languages() {
    use open_productivity_core::recurrence::From as Count;
    let rule = |interval, every, from| Recurrence {
        interval,
        every,
        from,
    };
    let due = Count::Due;
    let done = Count::Done;
    let cases = [
        (rule(1, Every::Days, due), "Cada día", "Every day"),
        (rule(3, Every::Days, due), "Cada 3 días", "Every 3 days"),
        (
            rule(
                1,
                Every::Weeks(vec![Weekday::Thursday, Weekday::Monday]),
                due,
            ),
            "Cada semana: lun y jue",
            "Every week: Mon and Thu",
        ),
        (
            rule(
                2,
                Every::Weeks(vec![Weekday::Friday, Weekday::Monday, Weekday::Wednesday]),
                due,
            ),
            "Cada 2 semanas: lun, mié y vie",
            "Every 2 weeks: Mon, Wed and Fri",
        ),
        (
            rule(1, Every::Months { day: 28 }, due),
            "Cada mes, el 28",
            "Every month on the 28th",
        ),
        (
            rule(2, Every::Months { day: 1 }, due),
            "Cada 2 meses, el 1",
            "Every 2 months on the 1st",
        ),
        (
            rule(1, Every::Years { month: 12, day: 28 }, due),
            "Cada año, el 28 dic",
            "Every year on Dec 28",
        ),
        (
            rule(10, Every::Days, done),
            "Cada 10 días, desde que se completa",
            "10 days after it is completed",
        ),
        (
            rule(1, Every::Weeks(vec![]), done),
            "Cada semana, desde que se completa",
            "1 week after it is completed",
        ),
    ];
    for (rule, es, en) in &cases {
        assert_eq!(repeat_summary(Language::Es, rule, Weekday::Monday), *es);
        assert_eq!(repeat_summary(Language::En, rule, Weekday::Monday), *en);
    }
    // The days follow the week of the workspace.
    let week = rule(1, Every::Weeks(vec![Weekday::Monday, Weekday::Sunday]), due);
    assert_eq!(
        repeat_summary(Language::En, &week, Weekday::Sunday),
        "Every week: Sun and Mon"
    );
    assert_eq!(ordinal(22), "22nd");
    assert_eq!(ordinal(13), "13th");
    assert_eq!(ordinal(31), "31st");
}

#[test]
fn the_notice_of_a_task_that_comes_back_cuts_a_long_title() {
    let long = Cause::Repeats {
        title: "x".repeat(200),
        next: Date::constant(2026, 12, 31),
    };
    for l in [Language::Es, Language::En] {
        let said = cause(l, &long);
        assert!(said.chars().count() < 100, "{said}");
        assert!(said.contains('…'), "{said}");
    }
    let short = Cause::Repeats {
        title: "Sacar la basura".into(),
        next: Date::constant(2026, 12, 31),
    };
    assert_eq!(
        cause(Language::Es, &short),
        "Completada: «Sacar la basura». Vuelve el jue 2026-12-31."
    );
    assert_eq!(
        cause(Language::En, &short),
        "Completed: “Sacar la basura”. Comes back on Thu 2026-12-31."
    );
}

#[test]
fn the_widgets_of_home_are_written_in_both_languages() {
    let first = Date::constant(2026, 12, 12);
    for l in Language::ALL {
        for said in [
            pending_title(l),
            pending_none(l),
            see_all(l),
            see_overdue(l),
            overdue_title(l),
            overdue_none(l),
            overdue_since_yesterday(l),
            overdue_week(l),
            overdue_older(l),
        ] {
            assert!(!said.is_empty());
        }
        assert!(pending_next_days(l, 5).contains('5'));
        assert!(overdue_oldest(l, first, false).contains("2026-12-12"));
        assert!(overdue_oldest(l, first, true).len() < overdue_oldest(l, first, false).len());
        // The week starts with today and goes on with the next days of the week.
        let names: Vec<_> = (0..7).map(|i| column_name(l, first, i)).collect();
        assert_eq!(names[0], today(l));
        assert_eq!(names[1], weekday_short(l, Weekday::Sunday));
        assert_eq!(names[6], weekday_short(l, Weekday::Friday));
        let said = pending_chart_said(l, first, &[3, 1, 0, 0, 0, 1, 0]);
        assert!(said.contains(&format!("{} 3", names[0])) && said.ends_with('.'));
        assert!(overdue_chart_said(l, [1, 2, 3]).contains('3'));
    }
    // Only the breaks between the counts are real: the words of each count stay together.
    let rest = pending_rest(Language::Es, 1, 2, 3);
    assert_eq!(rest.matches(' ').count(), 4, "{rest:?}");
    assert!(pending_rest(Language::Es, 1, 2, 1).ends_with("1\u{a0}atrasada"));
    assert_ne!(
        pending_rest(Language::Es, 1, 2, 3),
        pending_rest(Language::En, 1, 2, 3)
    );
}

#[test]
fn the_menu_and_the_options_of_repeating_say_whole_phrases() {
    let (es, en) = (Language::Es, Language::En);
    assert_eq!(
        repeat_option_week(es, Weekday::Tuesday),
        "Cada semana, el martes"
    );
    assert_eq!(
        repeat_option_week(en, Weekday::Tuesday),
        "Every week, on Tuesday"
    );
    assert_eq!(repeat_option_month(es, 29), "Cada mes, el día 29");
    assert_eq!(repeat_option_month(en, 22), "Every month, on the 22nd");
    assert_eq!(
        repeat_option_year(es, 12, 29),
        "Cada año, el 29 de diciembre"
    );
    assert_eq!(repeat_option_year(en, 12, 29), "Every year, on December 29");
    assert_eq!(repeat_other(es), "Otra frecuencia…");
    assert_eq!(repeat_other(en), "Other frequency…");

    let rule = |interval, every, from| Recurrence {
        interval,
        every,
        from,
    };
    let due = recurrence::From::Due;
    let done = recurrence::From::Done;
    let first = Weekday::Monday;
    let day = Some(Date::constant(2026, 12, 29));
    let keep = |l, r: &Recurrence| repeat_keep_explained(l, r, first, day);
    let two = rule(
        2,
        Every::Weeks(vec![Weekday::Thursday, Weekday::Tuesday]),
        due,
    );
    assert_eq!(keep(es, &two), "La siguiente sigue siendo martes o jueves.");
    assert_eq!(keep(en, &two), "The next one is still Tuesday or Thursday.");
    let month = rule(1, Every::Months { day: 29 }, due);
    assert_eq!(keep(es, &month), "La siguiente sigue siendo el día 29.");
    assert_eq!(keep(en, &month), "The next one is still the 29th.");
    let year = rule(1, Every::Years { month: 12, day: 29 }, due);
    assert_eq!(
        keep(es, &year),
        "La siguiente sigue siendo el 29 de diciembre."
    );
    assert_eq!(keep(en, &year), "The next one is still December 29.");
    let days = rule(120, Every::Days, due);
    assert_eq!(
        keep(es, &days),
        "La siguiente se cuenta desde el mar 2026-12-29."
    );
    assert_eq!(
        keep(en, &days),
        "The next one is counted from Tue 2026-12-29."
    );
    assert_eq!(
        repeat_keep_explained(es, &days, first, None),
        "La siguiente se cuenta desde la fecha prevista."
    );

    // Singular with 1, plural with more, and the feminine week.
    let after = |l, n, every| repeat_done_explained(l, &rule(n, every, done));
    assert_eq!(
        after(es, 1, Every::Months { day: 1 }),
        "La siguiente será un mes después de ese día."
    );
    assert_eq!(
        after(es, 1, Every::Weeks(vec![])),
        "La siguiente será una semana después de ese día."
    );
    assert_eq!(
        after(es, 120, Every::Days),
        "La siguiente será 120 días después de ese día."
    );
    assert_eq!(
        after(en, 1, Every::Days),
        "The next one will be a day after that day."
    );
    assert_eq!(
        after(en, 2, Every::Weeks(vec![])),
        "The next one will be 2 weeks after that day."
    );

    assert_eq!(repeat_adjusted(es, 2, 29), "porque febrero no tiene 29");
    assert_eq!(repeat_adjusted(en, 4, 31), "because April has no 31st");
}

#[test]
fn the_empty_lists_speak_in_both_languages_and_count() {
    for l in Language::ALL {
        for step in 0..3 {
            let (name, long, short) = first_step(l, step);
            assert!(!name.is_empty() && !long.is_empty() && !short.is_empty());
            assert!(short.len() < long.len());
        }
        assert!(!first_task_title(l).is_empty() && !first_task_button(l).is_empty());
        assert!(!next_up(l).is_empty() && !done_today_title(l).is_empty());
        for scene in [Scene::How, Scene::Sunset, Scene::Summit, Scene::Nap] {
            assert!(!scene_description(l, scene).is_empty());
        }
    }
    assert_eq!(
        done_today_body(Language::Es, 4, 1),
        "Completaste 4 tareas, y una venía atrasada. Lo demás puede esperar."
    );
    assert_eq!(
        done_today_body(Language::Es, 1, 0),
        "Completaste 1 tarea. Lo demás puede esperar."
    );
    assert_eq!(
        done_today_body(Language::En, 3, 2),
        "You completed 3 tasks, and 2 were overdue. The rest can wait."
    );
    assert_eq!(
        up_to_date_title(Language::Es, Some("Universidad")),
        "Universidad está al día"
    );
    assert_eq!(
        up_to_date_body(Language::Es, 3, true),
        "Completaste sus 3 tareas de hoy. No queda ninguna pendiente."
    );
    assert_eq!(up_to_date_title(Language::En, None), "All caught up");
}
