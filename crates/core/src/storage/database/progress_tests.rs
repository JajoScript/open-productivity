// SPDX-License-Identifier: GPL-3.0-or-later

//! Progress and the board: moving a task among the columns, taking it back, the migration
//! that adds it, and what travels to another computer.

use std::fs;

use rusqlite::types::Value;

use super::scenarios::{Pc, synced_pair};
use super::tests::{device, now};
use super::*;
use crate::domain::recurrence::{self, Every, Recurrence};
use crate::domain::task::{Column, Due, Progress, TaskChange};
use crate::domain::undo::{Undo, Undone};

const TODAY: Date = Date::constant(2027, 3, 10);

fn pc(tmp: &Path) -> Pc {
    Pc::new(tmp, "A", &tmp.join("ws"))
}

fn changes(pc: &Pc) -> i64 {
    let state = pc.db.state().unwrap();
    state.counters.get(&pc.device.id).copied().unwrap_or(0)
}

fn add(pc: &mut Pc, title: &str) -> TaskId {
    pc.db.add_task(title).unwrap().id
}

fn get(pc: &Pc, id: TaskId) -> Task {
    pc.db
        .tasks()
        .unwrap()
        .into_iter()
        .find(|t| t.id == id)
        .unwrap()
}

fn raw_progress(pc: &Pc, id: TaskId) -> String {
    pc.db
        .conn
        .query_row(
            "SELECT progress FROM task WHERE id = ?1",
            [id.to_string()],
            |r| r.get(0),
        )
        .unwrap()
}

fn put(pc: &mut Pc, id: TaskId, column: Column) -> (Option<Task>, Option<Undo>) {
    pc.db.move_task_to(&id, column, &now()).unwrap()
}

fn undo(pc: &mut Pc, undo: Undo) -> Undone {
    pc.db.undo(undo, &now()).unwrap()
}

fn daily() -> Recurrence {
    Recurrence {
        interval: 1,
        every: Every::Days,
        from: recurrence::From::Due,
    }
}

#[test]
fn a_new_task_is_to_do_and_moving_among_the_columns_sets_the_progress() {
    let tmp = tempfile::tempdir().unwrap();
    let mut pc = pc(tmp.path());
    let id = add(&mut pc, "a");
    assert_eq!(get(&pc, id).progress, Progress::Todo);

    let (next, undo) = put(&mut pc, id, Column::Doing);
    assert!(next.is_none() && undo.is_some());
    assert_eq!(get(&pc, id).progress, Progress::Doing);
    assert_eq!(get(&pc, id).completed_at, None);

    put(&mut pc, id, Column::Todo);
    assert_eq!(get(&pc, id).progress, Progress::Todo);
}

#[test]
fn moving_to_where_it_already_is_changes_nothing_and_counts_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let mut pc = pc(tmp.path());
    let id = add(&mut pc, "a");
    let before = changes(&pc);
    assert_eq!(put(&mut pc, id, Column::Todo), (None, None));
    put(&mut pc, id, Column::Doing);
    assert_eq!(changes(&pc), before + 1);
    assert_eq!(put(&mut pc, id, Column::Doing), (None, None));
    put(&mut pc, id, Column::Done);
    assert_eq!(changes(&pc), before + 2);
    assert_eq!(put(&mut pc, id, Column::Done), (None, None));
    assert_eq!(changes(&pc), before + 2);
}

#[test]
fn a_task_that_does_not_exist_is_not_found() {
    let tmp = tempfile::tempdir().unwrap();
    let mut pc = pc(tmp.path());
    let id = add(&mut pc, "a");
    pc.db.delete_task(&id).unwrap();
    assert!(matches!(
        pc.db.move_task_to(&id, Column::Doing, &now()),
        Err(TaskError::NotFound)
    ));
}

#[test]
fn moving_to_done_completes_and_keeps_the_progress() {
    let tmp = tempfile::tempdir().unwrap();
    let mut pc = pc(tmp.path());
    let id = add(&mut pc, "a");
    pc.db.add_subtask(&id, "step").unwrap();
    put(&mut pc, id, Column::Doing);

    put(&mut pc, id, Column::Done);
    let done = get(&pc, id);
    assert_eq!(done.completed_at, Some(now().timestamp().as_millisecond()));
    assert_eq!(done.progress, Progress::Doing);
    assert_eq!(done.subtasks.len(), 1);
}

