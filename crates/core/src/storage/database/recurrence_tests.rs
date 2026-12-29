// SPDX-License-Identifier: GPL-3.0-or-later

//! Repetition: setting it, completing and reopening a task that repeats, a rule that cannot be
//! read, the migration from the schema before it, and what travels to another computer.

use std::fs;

use jiff::tz::{self, TimeZone};
use rusqlite::types::Value;

use super::scenarios::{Pc, synced_pair, versions};
use super::tests::{at, device, now};
use super::*;
use crate::domain::dates::Time;
use crate::domain::recurrence::{self, Every, Recurrence};
use crate::domain::week::Weekday;
use crate::storage::task::{Due, TaskChange};

fn pc(tmp: &Path) -> Pc {
    Pc::new(tmp, "A", &tmp.join("ws"))
}

fn changes(pc: &Pc) -> i64 {
    let state = pc.db.state().unwrap();
    state.counters.get(&pc.device.id).copied().unwrap_or(0)
}

fn day(year: i16, month: i8, day: i8) -> Date {
    Date::constant(year, month, day)
}

fn due(date: Date) -> Option<Due> {
    Some(Due { date, time: None })
}

fn weekly(days: &[Weekday]) -> Recurrence {
    Recurrence {
        interval: 1,
        every: Every::Weeks(days.to_vec()),
        from: recurrence::From::Due,
    }
}

fn daily(interval: u16, from: recurrence::From) -> Recurrence {
    Recurrence {
        interval,
        every: Every::Days,
        from,
    }
}

/// The date of `now()`, a Wednesday.
const TODAY: Date = Date::constant(2027, 3, 10);

fn get(pc: &Pc, id: TaskId) -> Task {
    pc.db
        .tasks()
        .unwrap()
        .into_iter()
        .find(|t| t.id == id)
        .unwrap()
}

fn titles(pc: &Pc) -> Vec<String> {
    pc.db
        .tasks()
        .unwrap()
        .into_iter()
        .map(|t| t.title)
        .collect()
}

/// A text column of a task, as it is stored.
fn column(pc: &Pc, id: TaskId, name: &str) -> Option<String> {
    pc.db
        .conn
        .query_row(
            &format!("SELECT {name} FROM task WHERE id = ?1"),
            [id.to_string()],
            |r| r.get(0),
        )
        .unwrap()
}

fn deleted(pc: &Pc, id: TaskId) -> bool {
    column_i64(pc, id, "deleted_at").is_some()
}

fn column_i64(pc: &Pc, id: TaskId, name: &str) -> Option<i64> {
    pc.db
        .conn
        .query_row(
            &format!("SELECT {name} FROM task WHERE id = ?1"),
            [id.to_string()],
            |r| r.get(0),
        )
        .unwrap()
}

/// The ids of the tasks of a group (or the inbox) in manual order, completed ones included.
fn order(pc: &Pc, group: Option<GroupId>) -> Vec<TaskId> {
    task::in_group(&pc.db.conn, group)
        .unwrap()
        .into_iter()
        .map(|placed| placed.id)
        .collect()
}

fn add(pc: &mut Pc, title: &str) -> TaskId {
    pc.db.add_task(title).unwrap().id
}

/// A task due on `date` that repeats with `rule`.
fn repeating(pc: &mut Pc, title: &str, date: Date, rule: &Recurrence) -> TaskId {
    let id = pc.db.add_task_in(title, None, due(date)).unwrap().id;
    pc.db
        .set_task_recurrence(&id, Some(rule.clone()), TODAY)
        .unwrap();
    id
}

fn complete(pc: &mut Pc, id: TaskId) -> Option<Task> {
    pc.db.set_task_completed(&id, true, &now()).unwrap().0
}

fn reopen(pc: &mut Pc, id: TaskId) {
    assert!(
        pc.db
            .set_task_completed(&id, false, &now())
            .unwrap()
            .0
            .is_none()
    );
}

#[test]
fn repeating_a_task_without_a_date_gives_it_the_first_one_in_the_same_change() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let task = add(&mut a, "one");
    assert_eq!(changes(&a), 1);

    let rule = weekly(&[Weekday::Monday, Weekday::Thursday]);
    let saved =
        a.db.set_task_recurrence(&task, Some(rule.clone()), TODAY)
            .unwrap();
    assert_eq!(saved.due, due(day(2027, 3, 11)));
    assert_eq!(saved.recurrence, Some(rule.clone()));
    assert_eq!(get(&a, task), saved);
    assert_eq!(changes(&a), 2);
    assert_eq!(
        column(&a, task, "repeat_rule").as_deref(),
        Some("FREQ=WEEKLY;INTERVAL=1;BYDAY=MO,TH")
    );
    assert_eq!(column(&a, task, "repeat_from").as_deref(), Some("due"));
    assert_eq!(column(&a, task, "next_id"), None);

    // The same rule is not a change.
    let state = a.db.state().unwrap();
    assert_eq!(
        a.db.set_task_recurrence(&task, Some(rule), TODAY).unwrap(),
        saved
    );
    assert_eq!(a.db.state().unwrap(), state);
}

