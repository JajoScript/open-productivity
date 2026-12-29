// SPDX-License-Identifier: GPL-3.0-or-later

//! Taking actions back: each one and its rules, what the person changed afterwards, that
//! it is a single change, that it travels to another computer, and that undoing a run of
//! actions in reverse order leaves everything as it was.

use super::scenarios::{Pc, synced_pair};
use super::tests::{at, now};
use super::*;
use crate::domain::recurrence::{self, Every, Recurrence};
use crate::domain::task::{Due, TaskChange};
use crate::domain::undo::{Undo, Undone};

const TODAY: Date = Date::constant(2027, 3, 10);

fn pc(tmp: &Path) -> Pc {
    Pc::new(tmp, "A", &tmp.join("ws"))
}

fn changes(pc: &Pc) -> i64 {
    let state = pc.db.state().unwrap();
    state.counters.get(&pc.device.id).copied().unwrap_or(0)
}

fn day(day: i8) -> Date {
    Date::constant(2027, 4, day)
}

fn due(date: Date) -> Option<Due> {
    Some(Due { date, time: None })
}

fn daily() -> Recurrence {
    Recurrence {
        interval: 1,
        every: Every::Days,
        from: recurrence::From::Due,
    }
}

fn add(pc: &mut Pc, title: &str) -> TaskId {
    pc.db.add_task(title).unwrap().id
}

fn repeating(pc: &mut Pc, title: &str) -> TaskId {
    pc.db
        .create_task(title, None, due(TODAY), Some(daily()), TODAY)
        .unwrap()
        .id
}

fn get(pc: &Pc, id: TaskId) -> Option<Task> {
    pc.db.tasks().unwrap().into_iter().find(|t| t.id == id)
}

fn order(pc: &Pc, group: Option<GroupId>) -> Vec<TaskId> {
    task::in_group(&pc.db.conn, group)
        .unwrap()
        .into_iter()
        .map(|placed| placed.id)
        .collect()
}

fn complete(pc: &mut Pc, id: TaskId) -> (Option<Task>, Undo) {
    let (next, undo) = pc.db.set_task_completed(&id, true, &now()).unwrap();
    (next, undo.unwrap())
}

fn reopen(pc: &mut Pc, id: TaskId) -> Undo {
    pc.db
        .set_task_completed(&id, false, &now())
        .unwrap()
        .1
        .unwrap()
}

fn undo(pc: &mut Pc, undo: &Undo) -> Undone {
    pc.db.undo(undo.clone(), &now()).unwrap()
}

fn done(ids: &[TaskId]) -> Undone {
    Undone::Done(ids.to_vec())
}

/// The rule, where it counts from and the next task, as saved.
type RawRow = (Option<String>, Option<String>, Option<String>);

fn raw_rule(pc: &Pc, id: TaskId) -> RawRow {
    pc.db
        .conn
        .query_row(
            "SELECT repeat_rule, repeat_from, next_id FROM task WHERE id = ?1",
            [id.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap()
}

fn is_deleted(pc: &Pc, id: TaskId) -> bool {
    pc.db
        .conn
        .query_row(
            "SELECT deleted_at IS NOT NULL FROM task WHERE id = ?1",
            [id.to_string()],
            |r| r.get(0),
        )
        .unwrap()
}

/// Everything a person sees and what the rules read: the tasks and steps without the numbers
/// of their positions, the order of every list, and the rule and next task of each.
#[derive(Debug, PartialEq)]
struct Snapshot {
    tasks: Vec<Task>,
    orders: Vec<Vec<TaskId>>,
    rules: Vec<(TaskId, RawRow)>,
}

fn snapshot(pc: &Pc) -> Snapshot {
    let mut tasks = pc.db.tasks().unwrap();
    tasks.sort_by_key(|t| t.id);
    for t in &mut tasks {
        t.position = 0;
    }
    let mut lists = vec![None];
    lists.extend(pc.db.groups().unwrap().iter().map(|g| Some(g.id)));
    Snapshot {
        orders: lists.into_iter().map(|g| order(pc, g)).collect(),
        rules: tasks.iter().map(|t| (t.id, raw_rule(pc, t.id))).collect(),
        tasks,
    }
}

#[test]
fn completing_is_undone_in_its_place_as_one_change() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let (one, two, three) = (add(&mut a, "one"), add(&mut a, "two"), add(&mut a, "three"));
    let before = snapshot(&a);
    let (next, undo_it) = complete(&mut a, two);
    assert!(next.is_none());
    let counted = changes(&a);

    assert_eq!(undo(&mut a, &undo_it), done(&[two]));
    assert_eq!(changes(&a), counted + 1);
    assert_eq!(snapshot(&a), before);
    assert_eq!(order(&a, None), [one, two, three]);

    // The same thing twice is too late, and changes and counts nothing.
    let state = a.db.state().unwrap();
    assert_eq!(undo(&mut a, &undo_it), Undone::TooLate);
    assert_eq!(a.db.state().unwrap(), state);
    assert_eq!(snapshot(&a), before);
}

#[test]
fn nothing_to_undo_when_nothing_changed() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let id = add(&mut a, "one");
    assert!(
        a.db.set_task_completed(&id, false, &now())
            .unwrap()
            .1
            .is_none()
    );
    complete(&mut a, id);
    assert!(
        a.db.set_task_completed(&id, true, &now())
            .unwrap()
            .1
            .is_none()
    );
    assert!(a.db.reschedule(&[], day(1)).unwrap().1.is_none());
}