#[test]
fn leaving_done_reopens_into_the_column_asked() {
    let tmp = tempfile::tempdir().unwrap();
    let mut pc = pc(tmp.path());
    let id = add(&mut pc, "a");
    put(&mut pc, id, Column::Doing);
    put(&mut pc, id, Column::Done);

    put(&mut pc, id, Column::Todo);
    let task = get(&pc, id);
    assert_eq!((task.completed_at, task.progress), (None, Progress::Todo));

    put(&mut pc, id, Column::Done);
    put(&mut pc, id, Column::Doing);
    let task = get(&pc, id);
    assert_eq!((task.completed_at, task.progress), (None, Progress::Doing));
}

#[test]
fn reopening_from_the_checkbox_leaves_the_progress_it_had_when_completed() {
    let tmp = tempfile::tempdir().unwrap();
    let mut pc = pc(tmp.path());
    let doing = add(&mut pc, "doing");
    let todo = add(&mut pc, "todo");
    put(&mut pc, doing, Column::Doing);
    for id in [doing, todo] {
        pc.db.set_task_completed(&id, true, &now()).unwrap();
        pc.db.set_task_completed(&id, false, &now()).unwrap();
    }
    assert_eq!(get(&pc, doing).progress, Progress::Doing);
    assert_eq!(get(&pc, todo).progress, Progress::Todo);
}

#[test]
fn moving_is_one_change_and_is_undone_in_every_direction() {
    let tmp = tempfile::tempdir().unwrap();
    let mut pc = pc(tmp.path());
    let id = add(&mut pc, "a");
    let ids = [id];

    // Progress only.
    let before = changes(&pc);
    let (_, u) = put(&mut pc, id, Column::Doing);
    assert_eq!(changes(&pc), before + 1);
    assert_eq!(undo(&mut pc, u.unwrap()), Undone::Done(ids.to_vec()));
    assert_eq!(get(&pc, id).progress, Progress::Todo);

    // Done, and back.
    put(&mut pc, id, Column::Doing);
    let (_, u) = put(&mut pc, id, Column::Done);
    undo(&mut pc, u.unwrap());
    let task = get(&pc, id);
    assert_eq!((task.completed_at, task.progress), (None, Progress::Doing));

    // Out of Done into another column: both parts come back together.
    put(&mut pc, id, Column::Done);
    let before = changes(&pc);
    let (_, u) = put(&mut pc, id, Column::Todo);
    assert_eq!(changes(&pc), before + 1);
    assert_eq!(get(&pc, id).progress, Progress::Todo);
    assert_eq!(undo(&mut pc, u.unwrap()), Undone::Done(ids.to_vec()));
    let task = get(&pc, id);
    assert_eq!(task.progress, Progress::Doing);
    assert_eq!(task.completed_at, Some(now().timestamp().as_millisecond()));
}

#[test]
fn undoing_a_progress_change_is_too_late_if_it_changed_again() {
    let tmp = tempfile::tempdir().unwrap();
    let mut pc = pc(tmp.path());
    let id = add(&mut pc, "a");
    let (_, first) = put(&mut pc, id, Column::Doing);
    put(&mut pc, id, Column::Todo);
    let before = changes(&pc);
    assert_eq!(undo(&mut pc, first.unwrap()), Undone::TooLate);
    assert_eq!(changes(&pc), before);
    assert_eq!(get(&pc, id).progress, Progress::Todo);
}

#[test]
fn undoing_a_progress_change_is_too_late_if_the_task_was_completed_or_deleted() {
    let tmp = tempfile::tempdir().unwrap();
    let mut pc = pc(tmp.path());
    let done = add(&mut pc, "done");
    let gone = add(&mut pc, "gone");
    let (_, u1) = put(&mut pc, done, Column::Doing);
    let (_, u2) = put(&mut pc, gone, Column::Doing);
    pc.db.set_task_completed(&done, true, &now()).unwrap();
    pc.db.delete_task(&gone).unwrap();
    assert_eq!(undo(&mut pc, u1.unwrap()), Undone::TooLate);
    assert_eq!(undo(&mut pc, u2.unwrap()), Undone::TooLate);
    assert_eq!(get(&pc, done).progress, Progress::Doing);
}

