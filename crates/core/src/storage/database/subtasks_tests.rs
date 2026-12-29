// SPDX-License-Identifier: GPL-3.0-or-later

//! Subtasks: their rules, that none is ever taken for a task, the migration from the schema
//! without them and what travels to another computer.

use std::fs;

use rusqlite::types::Value;

use super::scenarios::{Pc, synced_pair, versions};
use super::tests::{device, now};
use super::*;
use crate::domain::dates::Date;
use crate::domain::task_lists;
use crate::storage::subtask::Subtask;

fn pc(tmp: &Path) -> Pc {
    Pc::new(tmp, "A", &tmp.join("ws"))
}

fn changes(pc: &Pc) -> i64 {
    let state = pc.db.state().unwrap();
    state.counters.get(&pc.device.id).copied().unwrap_or(0)
}

fn add(pc: &mut Pc, title: &str, group: Option<GroupId>) -> TaskId {
    pc.db.add_task_in(title, group, None).unwrap().id
}

fn step(pc: &mut Pc, parent: TaskId, title: &str) -> TaskId {
    pc.db.add_subtask(&parent, title).unwrap().id
}

fn task(pc: &Pc, id: TaskId) -> Task {
    let tasks = pc.db.tasks().unwrap();
    tasks.into_iter().find(|t| t.id == id).unwrap()
}

fn steps(pc: &Pc, parent: TaskId) -> Vec<Subtask> {
    task(pc, parent).subtasks
}

fn step_titles(pc: &Pc, parent: TaskId) -> Vec<String> {
    steps(pc, parent).into_iter().map(|s| s.title).collect()
}

/// Every column of the rows that `filter` selects, by id.
fn rows(conn: &Connection, columns: &str, filter: &str) -> Vec<Vec<Value>> {
    let sql = format!("SELECT {columns} FROM task WHERE {filter} ORDER BY id");
    let mut stmt = conn.prepare(&sql).unwrap();
    let width = stmt.column_count();
    stmt.query_map([], |r| (0..width).map(|i| r.get(i)).collect())
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn step_rows(pc: &Pc) -> Vec<Vec<Value>> {
    rows(&pc.db.conn, "*", "parent_id IS NOT NULL")
}

#[test]
fn steps_are_added_at_the_end_with_the_title_trimmed() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let parent = add(&mut a, "trip", None);
    let other = add(&mut a, "other", None);
    let updated = rows(&a.db.conn, "updated_at", "parent_id IS NULL");
    let before = changes(&a);

    let first = a.db.add_subtask(&parent, "  tickets \n").unwrap();
    assert_eq!(first.title, "tickets");
    assert_eq!(first.completed_at, None);
    step(&mut a, parent, "hotel");
    step(&mut a, other, "elsewhere");
    assert_eq!(changes(&a), before + 3);
    assert_eq!(steps(&a, parent)[0], first);
    assert_eq!(step_titles(&a, parent), ["tickets", "hotel"]);
    assert_eq!(step_titles(&a, other), ["elsewhere"]);
    assert_eq!(a.db.tasks().unwrap().len(), 2);
    // The steps of a task are not a change of the task.
    assert_eq!(rows(&a.db.conn, "updated_at", "parent_id IS NULL"), updated);
    let groups = rows(&a.db.conn, "group_id", "parent_id IS NOT NULL");
    assert!(groups.iter().all(|row| row[0] == Value::Null));
}

#[test]
fn renaming_and_completing_a_step_count_once_and_keep_its_place() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let parent = add(&mut a, "trip", None);
    let one = step(&mut a, parent, "one");
    step(&mut a, parent, "two");
    let row = rows(&a.db.conn, "*", "parent_id IS NULL");
    let before = changes(&a);

    a.db.rename_subtask(&one, " first ").unwrap();
    a.db.rename_subtask(&one, "first").unwrap();
    a.db.set_subtask_completed(&one, false).unwrap();
    a.db.set_subtask_completed(&one, true).unwrap();
    let done = steps(&a, parent);
    a.db.set_subtask_completed(&one, true).unwrap();
    assert_eq!(steps(&a, parent), done);
    assert_eq!(changes(&a), before + 2);
    assert_eq!(step_titles(&a, parent), ["first", "two"]);
    assert!(done[0].completed_at.is_some() && done[1].completed_at.is_none());

    a.db.set_subtask_completed(&one, false).unwrap();
    assert_eq!(steps(&a, parent)[0].completed_at, None);
    assert_eq!(changes(&a), before + 3);
    assert_eq!(rows(&a.db.conn, "*", "parent_id IS NULL"), row);
}