#[test]
fn undoing_a_completion_that_made_a_next_one_removes_it_with_its_steps() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let first = add(&mut a, "first");
    let id = repeating(&mut a, "daily");
    a.db.add_subtask(&id, "step").unwrap();
    let last = add(&mut a, "last");
    let before = snapshot(&a);

    let (next, undo_it) = complete(&mut a, id);
    let next = next.unwrap();
    assert_eq!(undo(&mut a, &undo_it), done(&[id]));
    assert!(get(&a, next.id).is_none());
    assert!(is_deleted(&a, next.subtasks[0].id));
    assert_eq!(snapshot(&a), before);
    assert_eq!(order(&a, None), [first, id, last]);
    let rule = raw_rule(&a, id);
    assert!(rule.0.is_some() && rule.1.is_some());
    assert_eq!(rule.2, None);
}

#[test]
fn a_next_one_that_was_touched_stays_and_the_task_stops_repeating() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());

    type Touch = fn(&mut Pc, TaskId);
    let touches: [Touch; 3] = [
        |a, next| {
            a.db.update_task(&next, TaskChange::Title("mine".into()))
                .unwrap();
        },
        |a, next| {
            a.db.set_task_completed(&next, true, &now()).unwrap();
        },
        |a, next| {
            a.db.delete_task(&next).unwrap();
        },
    ];
    for touch in touches {
        let id = repeating(&mut a, "daily");
        let (next, undo_it) = complete(&mut a, id);
        let next = next.unwrap().id;
        touch(&mut a, next);

        assert_eq!(undo(&mut a, &undo_it), done(&[id]));
        assert_eq!(get(&a, id).unwrap().completed_at, None);
        assert_eq!(get(&a, id).unwrap().recurrence, None);
        assert_eq!(raw_rule(&a, id), (None, None, None));
        assert_eq!(get(&a, next).is_some(), !is_deleted(&a, next));
    }
}

#[test]
fn a_completion_that_was_redone_is_too_late_for_the_first_undo() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let id = add(&mut a, "one");
    let (_, first) =
        a.db.set_task_completed(&id, true, &at("2027-03-10T12:00"))
            .map(|(t, u)| (t, u.unwrap()))
            .unwrap();
    reopen(&mut a, id);
    a.db.set_task_completed(&id, true, &at("2027-03-10T12:05"))
        .unwrap();
    let state = a.db.state().unwrap();
    assert_eq!(undo(&mut a, &first), Undone::TooLate);
    assert_eq!(a.db.state().unwrap(), state);
    assert!(get(&a, id).unwrap().completed_at.is_some());
}