#[test]
fn other_changes_made_afterwards_do_not_stop_undoing_a_move_and_stay() {
    let tmp = tempfile::tempdir().unwrap();
    let mut pc = pc(tmp.path());
    let id = add(&mut pc, "a");
    let (_, u) = put(&mut pc, id, Column::Doing);
    pc.db
        .update_task(&id, TaskChange::Title("b".into()))
        .unwrap();
    pc.db.update_task(&id, TaskChange::Urgent(true)).unwrap();
    assert_eq!(undo(&mut pc, u.unwrap()), Undone::Done(vec![id]));
    let task = get(&pc, id);
    assert_eq!(task.progress, Progress::Todo);
    assert_eq!(task.title, "b");
    assert!(task.urgent);
}

#[test]
fn undoing_a_move_out_of_done_is_too_late_if_it_was_completed_again() {
    let tmp = tempfile::tempdir().unwrap();
    let mut pc = pc(tmp.path());
    let id = add(&mut pc, "a");
    put(&mut pc, id, Column::Done);
    let (_, u) = put(&mut pc, id, Column::Doing);
    pc.db.set_task_completed(&id, true, &now()).unwrap();
    assert_eq!(undo(&mut pc, u.unwrap()), Undone::TooLate);

    // Or if its progress was moved on after reopening.
    let other = add(&mut pc, "b");
    put(&mut pc, other, Column::Done);
    let (_, u) = put(&mut pc, other, Column::Doing);
    put(&mut pc, other, Column::Todo);
    assert_eq!(undo(&mut pc, u.unwrap()), Undone::TooLate);
    let task = get(&pc, other);
    assert_eq!((task.completed_at, task.progress), (None, Progress::Todo));
}

#[test]
fn completing_one_that_repeats_gives_a_next_one_to_do_and_undo_removes_it() {
    let tmp = tempfile::tempdir().unwrap();
    let mut pc = pc(tmp.path());
    let id = pc
        .db
        .create_task(
            "daily",
            None,
            Some(Due {
                date: TODAY,
                time: None,
            }),
            Some(daily()),
            TODAY,
        )
        .unwrap()
        .id;
    put(&mut pc, id, Column::Doing);

    let (next, u) = put(&mut pc, id, Column::Done);
    let next = next.unwrap();
    assert_eq!(next.progress, Progress::Todo);
    assert_eq!(next.due.unwrap().date, Date::constant(2027, 3, 11));
    assert_eq!(get(&pc, id).progress, Progress::Doing);

    undo(&mut pc, u.unwrap());
    assert_eq!(pc.db.tasks().unwrap().len(), 1);
    assert_eq!(get(&pc, id).progress, Progress::Doing);
}

#[test]
fn reopening_a_repeating_task_to_another_column_removes_its_untouched_next_one() {
    let tmp = tempfile::tempdir().unwrap();
    let mut pc = pc(tmp.path());
    let id = pc
        .db
        .create_task("daily", None, None, Some(daily()), TODAY)
        .unwrap()
        .id;
    let (next, _) = put(&mut pc, id, Column::Done);
    let next = next.unwrap();
    let (_, u) = put(&mut pc, id, Column::Doing);
    assert_eq!(pc.db.tasks().unwrap().len(), 1);
    assert_eq!(get(&pc, id).progress, Progress::Doing);

    undo(&mut pc, u.unwrap());
    let ids: Vec<TaskId> = pc.db.tasks().unwrap().iter().map(|t| t.id).collect();
    assert!(ids.contains(&next.id) && ids.contains(&id));
    let task = get(&pc, id);
    assert_eq!(task.progress, Progress::Todo);
    assert!(task.completed_at.is_some());
}