#[test]
fn moving_a_step_counts_the_completed_ones_and_the_same_place_is_not_a_change() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let parent = add(&mut a, "trip", None);
    let other = add(&mut a, "other", None);
    let one = step(&mut a, parent, "one");
    let done = step(&mut a, parent, "done");
    let three = step(&mut a, parent, "three");
    step(&mut a, other, "elsewhere");
    a.db.set_subtask_completed(&done, true).unwrap();
    let elsewhere = steps(&a, other);
    let before = changes(&a);

    a.db.move_subtask(&three, 1).unwrap();
    assert_eq!(step_titles(&a, parent), ["one", "three", "done"]);
    a.db.move_subtask(&one, 2).unwrap();
    assert_eq!(step_titles(&a, parent), ["three", "done", "one"]);
    a.db.move_subtask(&done, 0).unwrap();
    assert_eq!(step_titles(&a, parent), ["done", "three", "one"]);
    a.db.move_subtask(&done, 99).unwrap();
    assert_eq!(step_titles(&a, parent), ["three", "one", "done"]);
    assert_eq!(changes(&a), before + 4);

    a.db.move_subtask(&three, 0).unwrap();
    a.db.move_subtask(&one, 1).unwrap();
    a.db.move_subtask(&done, 2).unwrap();
    a.db.move_subtask(&done, 99).unwrap();
    assert_eq!(changes(&a), before + 4);
    assert_eq!(steps(&a, other), elsewhere);
    // A new one still goes at the end.
    step(&mut a, parent, "four");
    assert_eq!(step_titles(&a, parent), ["three", "one", "done", "four"]);
}

#[test]
fn deleting_a_step_leaves_the_others_in_order_and_points_at_its_task() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let parent = add(&mut a, "trip", None);
    let one = step(&mut a, parent, "one");
    let two = step(&mut a, parent, "two");
    step(&mut a, parent, "three");
    let before = changes(&a);

    a.db.delete_subtask(&two).unwrap();
    assert_eq!(changes(&a), before + 1);
    assert_eq!(step_titles(&a, parent), ["one", "three"]);
    a.db.move_subtask(&one, 1).unwrap();
    step(&mut a, parent, "four");
    assert_eq!(step_titles(&a, parent), ["three", "one", "four"]);
    let filter = "parent_id IS NOT NULL AND deleted_at IS NOT NULL";
    assert_eq!(
        rows(&a.db.conn, "id, parent_id", filter),
        [[two, parent].map(|id| Value::Text(id.to_string()))]
    );
}

#[test]
fn the_steps_of_a_completed_task_can_change_and_neither_completes_the_other() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let parent = add(&mut a, "trip", None);
    let one = step(&mut a, parent, "one");
    a.db.set_subtask_completed(&one, true).unwrap();
    assert_eq!(task(&a, parent).completed_at, None);
    a.db.set_subtask_completed(&one, false).unwrap();

    let kept = step_rows(&a);
    a.db.set_task_completed(&parent, true, &now()).unwrap();
    assert_eq!(step_rows(&a), kept);
    let two = step(&mut a, parent, "two");
    a.db.rename_subtask(&two, "second").unwrap();
    a.db.set_subtask_completed(&two, true).unwrap();
    a.db.move_subtask(&two, 0).unwrap();
    a.db.delete_subtask(&one).unwrap();
    assert_eq!(step_titles(&a, parent), ["second"]);
    assert!(task(&a, parent).completed_at.is_some());
}