#[test]
fn repeating_a_task_with_a_date_does_not_move_it() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let task =
        a.db.add_task_in(
            "one",
            None,
            Some(Due {
                date: day(2027, 5, 5),
                time: Some(Time::constant(9, 30, 0, 0)),
            }),
        )
        .unwrap()
        .id;
    let before = changes(&a);
    let rule = daily(3, recurrence::From::Done);
    let saved =
        a.db.set_task_recurrence(&task, Some(rule.clone()), TODAY)
            .unwrap();
    assert_eq!(saved.due.unwrap().date, day(2027, 5, 5));
    assert_eq!(saved.due.unwrap().time, Some(Time::constant(9, 30, 0, 0)));
    assert_eq!(saved.recurrence, Some(rule));
    assert_eq!(changes(&a), before + 1);
    assert_eq!(column(&a, task, "repeat_from").as_deref(), Some("done"));
}

#[test]
fn from_the_completion_a_task_without_a_date_starts_today() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let task = add(&mut a, "one");
    let saved =
        a.db.set_task_recurrence(&task, Some(daily(7, recurrence::From::Done)), TODAY)
            .unwrap();
    assert_eq!(saved.due, due(TODAY));
}

#[test]
fn stopping_the_repetition_leaves_the_date_and_stopping_twice_is_not_a_change() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let task = repeating(
        &mut a,
        "one",
        day(2027, 3, 12),
        &daily(1, recurrence::From::Due),
    );
    let before = changes(&a);

    let saved = a.db.set_task_recurrence(&task, None, TODAY).unwrap();
    assert_eq!(saved.recurrence, None);
    assert_eq!(saved.due, due(day(2027, 3, 12)));
    assert_eq!(get(&a, task), saved);
    assert_eq!(changes(&a), before + 1);
    assert_eq!(column(&a, task, "repeat_rule"), None);
    assert_eq!(column(&a, task, "repeat_from"), None);

    let state = a.db.state().unwrap();
    a.db.set_task_recurrence(&task, None, TODAY).unwrap();
    assert_eq!(a.db.state().unwrap(), state);
}

#[test]
fn a_rule_that_could_not_be_read_back_is_refused_and_so_is_a_missing_task() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let task = add(&mut a, "one");
    let step = a.db.add_subtask(&task, "step").unwrap().id;
    let state = a.db.state().unwrap();
    for rule in [
        daily(0, recurrence::From::Due),
        daily(1000, recurrence::From::Due),
        weekly(&[]),
        weekly(&[Weekday::Monday, Weekday::Monday]),
        Recurrence {
            interval: 1,
            every: Every::Weeks(vec![Weekday::Monday]),
            from: recurrence::From::Done,
        },
        Recurrence {
            interval: 1,
            every: Every::Months { day: 32 },
            from: recurrence::From::Due,
        },
        Recurrence {
            interval: 1,
            every: Every::Years { month: 2, day: 30 },
            from: recurrence::From::Due,
        },
    ] {
        assert!(matches!(
            a.db.set_task_recurrence(&task, Some(rule), TODAY),
            Err(TaskError::InvalidRecurrence)
        ));
    }
    let rule = Some(daily(1, recurrence::From::Due));
    assert!(matches!(
        a.db.set_task_recurrence(&TaskId(Uuid::now_v7()), rule.clone(), TODAY),
        Err(TaskError::NotFound)
    ));
    assert!(matches!(
        a.db.set_task_recurrence(&step, rule, TODAY),
        Err(TaskError::NotFound)
    ));
    assert_eq!(a.db.state().unwrap(), state);
    assert_eq!(get(&a, task).due, None);
}

#[test]
fn another_date_and_rescheduling_keep_the_rule_and_removing_the_date_removes_it() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let rule = weekly(&[Weekday::Friday]);
    let task = repeating(&mut a, "one", day(2027, 3, 12), &rule);

    let moved =
        a.db.update_task(
            &task,
            TaskChange::Due(Some(Due {
                date: day(2027, 3, 20),
                time: Some(Time::constant(8, 0, 0, 0)),
            })),
        )
        .unwrap();
    assert_eq!(moved.recurrence, Some(rule.clone()));
    assert_eq!(get(&a, task).recurrence, Some(rule.clone()));

    let (rescheduled, _) = a.db.reschedule(&[task], TODAY).unwrap();
    assert_eq!(rescheduled[0].due.unwrap().date, TODAY);
    assert_eq!(get(&a, task).recurrence, Some(rule));

    let before = changes(&a);
    let cleared = a.db.update_task(&task, TaskChange::Due(None)).unwrap();
    assert_eq!((cleared.due, cleared.recurrence), (None, None));
    assert_eq!(changes(&a), before + 1);
    assert_eq!(column(&a, task, "repeat_rule"), None);
    assert_eq!(column(&a, task, "repeat_from"), None);
    assert_eq!(get(&a, task).recurrence, None);

    // Taking away a date that is not there is not a change.
    let state = a.db.state().unwrap();
    a.db.update_task(&task, TaskChange::Due(None)).unwrap();
    assert_eq!(a.db.state().unwrap(), state);
}