#[test]
fn reopening_is_undone_with_its_rule_and_the_next_one_it_removed() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let id = repeating(&mut a, "daily");
    a.db.add_subtask(&id, "step").unwrap();
    let (next, _) = complete(&mut a, id);
    let next = next.unwrap();
    let completed = snapshot(&a);

    let undo_it = reopen(&mut a, id);
    assert!(get(&a, next.id).is_none());
    assert_eq!(undo(&mut a, &undo_it), done(&[id, next.id]));
    assert_eq!(snapshot(&a), completed);
    assert_eq!(get(&a, next.id).unwrap().subtasks.len(), 1);
    assert_eq!(undo(&mut a, &undo_it), Undone::TooLate);
}

#[test]
fn reopening_a_task_whose_next_was_touched_is_undone_with_its_rule_back() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let id = repeating(&mut a, "daily");
    let (next, _) = complete(&mut a, id);
    a.db.update_task(&next.unwrap().id, TaskChange::Note("mine".into()))
        .unwrap();
    let completed = snapshot(&a);

    let undo_it = reopen(&mut a, id);
    assert_eq!(get(&a, id).unwrap().recurrence, None);
    assert_eq!(undo(&mut a, &undo_it), done(&[id]));
    assert_eq!(snapshot(&a), completed);
}

#[test]
fn reopening_is_too_late_if_the_date_or_the_rule_changed_or_it_was_completed_again() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    for step in 0..3 {
        let id = repeating(&mut a, "daily");
        complete(&mut a, id);
        let undo_it = reopen(&mut a, id);
        match step {
            0 => drop(
                a.db.update_task(&id, TaskChange::Due(due(day(20))))
                    .unwrap(),
            ),
            1 => drop(a.db.set_task_recurrence(&id, None, TODAY).unwrap()),
            _ => drop(a.db.set_task_completed(&id, true, &now()).unwrap()),
        }
        let state = a.db.state().unwrap();
        let tasks = a.db.tasks().unwrap();
        assert_eq!(undo(&mut a, &undo_it), Undone::TooLate, "{step}");
        assert_eq!(a.db.state().unwrap(), state);
        assert_eq!(a.db.tasks().unwrap(), tasks);
    }
}

#[test]
fn other_changes_made_afterwards_do_not_stop_an_undo_and_stay() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let group = a.db.add_group("work", None).unwrap().id;
    let (one, two) = (add(&mut a, "one"), add(&mut a, "two"));
    let (_, undo_it) = complete(&mut a, one);
    a.db.update_task(&one, TaskChange::Title("renamed".into()))
        .unwrap();
    a.db.update_task(&one, TaskChange::Note("note".into()))
        .unwrap();
    a.db.update_task(&one, TaskChange::Urgent(true)).unwrap();
    a.db.move_task(&one, Some(group), None).unwrap();
    a.db.add_subtask(&one, "step").unwrap();
    a.db.move_task(&two, None, Some(0)).unwrap();

    assert_eq!(undo(&mut a, &undo_it), done(&[one]));
    let task = get(&a, one).unwrap();
    assert_eq!(task.completed_at, None);
    assert_eq!(task.title, "renamed");
    assert_eq!(task.note, "note");
    assert!(task.urgent);
    assert_eq!(task.group, Some(group));
    assert_eq!(task.subtasks.len(), 1);
}

#[test]
fn deleting_is_undone_with_everything_in_its_place() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let group = a.db.add_group("work", None).unwrap().id;
    let first = a.db.add_task_in("first", Some(group), None).unwrap().id;
    let id =
        a.db.create_task("middle", Some(group), due(TODAY), Some(daily()), TODAY)
            .unwrap()
            .id;
    let last = a.db.add_task_in("last", Some(group), None).unwrap().id;
    a.db.update_task(&id, TaskChange::Note("note".into()))
        .unwrap();
    a.db.update_task(&id, TaskChange::Important(true)).unwrap();
    let kept = a.db.add_subtask(&id, "kept").unwrap().id;
    let early = a.db.add_subtask(&id, "early").unwrap().id;
    let late = a.db.add_subtask(&id, "late").unwrap().id;
    a.db.delete_subtask(&early).unwrap();
    let before = snapshot(&a);

    let undo_it = a.db.delete_task(&id).unwrap();
    assert!(get(&a, id).is_none());
    assert_eq!(undo(&mut a, &undo_it), done(&[id]));
    assert_eq!(snapshot(&a), before);
    assert_eq!(order(&a, Some(group)), [first, id, last]);
    let steps: Vec<TaskId> = get(&a, id).unwrap().subtasks.iter().map(|s| s.id).collect();
    assert_eq!(steps, [kept, late]);
    assert!(is_deleted(&a, early));
    assert_eq!(undo(&mut a, &undo_it), Undone::TooLate);
}