#[test]
fn a_refused_subtask_change_changes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let parent = add(&mut a, "trip", None);
    let one = step(&mut a, parent, "one");
    let gone_step = step(&mut a, parent, "gone");
    a.db.delete_subtask(&gone_step).unwrap();
    let gone = add(&mut a, "gone", None);
    let under_gone = step(&mut a, gone, "under gone");
    a.db.delete_task(&gone).unwrap();
    let all = rows(&a.db.conn, "*", "1");
    let state = a.db.state().unwrap();

    use TaskError::{EmptyTitle, NotFound};
    let db = &mut a.db;
    for title in ["", " \t\n\u{a0}"] {
        assert!(matches!(db.add_subtask(&parent, title), Err(EmptyTitle)));
        assert!(matches!(db.rename_subtask(&one, title), Err(EmptyTitle)));
    }
    // One level: nothing goes under a step, nor under a task that is gone.
    for id in [one, gone, gone_step] {
        assert!(matches!(db.add_subtask(&id, "x"), Err(NotFound)));
    }
    // A task is not a step.
    for id in [parent, gone, gone_step, under_gone] {
        assert!(matches!(db.rename_subtask(&id, "x"), Err(NotFound)));
        assert!(matches!(db.set_subtask_completed(&id, true), Err(NotFound)));
        assert!(matches!(db.move_subtask(&id, 0), Err(NotFound)));
        assert!(matches!(db.delete_subtask(&id), Err(NotFound)));
    }
    assert_eq!(rows(&a.db.conn, "*", "1"), all);
    assert_eq!(a.db.state().unwrap(), state);
}

#[test]
fn the_functions_of_tasks_refuse_a_step() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let home = a.db.add_group("Home", None).unwrap().id;
    let parent = add(&mut a, "trip", None);
    let one = step(&mut a, parent, "one");
    step(&mut a, parent, "two");
    let all = rows(&a.db.conn, "*", "1");
    let state = a.db.state().unwrap();

    use TaskError::NotFound;
    let db = &mut a.db;
    assert!(matches!(db.move_task(&one, None, Some(0)), Err(NotFound)));
    assert!(matches!(
        db.move_task(&one, Some(home), None),
        Err(NotFound)
    ));
    assert!(matches!(
        db.set_task_completed(&one, true, &now()),
        Err(NotFound)
    ));
    assert!(matches!(
        db.set_task_completed(&one, false, &now()),
        Err(NotFound)
    ));
    for change in [
        TaskChange::Title("x".into()),
        TaskChange::Note("x".into()),
        TaskChange::Due(None),
        TaskChange::Urgent(true),
        TaskChange::Important(true),
    ] {
        assert!(matches!(db.update_task(&one, change), Err(NotFound)));
    }
    let date = Date::constant(2027, 1, 9);
    assert!(matches!(db.reschedule(&[parent, one], date), Err(NotFound)));
    assert!(matches!(db.delete_task(&one), Err(NotFound)));
    assert_eq!(rows(&a.db.conn, "*", "1"), all);
    assert_eq!(a.db.state().unwrap(), state);
}

#[test]
fn no_step_is_in_any_list() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let home = a.db.add_group("Home", None).unwrap().id;
    let today = Date::constant(2027, 1, 9);
    let due = Some(Due {
        date: today,
        time: None,
    });
    let inbox = a.db.add_task_in("inbox", None, due).unwrap().id;
    let there = a.db.add_task_in("there", Some(home), due).unwrap().id;
    for parent in [inbox, there] {
        step(&mut a, parent, "pending step");
        let done = step(&mut a, parent, "done step");
        a.db.set_subtask_completed(&done, true).unwrap();
    }

    let tasks = a.db.tasks().unwrap();
    let groups = a.db.groups().unwrap();
    let ids = |list: &[&Task]| list.iter().map(|t| t.id).collect::<Vec<_>>();
    assert_eq!(tasks.len(), 2);
    assert_eq!(ids(&task_lists::all(&tasks)), [inbox, there]);
    assert_eq!(ids(&task_lists::inbox(&tasks)), [inbox]);
    let list = task_lists::group_list(&tasks, &groups, home);
    assert_eq!(ids(&list.tasks), [there]);
    let by_group: Vec<_> = task_lists::all_by_group(&tasks, &groups)
        .iter()
        .flat_map(|(_, list)| ids(list))
        .collect();
    assert_eq!(by_group, [inbox, there]);
    let list = task_lists::today_list(&tasks, today);
    assert_eq!(ids(&list.today), [inbox, there]);
    assert!(list.overdue.is_empty() && list.completed_today.is_empty());
    let days = task_lists::scheduled(&tasks, today);
    assert_eq!(days.len(), 1);
    assert_eq!(ids(&days[0].1), [inbox, there]);
}