#[test]
fn completing_creates_the_next_one_with_everything_in_a_single_change() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let group = a.db.add_group("Home", None).unwrap().id;
    let rule = weekly(&[Weekday::Wednesday]);
    let time = Some(Time::constant(9, 30, 0, 0));
    let task =
        a.db.add_task_in("water", Some(group), Some(Due { date: TODAY, time }))
            .unwrap()
            .id;
    a.db.update_task(&task, TaskChange::Note("the plants".into()))
        .unwrap();
    a.db.update_task(&task, TaskChange::Urgent(true)).unwrap();
    a.db.update_task(&task, TaskChange::Important(true))
        .unwrap();
    a.db.set_task_recurrence(&task, Some(rule.clone()), TODAY)
        .unwrap();
    let first = a.db.add_subtask(&task, "first").unwrap().id;
    let gone = a.db.add_subtask(&task, "gone").unwrap().id;
    a.db.add_subtask(&task, "third").unwrap();
    a.db.set_subtask_completed(&first, true).unwrap();
    a.db.delete_subtask(&gone).unwrap();

    let before = changes(&a);
    let next = complete(&mut a, task).unwrap();
    assert_eq!(changes(&a), before + 1);

    assert_ne!(next.id, task);
    assert_eq!(next.title, "water");
    assert_eq!(next.note, "the plants");
    assert_eq!(next.group, Some(group));
    assert!(next.urgent && next.important);
    assert_eq!(
        next.due,
        Some(Due {
            date: day(2027, 3, 17),
            time
        })
    );
    assert_eq!(next.recurrence, Some(rule.clone()));
    assert_eq!(next.completed_at, None);
    let steps: Vec<(&str, bool)> = next
        .subtasks
        .iter()
        .map(|s| (s.title.as_str(), s.completed_at.is_some()))
        .collect();
    assert_eq!(steps, [("first", false), ("third", false)]);
    assert_eq!(get(&a, next.id), next);

    let done = get(&a, task);
    assert_eq!(done.completed_at, Some(now().timestamp().as_millisecond()));
    assert_eq!(done.recurrence, Some(rule));
    assert_eq!(done.due, Some(Due { date: TODAY, time }));
    // What it had stays as it was, steps included.
    assert_eq!(done.subtasks.len(), 2);
    assert!(done.subtasks[0].completed_at.is_some());
    assert_eq!(column(&a, task, "next_id"), Some(next.id.to_string()));
    assert_eq!(column(&a, next.id, "next_id"), None);
    assert_eq!(a.db.tasks().unwrap().len(), 2);
}

#[test]
fn completing_twice_never_creates_two_nexts() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let task = repeating(&mut a, "one", TODAY, &daily(1, recurrence::From::Due));
    let next = complete(&mut a, task).unwrap();
    let (tasks, state) = (a.db.tasks().unwrap(), a.db.state().unwrap());

    assert!(
        a.db.set_task_completed(&task, true, &now())
            .unwrap()
            .0
            .is_none()
    );
    assert!(
        a.db.set_task_completed(&task, true, &at("2027-03-15T08:00"))
            .unwrap()
            .0
            .is_none()
    );
    assert_eq!(a.db.tasks().unwrap(), tasks);
    assert_eq!(a.db.state().unwrap(), state);
    assert_eq!(column(&a, task, "next_id"), Some(next.id.to_string()));

    // Reopening a task that is not completed is not a change either.
    assert!(
        a.db.set_task_completed(&next.id, false, &now())
            .unwrap()
            .0
            .is_none()
    );
    assert_eq!(a.db.state().unwrap(), state);
}

#[test]
fn the_next_date_comes_after_today_and_after_the_date_it_was_due() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let rule = weekly(&[Weekday::Wednesday]);

    // Three weeks late: one, not three.
    let late = repeating(&mut a, "late", day(2027, 2, 17), &rule);
    let next = complete(&mut a, late).unwrap();
    assert_eq!(next.due, due(day(2027, 3, 17)));
    assert_eq!(titles(&a).iter().filter(|t| *t == "late").count(), 2);

    // Early: it does not repeat the same date.
    let early = repeating(&mut a, "early", day(2027, 3, 24), &rule);
    assert_eq!(complete(&mut a, early).unwrap().due, due(day(2027, 3, 31)));

    // From the day it is completed, whatever the date it was due.
    let done = daily(3, recurrence::From::Done);
    let task = repeating(&mut a, "done", day(2027, 3, 1), &done);
    assert_eq!(complete(&mut a, task).unwrap().due, due(day(2027, 3, 13)));
    let task = repeating(&mut a, "ahead", day(2027, 4, 1), &done);
    assert_eq!(complete(&mut a, task).unwrap().due, due(day(2027, 3, 13)));
}