#[test]
fn a_deleted_task_whose_group_is_gone_comes_back_at_the_end_of_the_inbox() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let group = a.db.add_group("work", None).unwrap().id;
    let id = a.db.add_task_in("one", Some(group), None).unwrap().id;
    let other = a.db.add_task_in("two", Some(group), None).unwrap().id;
    let inbox = add(&mut a, "inbox");
    let undo_it = a.db.delete_task(&id).unwrap();
    a.db.delete_group(group).unwrap();

    assert_eq!(undo(&mut a, &undo_it), done(&[id]));
    assert_eq!(get(&a, id).unwrap().group, None);
    assert_eq!(order(&a, None), [inbox, other, id]);
}

#[test]
fn a_deleted_task_does_not_point_at_a_next_one_that_is_gone() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let id = repeating(&mut a, "daily");
    let (next, _) = complete(&mut a, id);
    let next = next.unwrap().id;
    let undo_it = a.db.delete_task(&id).unwrap();
    a.db.delete_task(&next).unwrap();

    assert_eq!(undo(&mut a, &undo_it), done(&[id]));
    assert_eq!(raw_rule(&a, id).2, None);
}

#[test]
fn a_deleted_task_keeps_its_place_by_its_neighbours_after_others_moved() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let ids: Vec<TaskId> = (0..5).map(|n| add(&mut a, &format!("t{n}"))).collect();
    let undo_it = a.db.delete_task(&ids[2]).unwrap();
    a.db.delete_task(&ids[3]).unwrap();
    a.db.move_task(&ids[4], None, Some(0)).unwrap();

    // The one that followed it is gone and the one before it is where it was.
    assert_eq!(undo(&mut a, &undo_it), done(&[ids[2]]));
    assert_eq!(order(&a, None), [ids[4], ids[0], ids[1], ids[2]]);
}

#[test]
fn rescheduling_gives_every_task_its_date_back_and_counts_only_what_moved() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let late = a.db.add_task_in("late", None, due(day(1))).unwrap().id;
    let timed =
        a.db.add_task_in(
            "timed",
            None,
            Some(Due {
                date: day(2),
                time: Some(crate::domain::dates::Time::constant(9, 30, 0, 0)),
            }),
        )
        .unwrap()
        .id;
    let none = add(&mut a, "none");
    let same = a.db.add_task_in("same", None, due(day(10))).unwrap().id;
    let before = snapshot(&a);

    let (_, undo_it) =
        a.db.reschedule(&[late, timed, none, same], day(10))
            .unwrap();
    let undo_it = undo_it.unwrap();
    // `same` was not moved: it is not touched, not even to be told.
    assert_eq!(undo(&mut a, &undo_it), done(&[late, timed, none]));
    assert_eq!(snapshot(&a), before);
    assert_eq!(undo(&mut a, &undo_it), Undone::TooLate);
}

#[test]
fn rescheduling_leaves_the_tasks_that_changed_or_are_gone_and_is_too_late_if_none_is_left() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let one = a.db.add_task_in("one", None, due(day(1))).unwrap().id;
    let two = a.db.add_task_in("two", None, due(day(2))).unwrap().id;
    let three = a.db.add_task_in("three", None, due(day(3))).unwrap().id;
    let (_, undo_it) = a.db.reschedule(&[one, two, three], day(10)).unwrap();
    let undo_it = undo_it.unwrap();
    a.db.update_task(&one, TaskChange::Due(due(day(20))))
        .unwrap();
    a.db.delete_task(&two).unwrap();

    assert_eq!(undo(&mut a, &undo_it), done(&[three]));
    assert_eq!(get(&a, one).unwrap().due, due(day(20)));
    assert_eq!(get(&a, three).unwrap().due, due(day(3)));

    let (_, second) = a.db.reschedule(&[one], day(25)).unwrap();
    a.db.update_task(&one, TaskChange::Due(due(day(26))))
        .unwrap();
    let state = a.db.state().unwrap();
    assert_eq!(undo(&mut a, &second.unwrap()), Undone::TooLate);
    assert_eq!(a.db.state().unwrap(), state);
}