#[test]
fn steps_take_no_position_among_tasks_and_task_changes_leave_them_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let home = a.db.add_group("Home", None).unwrap().id;
    let parent = add(&mut a, "trip", Some(home));
    for title in ["a", "b", "c"] {
        step(&mut a, parent, title);
    }
    let kept = step_rows(&a);

    // The steps have no group, but they are not in the inbox.
    let inbox = a.db.add_task("inbox").unwrap();
    assert_eq!(inbox.position, 0);
    let second = a.db.add_task("second").unwrap();
    assert_eq!(second.position, 1);
    a.db.move_task(&second.id, None, Some(0)).unwrap();
    a.db.set_task_completed(&second.id, true, &now()).unwrap();
    let state = a.db.state().unwrap();
    a.db.move_task(&inbox.id, None, Some(99)).unwrap();
    assert_eq!(a.db.state().unwrap(), state);
    assert_eq!(step_rows(&a), kept);

    let saved = a.db.move_task(&parent, None, Some(0)).unwrap();
    assert_eq!(saved.subtasks, steps(&a, parent));
    a.db.move_task(&parent, Some(home), None).unwrap();
    let saved = a.db.update_task(&parent, TaskChange::Urgent(true)).unwrap();
    assert_eq!(saved.subtasks.len(), 3);
    let date = Date::constant(2027, 1, 9);
    let (saved, _) = a.db.reschedule(&[parent], date).unwrap();
    assert_eq!(saved[0].subtasks, steps(&a, parent));

    a.db.delete_group(home).unwrap();
    assert_eq!(step_rows(&a), kept);
    let mut positions: Vec<i64> = a.db.tasks().unwrap().iter().map(|t| t.position).collect();
    positions.sort();
    assert_eq!(positions, [0, 1, 2]);
    assert_eq!(task(&a, parent).position, 2);
    assert_eq!(step_titles(&a, parent), ["a", "b", "c"]);
}

#[test]
fn deleting_a_task_deletes_its_steps_in_the_same_change() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let parent = add(&mut a, "trip", None);
    let other = add(&mut a, "other", None);
    let early = step(&mut a, parent, "early");
    step(&mut a, parent, "late");
    step(&mut a, other, "stays");
    a.db.delete_subtask(&early).unwrap();
    a.db.conn
        .execute(
            "UPDATE task SET deleted_at = 1 WHERE id = ?1",
            [early.to_string()],
        )
        .unwrap();
    let before = changes(&a);

    a.db.delete_task(&parent).unwrap();
    assert_eq!(changes(&a), before + 1);
    let gone = rows(
        &a.db.conn,
        "title, deleted_at, parent_id",
        "deleted_at IS NOT NULL",
    );
    assert_eq!(gone.len(), 3);
    let of = |title: &str| {
        let title = Value::Text(title.into());
        gone.iter().find(|row| row[0] == title).unwrap().clone()
    };
    assert_eq!(of("early")[1], Value::Integer(1));
    assert_eq!(of("late")[1], of("trip")[1]);
    assert_eq!(of("late")[2], Value::Text(parent.to_string()));
    assert_eq!(step_titles(&a, other), ["stays"]);
}

#[test]
fn steps_travel_to_another_computer() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());
    let parent = add(&mut a, "trip", None);
    let one = step(&mut a, parent, "one");
    step(&mut a, parent, "two");
    a.db.set_subtask_completed(&one, true).unwrap();
    a.publish();
    b.sync_from();
    assert_eq!(b.db.tasks().unwrap(), a.db.tasks().unwrap());

    b.db.move_subtask(&one, 1).unwrap();
    b.db.rename_subtask(&one, "first").unwrap();
    b.publish();
    a.sync_from();
    assert_eq!(step_titles(&a, parent), ["two", "first"]);
    assert!(steps(&a, parent)[1].completed_at.is_some());

    a.db.delete_task(&parent).unwrap();
    a.publish();
    b.sync_from();
    assert!(b.db.tasks().unwrap().is_empty());
    assert_eq!(step_rows(&b), step_rows(&a));
}

const SCHEMA_5_COLUMNS: &str = "id, title, created_at, updated_at, completed_at, deleted_at, \
     note, due_date, due_time, urgent, important, group_id, position";