#[test]
fn a_task_with_nothing_after_it_is_just_completed() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let task = repeating(&mut a, "last", Date::MAX, &daily(1, recurrence::From::Due));
    let before = changes(&a);
    assert!(complete(&mut a, task).is_none());
    assert_eq!(changes(&a), before + 1);
    assert!(get(&a, task).completed_at.is_some());
    assert_eq!(column(&a, task, "next_id"), None);
    assert_eq!(a.db.tasks().unwrap().len(), 1);
}

#[test]
fn the_next_one_takes_the_place_of_the_completed_one_among_the_manual_order() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let group = a.db.add_group("Home", None).unwrap().id;
    let other = add(&mut a, "other group");
    let ids: Vec<TaskId> = ["a", "b", "c", "d", "e"]
        .iter()
        .map(|t| a.db.add_task_in(t, Some(group), None).unwrap().id)
        .collect();
    let rule = daily(1, recurrence::From::Due);
    a.db.update_task(
        &ids[2],
        TaskChange::Due(Some(Due {
            date: TODAY,
            time: None,
        })),
    )
    .unwrap();
    a.db.set_task_recurrence(&ids[2], Some(rule), TODAY)
        .unwrap();
    // A completed one in between, and another after.
    complete(&mut a, ids[1]);
    complete(&mut a, ids[3]);
    assert_eq!(order(&a, Some(group)), ids);

    let next = complete(&mut a, ids[2]).unwrap().id;
    assert_eq!(
        order(&a, Some(group)),
        [ids[0], ids[1], next, ids[2], ids[3], ids[4]]
    );
    // The pending ones, as they are shown, keep their order and the next is where it was.
    let pending: Vec<TaskId> = task::in_group(&a.db.conn, Some(group))
        .unwrap()
        .into_iter()
        .filter(|p| p.pending)
        .map(|p| p.id)
        .collect();
    assert_eq!(pending, [ids[0], next, ids[4]]);
    let positions: Vec<i64> =
        a.db.tasks()
            .unwrap()
            .iter()
            .filter(|t| t.group == Some(group))
            .map(|t| t.position)
            .collect();
    assert_eq!(positions.iter().copied().max(), Some(5));
    assert_eq!(order(&a, None), [other]);

    // At the start and at the end.
    let first = repeating(&mut a, "first", TODAY, &daily(1, recurrence::From::Due));
    a.db.move_task(&first, Some(group), Some(0)).unwrap();
    let next = complete(&mut a, first).unwrap().id;
    assert_eq!(order(&a, Some(group))[..2], [next, first]);
}

#[test]
fn reopening_removes_the_next_one_with_its_steps_when_it_was_not_touched() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let rule = weekly(&[Weekday::Wednesday]);
    let task = repeating(&mut a, "one", TODAY, &rule);
    a.db.add_subtask(&task, "step").unwrap();
    let next = complete(&mut a, task).unwrap();
    let step = next.subtasks[0].id;

    let before = changes(&a);
    reopen(&mut a, task);
    assert_eq!(changes(&a), before + 1);

    let back = get(&a, task);
    assert_eq!(back.completed_at, None);
    assert_eq!(back.recurrence, Some(rule));
    assert_eq!(back.due, due(TODAY));
    assert_eq!(column(&a, task, "next_id"), None);
    assert!(deleted(&a, next.id) && deleted(&a, step));
    assert_eq!(a.db.tasks().unwrap(), [back]);

    // Completing again makes a new one, the only one.
    let again = complete(&mut a, task).unwrap();
    assert_ne!(again.id, next.id);
    assert_eq!(a.db.tasks().unwrap().len(), 2);
}

#[test]
fn only_changing_the_place_of_the_next_one_does_not_touch_it() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    add(&mut a, "x");
    let task = repeating(&mut a, "one", TODAY, &daily(1, recurrence::From::Due));
    add(&mut a, "y");
    let next = complete(&mut a, task).unwrap().id;
    a.db.move_task(&next, None, Some(0)).unwrap();
    let z = add(&mut a, "z");
    a.db.move_task(&z, None, Some(0)).unwrap();
    a.db.move_task(&next, None, None).unwrap();

    reopen(&mut a, task);
    assert!(deleted(&a, next));
    assert_eq!(column(&a, task, "next_id"), None);
    assert!(get(&a, task).recurrence.is_some());
}