#[test]
fn an_unknown_value_reads_as_to_do_and_is_not_overwritten() {
    let tmp = tempfile::tempdir().unwrap();
    let mut pc = pc(tmp.path());
    let id = add(&mut pc, "a");
    pc.db
        .conn
        .execute("UPDATE task SET progress = 'blocked'", [])
        .unwrap();
    assert_eq!(get(&pc, id).progress, Progress::Todo);

    // Reading, other changes and moving to where it reads as being leave it alone.
    pc.db
        .update_task(&id, TaskChange::Note("n".into()))
        .unwrap();
    let before = changes(&pc);
    assert_eq!(put(&mut pc, id, Column::Todo), (None, None));
    assert_eq!(changes(&pc), before);
    assert_eq!(raw_progress(&pc, id), "blocked");

    // Moving it on is a change, and undoing it puts the unknown value back.
    let (_, u) = put(&mut pc, id, Column::Doing);
    assert_eq!(raw_progress(&pc, id), "doing");
    undo(&mut pc, u.unwrap());
    assert_eq!(raw_progress(&pc, id), "blocked");

    // Completing and reopening from the checkbox keeps it too.
    pc.db.set_task_completed(&id, true, &now()).unwrap();
    pc.db.set_task_completed(&id, false, &now()).unwrap();
    assert_eq!(raw_progress(&pc, id), "blocked");
}

#[test]
fn a_completed_task_keeping_an_unknown_value_moves_to_to_do_without_writing_it() {
    let tmp = tempfile::tempdir().unwrap();
    let mut pc = pc(tmp.path());
    let id = add(&mut pc, "a");
    pc.db
        .conn
        .execute("UPDATE task SET progress = 'blocked'", [])
        .unwrap();
    put(&mut pc, id, Column::Done);
    let (_, u) = put(&mut pc, id, Column::Todo);
    assert_eq!(raw_progress(&pc, id), "blocked");
    undo(&mut pc, u.unwrap());
    assert!(get(&pc, id).completed_at.is_some());
    assert_eq!(raw_progress(&pc, id), "blocked");
}

#[test]
fn progress_travels_to_another_computer() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());
    let doing = add(&mut a, "doing");
    let done = add(&mut a, "done");
    put(&mut a, doing, Column::Doing);
    put(&mut a, done, Column::Doing);
    put(&mut a, done, Column::Done);
    a.publish();

    b.sync_from();
    assert_eq!(b.db.tasks().unwrap(), a.db.tasks().unwrap());
    assert_eq!(get(&b, doing).progress, Progress::Doing);
    assert_eq!(get(&b, done).progress, Progress::Doing);
    assert!(get(&b, done).completed_at.is_some());

    // And the other computer can move it on.
    put(&mut b, doing, Column::Todo);
    b.publish();
    a.sync_from();
    assert_eq!(get(&a, doing).progress, Progress::Todo);
}

pub(super) const SCHEMA_7_COLUMNS: &str = "id, title, created_at, updated_at, completed_at, deleted_at, \
     note, due_date, due_time, urgent, important, group_id, position, parent_id, \
     repeat_rule, repeat_from, next_id";

