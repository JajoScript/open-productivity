// SPDX-License-Identifier: GPL-3.0-or-later

//! Tasks: what is kept, what counts as a change and what travels to another computer.

use std::fs;

use super::scenarios::{Pc, synced_pair};
use super::tests::device;
use super::*;
use crate::task::Task;

fn pc(tmp: &Path) -> Pc {
    Pc::new(tmp, "A", &tmp.join("ws"))
}

fn titles(tasks: &[Task]) -> Vec<&str> {
    tasks.iter().map(|t| t.title.as_str()).collect()
}

fn changes(pc: &Pc) -> i64 {
    let state = pc.db.state().unwrap();
    state.counters.get(&pc.device.id).copied().unwrap_or(0)
}

#[test]
fn tasks_are_listed_pending_first_and_a_reopened_one_goes_back_to_its_place() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    assert!(a.db.tasks().unwrap().is_empty());
    let one = a.db.add_task("one").unwrap();
    let two = a.db.add_task("two").unwrap();
    a.db.add_task("three").unwrap();
    assert!(one.created_at > 0);
    assert_eq!(one.completed_at, None);
    assert_eq!(a.db.tasks().unwrap()[0], one);
    assert_eq!(changes(&a), 3);

    a.db.set_task_completed(&two.id, true).unwrap();
    a.db.set_task_completed(&one.id, true).unwrap();
    let tasks = a.db.tasks().unwrap();
    // Each group by creation, not by completion.
    assert_eq!(titles(&tasks), ["three", "one", "two"]);
    assert_eq!(tasks[0].completed_at, None);
    assert!(tasks[1].completed_at.is_some() && tasks[2].completed_at.is_some());
    assert_eq!(changes(&a), 5);

    a.db.set_task_completed(&one.id, false).unwrap();
    assert_eq!(titles(&a.db.tasks().unwrap()), ["one", "three", "two"]);
    assert_eq!(changes(&a), 6);
}

#[test]
fn setting_the_state_a_task_already_has_is_not_a_change() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let task = a.db.add_task("one").unwrap();
    a.db.set_task_completed(&task.id, false).unwrap();
    assert_eq!(changes(&a), 1);

    a.db.set_task_completed(&task.id, true).unwrap();
    let done = a.db.tasks().unwrap();
    let state = a.db.state().unwrap();
    a.db.set_task_completed(&task.id, true).unwrap();
    assert_eq!(a.db.tasks().unwrap(), done);
    assert_eq!(a.db.state().unwrap(), state);
}

#[test]
fn tasks_created_at_the_same_time_are_listed_by_id() {
    let tmp = tempfile::tempdir().unwrap();
    let a = pc(tmp.path());
    // Written in the opposite order of their ids, which is not the one they are listed in.
    for (last, title) in [(3, "three"), (2, "two"), (1, "one")] {
        a.db.conn
            .execute(
                "INSERT INTO task (id, title, created_at, updated_at) VALUES (?1, ?2, 1, 1)",
                params![format!("00000000-0000-7000-8000-00000000000{last}"), title],
            )
            .unwrap();
    }
    assert_eq!(titles(&a.db.tasks().unwrap()), ["one", "two", "three"]);
}

#[test]
fn a_title_is_trimmed_and_an_empty_one_creates_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    assert_eq!(a.db.add_task("  milk \n").unwrap().title, "milk");
    assert_eq!(titles(&a.db.tasks().unwrap()), ["milk"]);
    for title in ["", "   ", "\t\n\u{a0}"] {
        assert!(matches!(a.db.add_task(title), Err(TaskError::EmptyTitle)));
    }
    assert_eq!(a.db.tasks().unwrap().len(), 1);
    assert_eq!(changes(&a), 1);
}