/// A task that repeats with a note, two steps, a time and a time in a group, completed.
struct Completed {
    pc: Pc,
    task: TaskId,
    next: Task,
    group: GroupId,
    _tmp: tempfile::TempDir,
}

fn completed() -> Completed {
    let tmp = tempfile::tempdir().unwrap();
    let mut pc = pc(tmp.path());
    let group = pc.db.add_group("Home", None).unwrap().id;
    let time = Some(Time::constant(9, 0, 0, 0));
    let task = pc
        .db
        .add_task_in("one", None, Some(Due { date: TODAY, time }))
        .unwrap()
        .id;
    pc.db
        .update_task(&task, TaskChange::Note("note".into()))
        .unwrap();
    pc.db
        .set_task_recurrence(&task, Some(weekly(&[Weekday::Wednesday])), TODAY)
        .unwrap();
    pc.db.add_subtask(&task, "first").unwrap();
    pc.db.add_subtask(&task, "second").unwrap();
    let next = complete(&mut pc, task).unwrap();
    Completed {
        pc,
        task,
        next,
        group,
        _tmp: tmp,
    }
}

#[test]
fn a_next_one_that_was_touched_stays_and_the_reopened_one_stops_repeating() {
    type Touch = fn(&mut Completed);
    let cases: [(&str, Touch); 17] = [
        ("title", |c| {
            c.pc.db
                .update_task(&c.next.id, TaskChange::Title("other".into()))
                .unwrap();
        }),
        ("note", |c| {
            c.pc.db
                .update_task(&c.next.id, TaskChange::Note("other".into()))
                .unwrap();
        }),
        ("urgent", |c| {
            c.pc.db
                .update_task(&c.next.id, TaskChange::Urgent(true))
                .unwrap();
        }),
        ("important", |c| {
            c.pc.db
                .update_task(&c.next.id, TaskChange::Important(true))
                .unwrap();
        }),
        ("date", |c| {
            let time = c.next.due.unwrap().time;
            let due = Due {
                date: day(2027, 3, 18),
                time,
            };
            c.pc.db
                .update_task(&c.next.id, TaskChange::Due(Some(due)))
                .unwrap();
        }),
        ("time", |c| {
            let date = c.next.due.unwrap().date;
            let due = Due {
                date,
                time: Some(Time::constant(10, 0, 0, 0)),
            };
            c.pc.db
                .update_task(&c.next.id, TaskChange::Due(Some(due)))
                .unwrap();
        }),
        ("group", |c| {
            c.pc.db.move_task(&c.next.id, Some(c.group), None).unwrap();
        }),
        ("rule", |c| {
            let rule = daily(2, recurrence::From::Due);
            c.pc.db
                .set_task_recurrence(&c.next.id, Some(rule), TODAY)
                .unwrap();
        }),
        ("rule removed", |c| {
            c.pc.db
                .set_task_recurrence(&c.next.id, None, TODAY)
                .unwrap();
        }),
        ("step added", |c| {
            c.pc.db.add_subtask(&c.next.id, "third").unwrap();
        }),
        ("step renamed", |c| {
            c.pc.db
                .rename_subtask(&c.next.subtasks[0].id, "renamed")
                .unwrap();
        }),
        ("step completed", |c| {
            c.pc.db
                .set_subtask_completed(&c.next.subtasks[1].id, true)
                .unwrap();
        }),
        ("step deleted", |c| {
            c.pc.db.delete_subtask(&c.next.subtasks[0].id).unwrap();
        }),
        ("steps reordered", |c| {
            c.pc.db.move_subtask(&c.next.subtasks[1].id, 0).unwrap();
        }),
        ("completed", |c| {
            complete(&mut c.pc, c.next.id);
        }),
        ("deleted", |c| {
            c.pc.db.delete_task(&c.next.id).unwrap();
        }),
        ("date removed", |c| {
            c.pc.db
                .update_task(&c.next.id, TaskChange::Due(None))
                .unwrap();
        }),
    ];
    for (name, touch) in cases {
        let mut c = completed();
        touch(&mut c);
        let before = changes(&c.pc);
        let was_deleted = deleted(&c.pc, c.next.id);
        reopen(&mut c.pc, c.task);

        assert_eq!(changes(&c.pc), before + 1, "{name}");
        let back = get(&c.pc, c.task);
        assert_eq!(back.completed_at, None, "{name}");
        assert_eq!(back.recurrence, None, "{name}");
        assert_eq!(back.due.unwrap().date, TODAY, "{name}");
        assert_eq!(column(&c.pc, c.task, "repeat_rule"), None, "{name}");
        assert_eq!(column(&c.pc, c.task, "repeat_from"), None, "{name}");
        assert_eq!(column(&c.pc, c.task, "next_id"), None, "{name}");
        // Nothing was done to the next one, which is deleted only if the person deleted it.
        assert_eq!(deleted(&c.pc, c.next.id), was_deleted, "{name}");
        assert_eq!(was_deleted, name == "deleted", "{name}");
        // Completing it again does not make another one.
        let count = c.pc.db.tasks().unwrap().len();
        assert!(complete(&mut c.pc, c.task).is_none(), "{name}");
        assert_eq!(c.pc.db.tasks().unwrap().len(), count, "{name}");
    }
}