/// A database with the schema before subtasks (version 5): tasks in a group, a subgroup and
/// the inbox, completed and deleted ones, with details. Returns its task rows.
fn write_schema_5(file: &Path, ws: &Workspace, author: &Device) -> Vec<Vec<Value>> {
    let conn = Connection::open(file).unwrap();
    for sql in &MIGRATIONS[..5] {
        conn.execute_batch(sql).unwrap();
    }
    conn.execute(
        "INSERT INTO workspace_state VALUES (1, ?1, ?2, 0)",
        params![ws.id.to_string(), author.id.to_string()],
    )
    .unwrap();
    record_change(&conn, author).unwrap();
    conn.execute_batch(
        "INSERT INTO task_group VALUES
             ('00000000-0000-7000-8000-0000000000a1', 'Home', NULL, 0, 1, 1, NULL),
             ('00000000-0000-7000-8000-0000000000a2', 'Kitchen',
              '00000000-0000-7000-8000-0000000000a1', 0, 1, 1, NULL);
         INSERT INTO task VALUES
             ('00000000-0000-7000-8000-000000000001', 'inbox', 1, 2, NULL, NULL,
              'a note', '2027-01-09', '21:30', 1, 1, NULL, 1),
             ('00000000-0000-7000-8000-000000000002', 'done', 2, 3, 3, NULL,
              '', NULL, NULL, 0, 0, NULL, 0),
             ('00000000-0000-7000-8000-000000000003', 'home', 3, 4, NULL, NULL,
              '', NULL, NULL, 0, 0, '00000000-0000-7000-8000-0000000000a1', 4),
             ('00000000-0000-7000-8000-000000000004', 'kitchen', 4, 5, NULL, NULL,
              '', NULL, NULL, 0, 0, '00000000-0000-7000-8000-0000000000a2', 0),
             ('00000000-0000-7000-8000-000000000005', 'deleted', 5, 6, NULL, 6,
              '', NULL, NULL, 0, 0, NULL, 0);
         PRAGMA user_version = 5;",
    )
    .unwrap();
    rows(&conn, SCHEMA_5_COLUMNS, "1")
}

fn assert_migrated(db: &Database, before: &[Vec<Value>]) {
    assert_eq!(user_version(&db.conn).unwrap(), 7);
    assert_eq!(rows(&db.conn, SCHEMA_5_COLUMNS, "1"), before);
    assert_eq!(
        rows(&db.conn, "id", "parent_id IS NULL").len(),
        before.len()
    );
    let tasks = db.tasks().unwrap();
    assert_eq!(tasks.len(), 4);
    assert!(tasks.iter().all(|t| t.subtasks.is_empty()));
    assert_eq!(db.groups().unwrap().len(), 2);
}

#[test]
fn a_database_from_schema_5_keeps_its_tasks() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let ws = Workspace::create(&tmp.path().join("ws")).unwrap();
    let author = device("A");
    let dir = workspace_dir(&data, &ws);
    fs::create_dir_all(&dir).unwrap();
    let before = write_schema_5(&dir.join(DB_FILE), &ws, &author);

    let mut db = Database::open(&data, &ws, &author).unwrap();
    assert_migrated(&db, &before);
    // Migrating is not a change of the user's.
    assert_eq!(db.state().unwrap().counters[&author.id], 1);
    let parent = db.tasks().unwrap()[0].id;
    db.add_subtask(&parent, "step").unwrap();
}

#[test]
fn loading_a_copy_from_schema_5_migrates_it() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Pc::new(tmp.path(), "B", &tmp.path().join("ws"));
    let old = device("Old");
    let shared = b.ws.root.join("data");
    fs::create_dir_all(&shared).unwrap();
    let before = write_schema_5(&shared.join(format!("{}.db", old.id)), &b.ws, &old);

    b.sync_from();
    assert_migrated(&b.db, &before);
}

#[test]
fn a_copy_from_schema_5_in_a_conflict_is_reviewed_and_loaded() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Pc::new(tmp.path(), "B", &tmp.path().join("ws"));
    add(&mut b, "of B", None);
    let old = device("Old");
    let shared = b.ws.root.join("data");
    fs::create_dir_all(&shared).unwrap();
    let before = write_schema_5(&shared.join(format!("{}.db", old.id)), &b.ws, &old);

    let arrival = b.check();
    assert!(arrival.problems.is_empty());
    let shown = versions(&arrival.status);
    assert_eq!(shown.len(), 2);
    let other = shown.iter().position(|v| !v.local).unwrap();
    b.db.adopt(&arrival, other).unwrap();
    assert_migrated(&b.db, &before);
}