#[test]
fn rescheduling_a_task_that_repeats_gives_back_its_date_and_keeps_its_rule() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let id = repeating(&mut a, "daily");
    let before = snapshot(&a);
    let (_, undo_it) = a.db.reschedule(&[id], day(10)).unwrap();
    assert_eq!(undo(&mut a, &undo_it.unwrap()), done(&[id]));
    assert_eq!(snapshot(&a), before);
}

#[test]
fn moving_to_a_day_keeps_the_time_and_the_rule_and_moving_to_no_date_drops_date_and_time() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let timed = Some(Due {
        date: day(2),
        time: Some(crate::domain::dates::Time::constant(9, 30, 0, 0)),
    });
    let id = a.db.add_task_in("timed", None, timed).unwrap().id;
    let before = snapshot(&a);

    let (moved, undo_day) = a.db.move_task_to_day(&id, Some(day(9))).unwrap();
    assert_eq!(moved.due.unwrap().date, day(9));
    assert_eq!(moved.due.unwrap().time, timed.and_then(|due| due.time));
    let (_, undo_none) = a.db.move_task_to_day(&id, None).unwrap();
    assert_eq!(get(&a, id).unwrap().due, None);
    assert_eq!(undo(&mut a, &undo_none.unwrap()), done(&[id]));
    assert_eq!(get(&a, id).unwrap().due.unwrap().date, day(9));
    assert_eq!(undo(&mut a, &undo_day.unwrap()), done(&[id]));
    assert_eq!(snapshot(&a), before);

    // Where it already is, nothing changes and there is nothing to undo.
    let count = changes(&a);
    let (_, none) = a.db.move_task_to_day(&id, Some(day(2))).unwrap();
    assert!(none.is_none());
    assert_eq!(changes(&a), count);
    let plain = add(&mut a, "plain");
    let count = changes(&a);
    assert!(a.db.move_task_to_day(&plain, None).unwrap().1.is_none());
    assert_eq!(changes(&a), count);
}

#[test]
fn a_task_that_repeats_moves_to_a_day_with_its_rule_and_cannot_lose_its_date() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let id = repeating(&mut a, "daily");
    let (moved, undo_it) = a.db.move_task_to_day(&id, Some(day(20))).unwrap();
    assert_eq!(moved.recurrence, Some(daily()));
    assert_eq!(get(&a, id).unwrap().due, due(day(20)));
    // After the new date the series follows from it.
    a.db.set_task_completed(&id, true, &now()).unwrap();
    let next =
        a.db.tasks()
            .unwrap()
            .into_iter()
            .find(|t| t.completed_at.is_none());
    assert_eq!(next.unwrap().due, due(day(21)));
    let _ = undo_it;

    let other = repeating(&mut a, "other");
    let state = a.db.state().unwrap();
    assert!(matches!(
        a.db.move_task_to_day(&other, None),
        Err(TaskError::RepeatsNeedADate)
    ));
    assert_eq!(a.db.state().unwrap(), state);
    assert_eq!(get(&a, other).unwrap().due, due(TODAY));
    assert!(matches!(
        a.db.move_task_to_day(&TaskId(uuid::Uuid::from_u128(1)), None),
        Err(TaskError::NotFound)
    ));
}