#[test]
fn the_next_one_is_compared_with_what_completing_the_task_makes_now() {
    // The completed one was edited after, so the next one is no longer what it would make.
    let mut c = completed();
    c.pc.db
        .update_task(&c.task, TaskChange::Title("edited".into()))
        .unwrap();
    reopen(&mut c.pc, c.task);
    assert!(!deleted(&c.pc, c.next.id));
    assert_eq!(get(&c.pc, c.task).recurrence, None);

    // Its rule was taken away: there is no way to say the next one is what it made.
    let mut c = completed();
    c.pc.db.set_task_recurrence(&c.task, None, TODAY).unwrap();
    reopen(&mut c.pc, c.task);
    assert!(!deleted(&c.pc, c.next.id));
    assert_eq!(column(&c.pc, c.task, "next_id"), None);
}

#[test]
fn a_reopened_one_that_stopped_repeating_can_still_be_completed_and_reopened() {
    let mut c = completed();
    c.pc.db
        .update_task(&c.next.id, TaskChange::Title("other".into()))
        .unwrap();
    reopen(&mut c.pc, c.task);
    let count = c.pc.db.tasks().unwrap().len();
    let before = changes(&c.pc);
    assert!(complete(&mut c.pc, c.task).is_none());
    reopen(&mut c.pc, c.task);
    assert_eq!(changes(&c.pc), before + 2);
    assert_eq!(c.pc.db.tasks().unwrap().len(), count);
}

fn local(text: &str, offset: i8) -> jiff::ZonedDateTime {
    let moment: jiff::civil::DateTime = text.parse().unwrap();
    moment
        .to_zoned_datetime(TimeZone::fixed(tz::offset(offset)))
        .unwrap()
}

#[test]
fn the_day_is_the_local_one_when_completing_and_when_checking_the_next_one() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let task = repeating(&mut a, "one", TODAY, &daily(1, recurrence::From::Done));
    // 23:30 on the 10th at UTC-5 is already the 11th in UTC.
    let late = local("2027-03-10T23:30:00", -5);
    let next =
        a.db.set_task_completed(&task, true, &late)
            .unwrap()
            .0
            .unwrap();
    assert_eq!(next.due, due(day(2027, 3, 11)));

    // Seen from the other side of the world, the 11th: it would have made the 12th.
    let east = local("2027-03-11T18:00:00", 14);
    a.db.set_task_completed(&task, false, &east).unwrap();
    assert!(!deleted(&a, next.id));
    assert_eq!(get(&a, task).recurrence, None);

    let other = repeating(&mut a, "two", TODAY, &daily(1, recurrence::From::Done));
    let next =
        a.db.set_task_completed(&other, true, &late)
            .unwrap()
            .0
            .unwrap();
    a.db.set_task_completed(&other, false, &late).unwrap();
    assert!(deleted(&a, next.id));
}

/// Stores a rule as it could have been written by something else.
fn write_rule(pc: &Pc, id: TaskId, rule: Option<&str>, from: Option<&str>) {
    pc.db
        .conn
        .execute(
            "UPDATE task SET repeat_rule = ?2, repeat_from = ?3 WHERE id = ?1",
            params![id.to_string(), rule, from],
        )
        .unwrap();
}

