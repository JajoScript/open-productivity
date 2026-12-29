// SPDX-License-Identifier: GPL-3.0-or-later

//! Creating a task with its group, date, time and repetition in one change.

use super::scenarios::Pc;
use super::*;
use crate::domain::dates::Time;
use crate::domain::quick_add::parse;
use crate::domain::recurrence::{self, Every, Recurrence};
use crate::domain::week::Weekday;
use crate::{Language, TaskChange};

/// A Wednesday.
const TODAY: Date = Date::constant(2027, 3, 10);

fn pc(tmp: &Path) -> Pc {
    Pc::new(tmp, "A", &tmp.join("ws"))
}

fn changes(pc: &Pc) -> i64 {
    let state = pc.db.state().unwrap();
    state.counters.get(&pc.device.id).copied().unwrap_or(0)
}

fn weekly(days: &[Weekday]) -> Recurrence {
    Recurrence {
        interval: 1,
        every: Every::Weeks(days.to_vec()),
        from: recurrence::From::Due,
    }
}

fn stored(pc: &Pc) -> (i64, i64, Vec<Task>) {
    let count = |table: &str| -> i64 {
        pc.db
            .conn
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    };
    (count("task"), changes(pc), pc.db.tasks().unwrap())
}

#[test]
fn everything_is_created_in_one_change_and_reads_back() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let group = a.db.add_group("Cocina", None).unwrap();
    let before = changes(&a);
    let due = Due {
        date: Date::constant(2027, 3, 11),
        time: Some(Time::constant(18, 0, 0, 0)),
    };
    let rule = weekly(&[Weekday::Thursday]);
    let task =
        a.db.create_task(
            "  Comprar pan ",
            Some(group.id),
            Some(due),
            Some(rule.clone()),
            TODAY,
        )
        .unwrap();
    assert_eq!(changes(&a), before + 1);
    assert_eq!(task.title, "Comprar pan");
    assert_eq!(task.group, Some(group.id));
    assert_eq!(task.due, Some(due));
    assert_eq!(task.recurrence, Some(rule));
    assert_eq!(a.db.tasks().unwrap(), vec![task]);
}

#[test]
fn a_repetition_without_a_date_gets_the_first_one() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let rule = weekly(&[Weekday::Monday]);
    let task =
        a.db.create_task("x", None, None, Some(rule.clone()), TODAY)
            .unwrap();
    assert_eq!(
        task.due,
        Some(Due {
            date: Date::constant(2027, 3, 15),
            time: None
        })
    );
    assert_eq!(a.db.tasks().unwrap(), vec![task]);
    assert_eq!(changes(&a), 1);

    // Without a rule, the date and time are the ones given, and nothing else.
    let plain = a.db.create_task("y", None, None, None, TODAY).unwrap();
    assert_eq!((plain.due, plain.recurrence), (None, None));
}

#[test]
fn a_line_creates_the_task_with_all_it_says() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let group = a.db.add_group("Cocina", None).unwrap();
    let groups = a.db.groups().unwrap();
    let line = "Comprar pan cada 2 semanas a las 9:30 #cocina";
    let q = parse(line, &[], TODAY, Language::Es, &groups);
    let before = changes(&a);
    let task =
        a.db.create_task(
            &q.title,
            q.group.as_ref().map(|g| g.value),
            q.due(TODAY),
            q.recurrence.map(|r| r.value),
            TODAY,
        )
        .unwrap();
    assert_eq!(changes(&a), before + 1);
    assert_eq!(task.group, Some(group.id));
    assert_eq!(task.due.unwrap().date, TODAY);
    assert_eq!(task.due.unwrap().time, Some(Time::constant(9, 30, 0, 0)));
    assert_eq!(task.recurrence.unwrap().interval, 2);
    assert_eq!(a.db.tasks().unwrap().len(), 1);
}

#[test]
fn nothing_is_saved_when_it_fails() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let other = pc(&tmp.path().join("other")).db.add_group("Z", None);
    let missing = match other {
        Ok(group) => group.id,
        Err(e) => panic!("{e}"),
    };
    a.db.add_task("existing").unwrap();
    let before = stored(&a);
    let rule = weekly(&[Weekday::Monday]);

    assert!(matches!(
        a.db.create_task("x", Some(missing), None, Some(rule.clone()), TODAY),
        Err(TaskError::NotFound)
    ));
    for invalid in [
        Recurrence {
            interval: 0,
            ..rule.clone()
        },
        Recurrence {
            interval: 1000,
            ..rule.clone()
        },
        weekly(&[]),
        weekly(&[Weekday::Monday, Weekday::Monday]),
        Recurrence {
            every: Every::Months { day: 32 },
            ..rule.clone()
        },
    ] {
        assert!(matches!(
            a.db.create_task("x", None, None, Some(invalid), TODAY),
            Err(TaskError::InvalidRecurrence)
        ));
    }
    for title in ["", "  \t "] {
        assert!(matches!(
            a.db.create_task(title, None, None, Some(rule.clone()), TODAY),
            Err(TaskError::EmptyTitle)
        ));
    }
    assert_eq!(stored(&a), before);
}

#[test]
fn add_task_in_is_still_one_change_with_its_date() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let due = Due {
        date: Date::constant(2027, 4, 1),
        time: Some(Time::constant(7, 5, 0, 0)),
    };
    let task = a.db.add_task_in("x", None, Some(due)).unwrap();
    assert_eq!((task.due, changes(&a)), (Some(due), 1));
    let moved = a.db.update_task(&task.id, TaskChange::Due(None)).unwrap();
    assert_eq!(moved.due, None);
}