#[test]
fn deleting_a_step_is_undone_in_its_place_while_its_task_exists() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let parent = add(&mut a, "parent");
    let steps: Vec<TaskId> = (0..4)
        .map(|n| a.db.add_subtask(&parent, &format!("s{n}")).unwrap().id)
        .collect();
    let before = snapshot(&a);
    let undo_it = a.db.delete_subtask(&steps[1]).unwrap();
    a.db.move_subtask(&steps[3], 0).unwrap();

    assert_eq!(undo(&mut a, &undo_it), done(&[parent]));
    let now_steps: Vec<TaskId> = get(&a, parent)
        .unwrap()
        .subtasks
        .iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(now_steps, [steps[3], steps[0], steps[1], steps[2]]);
    assert_eq!(undo(&mut a, &undo_it), Undone::TooLate);

    // Back to how it was, if nothing else moved.
    let undo_it = a.db.delete_subtask(&steps[1]).unwrap();
    a.db.move_subtask(&steps[3], 3).unwrap();
    undo(&mut a, &undo_it);
    a.db.move_subtask(&steps[3], 3).unwrap();
    assert_eq!(snapshot(&a), before);

    let undo_it = a.db.delete_subtask(&steps[0]).unwrap();
    a.db.delete_task(&parent).unwrap();
    let state = a.db.state().unwrap();
    assert_eq!(undo(&mut a, &undo_it), Undone::TooLate);
    assert_eq!(a.db.state().unwrap(), state);
}

#[test]
fn a_rule_that_cannot_be_read_is_kept_as_it_is_through_every_action() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let id = a.db.add_task_in("odd", None, due(TODAY)).unwrap().id;
    a.db.conn
        .execute(
            "UPDATE task SET repeat_rule = 'FREQ=NEVER', repeat_from = 'sometime' WHERE id = ?1",
            [id.to_string()],
        )
        .unwrap();
    let rule = raw_rule(&a, id);
    assert!(rule.0.is_some());

    let (_, undo_it) = complete(&mut a, id);
    assert_eq!(undo(&mut a, &undo_it), done(&[id]));
    assert_eq!(raw_rule(&a, id), rule);

    complete(&mut a, id);
    let reopened = reopen(&mut a, id);
    assert_eq!(raw_rule(&a, id).0, rule.0);
    assert_eq!(undo(&mut a, &reopened), done(&[id]));
    assert_eq!(raw_rule(&a, id), rule);

    let deleted = a.db.delete_task(&id).unwrap();
    assert_eq!(undo(&mut a, &deleted), done(&[id]));
    assert_eq!(raw_rule(&a, id), rule);

    let (_, moved) = a.db.reschedule(&[id], day(10)).unwrap();
    assert_eq!(undo(&mut a, &moved.unwrap()), done(&[id]));
    assert_eq!(raw_rule(&a, id), rule);
}

#[test]
fn what_is_put_back_gets_a_new_updated_at() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let id = add(&mut a, "one");
    let undo_it = a.db.delete_task(&id).unwrap();
    a.db.conn
        .execute("UPDATE task SET updated_at = 1", [])
        .unwrap();
    undo(&mut a, &undo_it);
    let updated: i64 =
        a.db.conn
            .query_row("SELECT updated_at FROM task", [], |r| r.get(0))
            .unwrap();
    assert!(updated > 1);
}

#[test]
fn an_undo_travels_to_another_computer() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());
    let id = repeating(&mut a, "daily");
    a.db.add_subtask(&id, "step").unwrap();
    let other = add(&mut a, "other");
    let (_, completed) = complete(&mut a, id);
    let deleted = a.db.delete_task(&other).unwrap();
    undo(&mut a, &deleted);
    undo(&mut a, &completed);
    a.publish();

    b.sync_from();
    assert_eq!(snapshot(&b), snapshot(&a));
    assert_eq!(get(&b, id).unwrap().completed_at, None);
    assert!(get(&b, other).is_some());
}

/// A small, fixed generator: the same seed always makes the same run.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