#[test]
fn an_unreadable_rule_does_not_stop_the_task_from_being_read_edited_or_completed() {
    let cases: [(Option<&str>, Option<&str>); 6] = [
        (Some("FREQ=HOURLY;INTERVAL=1"), Some("due")),
        (Some("FREQ=DAILY;INTERVAL=1;COUNT=2"), Some("due")),
        (Some("FREQ=WEEKLY;INTERVAL=1"), Some("due")),
        (Some("FREQ=DAILY;INTERVAL=1"), None),
        (Some("FREQ=DAILY;INTERVAL=1"), Some("never")),
        (Some("not a rule"), Some("done")),
    ];
    for (rule, from) in cases {
        let tmp = tempfile::tempdir().unwrap();
        let mut a = pc(tmp.path());
        add(&mut a, "other");
        let time = Some(Time::constant(7, 0, 0, 0));
        let task =
            a.db.add_task_in(
                "one",
                None,
                Some(Due {
                    date: day(2027, 3, 12),
                    time,
                }),
            )
            .unwrap()
            .id;
        a.db.add_subtask(&task, "step").unwrap();
        write_rule(&a, task, rule, from);
        let saved = |a: &Pc| {
            (
                column(a, task, "repeat_rule"),
                column(a, task, "repeat_from"),
            )
        };
        let stored = saved(&a);

        let read = get(&a, task);
        assert_eq!(read.recurrence, None, "{rule:?} {from:?}");
        assert_eq!(read.title, "one");
        assert_eq!(
            read.due,
            Some(Due {
                date: day(2027, 3, 12),
                time
            })
        );
        assert_eq!(read.subtasks.len(), 1);
        assert_eq!(a.db.tasks().unwrap().len(), 2);

        a.db.update_task(&task, TaskChange::Title("edited".into()))
            .unwrap();
        a.db.update_task(&task, TaskChange::Note("note".into()))
            .unwrap();
        a.db.update_task(&task, TaskChange::Urgent(true)).unwrap();
        a.db.reschedule(&[task], day(2027, 4, 1)).unwrap();
        a.db.move_task(&task, None, Some(0)).unwrap();
        a.db.add_subtask(&task, "another").unwrap();
        assert_eq!(saved(&a), stored, "{rule:?} {from:?}");
        // Not repeating, and saying so, is nothing to save.
        let state = a.db.state().unwrap();
        a.db.set_task_recurrence(&task, None, TODAY).unwrap();
        assert_eq!(a.db.state().unwrap(), state);

        assert!(complete(&mut a, task).is_none());
        assert_eq!(a.db.tasks().unwrap().len(), 2);
        assert_eq!(saved(&a), stored, "{rule:?} {from:?}");
        assert_eq!(column(&a, task, "next_id"), None);
        reopen(&mut a, task);
        assert_eq!(saved(&a), stored, "{rule:?} {from:?}");
        assert_eq!(get(&a, task).title, "edited");

        // Taking the date away leaves a rule that cannot be read as it is.
        a.db.update_task(&task, TaskChange::Due(None)).unwrap();
        assert_eq!(saved(&a), stored, "{rule:?} {from:?}");
        a.db.update_task(
            &task,
            TaskChange::Due(Some(Due {
                date: day(2027, 3, 12),
                time,
            })),
        )
        .unwrap();
        // Choosing a rule replaces it, and taking the date away removes it.
        a.db.set_task_recurrence(&task, Some(daily(1, recurrence::From::Due)), TODAY)
            .unwrap();
        assert_eq!(
            column(&a, task, "repeat_rule").as_deref(),
            Some("FREQ=DAILY;INTERVAL=1")
        );
        // A rule that can be read goes with the date.
        a.db.update_task(&task, TaskChange::Due(None)).unwrap();
        assert_eq!(saved(&a), (None, None));
        a.db.update_task(
            &task,
            TaskChange::Due(Some(Due {
                date: day(2027, 3, 12),
                time,
            })),
        )
        .unwrap();
        write_rule(&a, task, rule, from);
        a.db.update_task(&task, TaskChange::Due(None)).unwrap();
        assert_eq!(saved(&a), stored, "{rule:?} {from:?}");
    }
}

#[test]
fn the_rule_and_the_series_travel_to_another_computer() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());
    let rule = weekly(&[Weekday::Monday, Weekday::Sunday]);
    let task = repeating(&mut a, "one", TODAY, &rule);
    a.db.add_subtask(&task, "step").unwrap();
    let next = complete(&mut a, task).unwrap();
    a.publish();

    b.sync_from();
    assert_eq!(b.db.tasks().unwrap(), a.db.tasks().unwrap());
    assert_eq!(get(&b, next.id).recurrence, Some(rule));
    for id in [task, next.id] {
        for name in ["repeat_rule", "repeat_from", "next_id"] {
            assert_eq!(column(&b, id, name), column(&a, id, name), "{name}");
        }
    }

    // The other computer can reopen it: the next one is still as it was made.
    reopen(&mut b, task);
    assert!(deleted(&b, next.id));
    b.publish();
    a.sync_from();
    assert_eq!(a.db.tasks().unwrap(), b.db.tasks().unwrap());
    assert!(get(&a, task).recurrence.is_some());
}

const SCHEMA_6_COLUMNS: &str = "id, title, created_at, updated_at, completed_at, deleted_at, \
     note, due_date, due_time, urgent, important, group_id, position, parent_id";