#[test]
fn a_task_that_does_not_exist_or_was_deleted_cannot_be_completed() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let task = a.db.add_task("one").unwrap();
    // Another database gives an id that this one does not have.
    let mut b = Pc::new(tmp.path(), "B", &tmp.path().join("other"));
    let unknown = b.db.add_task("elsewhere").unwrap().id;
    assert!(matches!(
        a.db.set_task_completed(&unknown, true),
        Err(TaskError::NotFound)
    ));

    a.db.conn
        .execute("UPDATE task SET deleted_at = 1", [])
        .unwrap();
    assert!(a.db.tasks().unwrap().is_empty());
    for completed in [true, false] {
        assert!(matches!(
            a.db.set_task_completed(&task.id, completed),
            Err(TaskError::NotFound)
        ));
    }
    assert_eq!(changes(&a), 1);
}

#[test]
fn tasks_and_their_state_survive_reopening() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let one = a.db.add_task("one").unwrap();
    a.db.add_task("two").unwrap();
    a.db.set_task_completed(&one.id, true).unwrap();
    let tasks = a.db.tasks().unwrap();
    drop(a.db);
    let db = Database::open(&a.data, &a.ws, &a.device).unwrap();
    assert_eq!(db.tasks().unwrap(), tasks);
}

/// A database with the schema of version 0.1 and one setting, as that version left it.
fn write_0_1(file: &Path, ws: &Workspace, author: &Device) {
    let conn = Connection::open(file).unwrap();
    conn.execute_batch(MIGRATIONS[0]).unwrap();
    conn.execute_batch(MIGRATIONS[1]).unwrap();
    conn.execute_batch("INSERT INTO setting VALUES ('k', 'from 0.1', 1); PRAGMA user_version = 2;")
        .unwrap();
    conn.execute(
        "INSERT INTO workspace_state VALUES (1, ?1, ?2, 0)",
        params![ws.id.to_string(), author.id.to_string()],
    )
    .unwrap();
    record_change(&conn, author).unwrap();
}

#[test]
fn a_database_from_0_1_is_migrated_and_keeps_its_settings() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let ws = Workspace::create(&tmp.path().join("ws")).unwrap();
    let author = device("A");
    let dir = workspace_dir(&data, &ws);
    fs::create_dir_all(&dir).unwrap();
    write_0_1(&dir.join(DB_FILE), &ws, &author);

    let db = Database::open(&data, &ws, &author).unwrap();
    assert_eq!(user_version(&db.conn).unwrap(), 3);
    assert_eq!(db.get_setting("k").unwrap().as_deref(), Some("from 0.1"));
    assert!(db.tasks().unwrap().is_empty());
    // Migrating is not a change of the user's.
    assert_eq!(db.state().unwrap().counters[&author.id], 1);
}

#[test]
fn tasks_travel_to_another_computer_with_their_state() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());
    let one = a.db.add_task("one").unwrap();
    a.db.add_task("two").unwrap();
    a.db.set_task_completed(&one.id, true).unwrap();
    a.publish();

    b.sync_from();
    assert_eq!(b.db.tasks().unwrap(), a.db.tasks().unwrap());

    b.db.set_task_completed(&one.id, false).unwrap();
    b.publish();
    a.sync_from();
    assert_eq!(a.db.tasks().unwrap(), b.db.tasks().unwrap());
    assert_eq!(a.db.tasks().unwrap()[0].completed_at, None);
}

#[test]
fn loading_a_copy_from_0_1_leaves_the_new_schema() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Pc::new(tmp.path(), "B", &tmp.path().join("ws"));
    let old = device("Old");
    let shared = b.ws.root.join("data");
    fs::create_dir_all(&shared).unwrap();
    let copy = shared.join(format!("{}.db", old.id));
    write_0_1(&copy, &b.ws, &old);
    let before = fs::read(&copy).unwrap();

    b.sync_from();
    assert_eq!(user_version(&b.db.conn).unwrap(), 3);
    assert_eq!(b.get().as_deref(), Some("from 0.1"));
    assert!(b.db.tasks().unwrap().is_empty());
    b.db.add_task("new").unwrap();
    assert_eq!(titles(&b.db.tasks().unwrap()), ["new"]);
    b.publish();
    // The migration happened in a local copy, not in the folder.
    assert_eq!(fs::read(&copy).unwrap(), before);
}