#[test]
fn undoing_a_run_of_actions_in_reverse_leaves_everything_as_it_was() {
    for seed in 1..=60u64 {
        let tmp = tempfile::tempdir().unwrap();
        let mut a = pc(tmp.path());
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let groups = [
            a.db.add_group("g1", None).unwrap().id,
            a.db.add_group("g2", None).unwrap().id,
        ];
        for n in 0..7 {
            let group = [None, Some(groups[0]), Some(groups[1])][rng.below(3)];
            let id = if n % 3 == 0 {
                a.db.create_task(&format!("t{n}"), group, due(TODAY), Some(daily()), TODAY)
                    .unwrap()
                    .id
            } else {
                a.db.add_task_in(&format!("t{n}"), group, due(day(n as i8 + 1)))
                    .unwrap()
                    .id
            };
            for s in 0..rng.below(3) {
                a.db.add_subtask(&id, &format!("s{s}")).unwrap();
            }
        }
        let mut undos: Vec<(Undo, Snapshot)> = Vec::new();
        for _ in 0..14 {
            let tasks = a.db.tasks().unwrap();
            let task = &tasks[rng.below(tasks.len())];
            let before = snapshot(&a);
            let made = match rng.below(6) {
                0 | 1 => {
                    a.db.set_task_completed(&task.id, task.completed_at.is_none(), &now())
                        .unwrap()
                        .1
                }
                2 => Some(a.db.delete_task(&task.id).unwrap()),
                3 => {
                    let ids: Vec<TaskId> = tasks
                        .iter()
                        .filter(|_| rng.below(2) == 0)
                        .map(|t| t.id)
                        .collect();
                    a.db.reschedule(&ids, day(rng.below(28) as i8 + 1))
                        .unwrap()
                        .1
                }
                4 => task
                    .subtasks
                    .first()
                    .map(|s| a.db.delete_subtask(&s.id).unwrap()),
                _ => {
                    let group = [None, Some(groups[0]), Some(groups[1])][rng.below(3)];
                    a.db.move_task(&task.id, group, Some(rng.below(3))).unwrap();
                    None
                }
            };
            match made {
                Some(made) => undos.push((made, before)),
                // A move is not undone: what came before it cannot be compared any more.
                None => undos.clear(),
            }
        }
        while let Some((made, before)) = undos.pop() {
            let result = undo(&mut a, &made);
            assert!(matches!(result, Undone::Done(_)), "seed {seed}: {result:?}");
            assert_eq!(snapshot(&a), before, "seed {seed}");
        }
    }
}

#[test]
fn changing_the_marks_is_one_change_and_is_undone() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let id = a.db.add_task_in("marked", None, due(day(1))).unwrap().id;
    let other = add(&mut a, "other");
    let before = snapshot(&a);
    let count = changes(&a);

    let (task, undo_it) = a.db.set_task_marks(&id, true, true).unwrap();
    assert_eq!((task.urgent, task.important), (true, true));
    assert_eq!(changes(&a), count + 1);
    assert_eq!(get(&a, id).unwrap().due, due(day(1)));
    assert!(!get(&a, other).unwrap().urgent);

    assert_eq!(undo(&mut a, &undo_it.unwrap()), done(&[id]));
    assert_eq!(snapshot(&a), before);
}

#[test]
fn the_same_marks_are_not_a_change() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let id = add(&mut a, "plain");
    let count = changes(&a);
    let (_, undo_it) = a.db.set_task_marks(&id, false, false).unwrap();
    assert!(undo_it.is_none());
    assert_eq!(changes(&a), count);
    assert!(matches!(
        a.db.set_task_marks(&TaskId(uuid::Uuid::now_v7()), true, false),
        Err(crate::domain::task::TaskError::NotFound)
    ));
}

#[test]
fn undoing_marks_puts_back_only_what_was_not_changed_again() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let id = add(&mut a, "both");
    let (_, first) = a.db.set_task_marks(&id, true, true).unwrap();
    a.db.update_task(&id, TaskChange::Important(false)).unwrap();
    // Urgent is still as the move left it, important is not.
    assert_eq!(undo(&mut a, &first.unwrap()), done(&[id]));
    let task = get(&a, id).unwrap();
    assert_eq!((task.urgent, task.important), (false, false));

    let (_, second) = a.db.set_task_marks(&id, true, false).unwrap();
    a.db.update_task(&id, TaskChange::Urgent(false)).unwrap();
    let state = a.db.state().unwrap();
    assert_eq!(undo(&mut a, &second.unwrap()), Undone::TooLate);
    assert_eq!(a.db.state().unwrap(), state);
}

#[test]
fn undoing_marks_of_a_deleted_task_is_too_late() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let id = add(&mut a, "gone");
    let (_, undo_it) = a.db.set_task_marks(&id, false, true).unwrap();
    a.db.delete_task(&id).unwrap();
    assert_eq!(undo(&mut a, &undo_it.unwrap()), Undone::TooLate);
}