fn rows(conn: &Connection, columns: &str) -> Vec<Vec<Value>> {
    let sql = format!("SELECT {columns} FROM task ORDER BY id");
    let mut stmt = conn.prepare(&sql).unwrap();
    let width = stmt.column_count();
    stmt.query_map([], |r| (0..width).map(|i| r.get(i)).collect())
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// A database with the schema before repetition (version 6): tasks in a group and the inbox,
/// a completed one, a deleted one and a step. Returns its task rows.
fn write_schema_6(file: &Path, ws: &Workspace, author: &Device) -> Vec<Vec<Value>> {
    let conn = Connection::open(file).unwrap();
    for sql in &MIGRATIONS[..6] {
        conn.execute_batch(sql).unwrap();
    }
    conn.execute(
        "INSERT INTO workspace_state VALUES (1, ?1, ?2, 0)",
        params![ws.id.to_string(), author.id.to_string()],
    )
    .unwrap();
    record_change(&conn, author).unwrap();
    conn.execute_batch(&format!(
        "INSERT INTO task_group VALUES
             ('00000000-0000-7000-8000-0000000000a1', 'Home', NULL, 0, 1, 1, NULL);
         INSERT INTO task ({SCHEMA_6_COLUMNS}) VALUES
             ('00000000-0000-7000-8000-000000000001', 'inbox', 1, 2, NULL, NULL,
              'a note', '2027-01-09', '21:30', 1, 1, NULL, 1, NULL),
             ('00000000-0000-7000-8000-000000000002', 'done', 2, 3, 3, NULL,
              '', '2027-01-02', NULL, 0, 0, NULL, 0, NULL),
             ('00000000-0000-7000-8000-000000000003', 'home', 3, 4, NULL, NULL,
              '', NULL, NULL, 0, 0, '00000000-0000-7000-8000-0000000000a1', 4, NULL),
             ('00000000-0000-7000-8000-000000000004', 'step', 4, 5, NULL, NULL,
              '', NULL, NULL, 0, 0, NULL, 0, '00000000-0000-7000-8000-000000000001'),
             ('00000000-0000-7000-8000-000000000005', 'deleted', 5, 6, NULL, 6,
              '', NULL, NULL, 0, 0, NULL, 0, NULL);
         PRAGMA user_version = 6;"
    ))
    .unwrap();
    rows(&conn, SCHEMA_6_COLUMNS)
}

fn assert_migrated(db: &Database, before: &[Vec<Value>]) {
    assert_eq!(user_version(&db.conn).unwrap(), 7);
    // Not one value of what was there changed, and nothing repeats.
    assert_eq!(rows(&db.conn, SCHEMA_6_COLUMNS), before);
    let new = rows(&db.conn, "repeat_rule, repeat_from, next_id");
    assert_eq!(new.len(), before.len());
    assert!(new.iter().flatten().all(|v| *v == Value::Null));
    let tasks = db.tasks().unwrap();
    assert_eq!(tasks.len(), 3);
    assert!(tasks.iter().all(|t| t.recurrence.is_none()));
    assert_eq!(
        tasks
            .iter()
            .find(|t| t.title == "inbox")
            .unwrap()
            .subtasks
            .len(),
        1
    );
}

#[test]
fn a_database_from_schema_6_keeps_its_tasks_and_can_repeat_them() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let ws = Workspace::create(&tmp.path().join("ws")).unwrap();
    let author = device("A");
    let dir = workspace_dir(&data, &ws);
    fs::create_dir_all(&dir).unwrap();
    let before = write_schema_6(&dir.join(DB_FILE), &ws, &author);

    let mut db = Database::open(&data, &ws, &author).unwrap();
    assert_migrated(&db, &before);
    // Migrating is not a change of the user's.
    assert_eq!(db.state().unwrap().counters[&author.id], 1);

    let inbox = db
        .tasks()
        .unwrap()
        .into_iter()
        .find(|t| t.title == "inbox")
        .unwrap();
    let rule = daily(1, recurrence::From::Due);
    db.set_task_recurrence(&inbox.id, Some(rule), TODAY)
        .unwrap();
    let next = db
        .set_task_completed(&inbox.id, true, &now())
        .unwrap()
        .0
        .unwrap();
    assert_eq!(next.due.unwrap().date, day(2027, 3, 11));
    assert_eq!(next.subtasks.len(), 1);
}

#[test]
fn loading_a_copy_from_schema_6_migrates_it() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Pc::new(tmp.path(), "B", &tmp.path().join("ws"));
    let old = device("Old");
    let shared = b.ws.root.join("data");
    fs::create_dir_all(&shared).unwrap();
    let before = write_schema_6(&shared.join(format!("{}.db", old.id)), &b.ws, &old);

    b.sync_from();
    assert_migrated(&b.db, &before);
}

#[test]
fn a_copy_from_schema_6_in_a_conflict_is_reviewed_and_loaded() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Pc::new(tmp.path(), "B", &tmp.path().join("ws"));
    add(&mut b, "of B");
    let old = device("Old");
    let shared = b.ws.root.join("data");
    fs::create_dir_all(&shared).unwrap();
    let before = write_schema_6(&shared.join(format!("{}.db", old.id)), &b.ws, &old);

    let arrival = b.check();
    assert!(arrival.problems.is_empty());
    let shown = versions(&arrival.status);
    assert_eq!(shown.len(), 2);
    let other = shown.iter().position(|v| !v.local).unwrap();
    b.db.adopt(&arrival, other).unwrap();
    assert_migrated(&b.db, &before);
}