pub(super) fn rows(conn: &Connection, columns: &str) -> Vec<Vec<Value>> {
    let sql = format!("SELECT {columns} FROM task ORDER BY id");
    let mut stmt = conn.prepare(&sql).unwrap();
    let width = stmt.column_count();
    stmt.query_map([], |r| (0..width).map(|i| r.get(i)).collect())
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// A database from the previous version (schema 7) with a pending, a completed, a deleted and
/// a repeating task and a step. Returns its task rows.
pub(super) fn write_schema_7(file: &Path, ws: &Workspace, author: &Device) -> Vec<Vec<Value>> {
    let conn = Connection::open(file).unwrap();
    for sql in &MIGRATIONS[..7] {
        conn.execute_batch(sql).unwrap();
    }
    conn.execute(
        "INSERT INTO workspace_state VALUES (1, ?1, ?2, 0)",
        params![ws.id.to_string(), author.id.to_string()],
    )
    .unwrap();
    record_change(&conn, author).unwrap();
    conn.execute_batch(&format!(
        "INSERT INTO task ({SCHEMA_7_COLUMNS}) VALUES
             ('00000000-0000-7000-8000-000000000001', 'pending', 1, 2, NULL, NULL,
              'a note', '2027-01-09', '21:30', 1, 1, NULL, 1, NULL, NULL, NULL, NULL),
             ('00000000-0000-7000-8000-000000000002', 'done', 2, 3, 3, NULL,
              '', NULL, NULL, 0, 0, NULL, 0, NULL, NULL, NULL, NULL),
             ('00000000-0000-7000-8000-000000000003', 'daily', 3, 4, NULL, NULL,
              '', '2027-01-09', NULL, 0, 0, NULL, 2, NULL, 'FREQ=DAILY;INTERVAL=1', 'due', NULL),
             ('00000000-0000-7000-8000-000000000004', 'step', 4, 5, NULL, NULL,
              '', NULL, NULL, 0, 0, NULL, 0, '00000000-0000-7000-8000-000000000001',
              NULL, NULL, NULL),
             ('00000000-0000-7000-8000-000000000005', 'deleted', 5, 6, NULL, 6,
              '', NULL, NULL, 0, 0, NULL, 0, NULL, NULL, NULL, NULL);
         PRAGMA user_version = 7;"
    ))
    .unwrap();
    rows(&conn, SCHEMA_7_COLUMNS)
}

fn assert_migrated(db: &Database, before: &[Vec<Value>]) {
    assert_eq!(user_version(&db.conn).unwrap(), 8);
    // Not one value of what was there changed, and everything is to do.
    assert_eq!(rows(&db.conn, SCHEMA_7_COLUMNS), before);
    let progress = rows(&db.conn, "progress");
    assert_eq!(progress.len(), before.len());
    assert!(
        progress
            .iter()
            .flatten()
            .all(|v| *v == Value::Text("todo".into()))
    );
    let tasks = db.tasks().unwrap();
    assert_eq!(tasks.len(), 3);
    assert!(tasks.iter().all(|t| t.progress == Progress::Todo));
}

#[test]
fn a_database_from_schema_7_keeps_its_tasks_and_they_are_to_do() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let ws = Workspace::create(&tmp.path().join("ws")).unwrap();
    let author = device("A");
    let dir = workspace_dir(&data, &ws);
    fs::create_dir_all(&dir).unwrap();
    let before = write_schema_7(&dir.join(DB_FILE), &ws, &author);

    let mut db = Database::open(&data, &ws, &author).unwrap();
    assert_migrated(&db, &before);
    // Migrating is not a change of the user's.
    assert_eq!(db.state().unwrap().counters[&author.id], 1);

    let pending = db
        .tasks()
        .unwrap()
        .into_iter()
        .find(|t| t.title == "pending")
        .unwrap();
    db.move_task_to(&pending.id, Column::Doing, &now()).unwrap();
    assert_eq!(db.state().unwrap().counters[&author.id], 2);
}

#[test]
fn loading_a_copy_from_schema_7_migrates_it() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Pc::new(tmp.path(), "B", &tmp.path().join("ws"));
    let old = device("Old");
    let shared = b.ws.root.join("data");
    fs::create_dir_all(&shared).unwrap();
    let before = write_schema_7(&shared.join(format!("{}.db", old.id)), &b.ws, &old);

    b.sync_from();
    assert_migrated(&b.db, &before);
}

#[test]
fn a_copy_from_schema_7_in_a_conflict_is_reviewed_and_loaded() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Pc::new(tmp.path(), "B", &tmp.path().join("ws"));
    add(&mut b, "of B");
    let old = device("Old");
    let shared = b.ws.root.join("data");
    fs::create_dir_all(&shared).unwrap();
    let before = write_schema_7(&shared.join(format!("{}.db", old.id)), &b.ws, &old);

    let arrival = b.check();
    assert!(arrival.problems.is_empty());
    let other = super::scenarios::versions(&arrival.status)
        .iter()
        .position(|v| !v.local)
        .unwrap();
    b.db.adopt(&arrival, other).unwrap();
    assert_migrated(&b.db, &before);
}
