// SPDX-License-Identifier: GPL-3.0-or-later

//! Tasks: what is kept, what counts as a change and what travels to another computer.

use std::fs;

use super::scenarios::{Pc, synced_pair, versions};
use super::tests::{device, now};
use super::*;
use crate::domain::dates::{Date, Time};
use crate::storage::task::{Due, Task, TaskChange};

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

    a.db.set_task_completed(&two.id, true, &now()).unwrap();
    a.db.set_task_completed(&one.id, true, &now()).unwrap();
    let tasks = a.db.tasks().unwrap();
    // Each group by creation, not by completion.
    assert_eq!(titles(&tasks), ["three", "one", "two"]);
    assert_eq!(tasks[0].completed_at, None);
    assert!(tasks[1].completed_at.is_some() && tasks[2].completed_at.is_some());
    assert_eq!(changes(&a), 5);

    a.db.set_task_completed(&one.id, false, &now()).unwrap();
    assert_eq!(titles(&a.db.tasks().unwrap()), ["one", "three", "two"]);
    assert_eq!(changes(&a), 6);
}

#[test]
fn setting_the_state_a_task_already_has_is_not_a_change() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let task = a.db.add_task("one").unwrap();
    a.db.set_task_completed(&task.id, false, &now()).unwrap();
    assert_eq!(changes(&a), 1);

    a.db.set_task_completed(&task.id, true, &now()).unwrap();
    let done = a.db.tasks().unwrap();
    let state = a.db.state().unwrap();
    a.db.set_task_completed(&task.id, true, &now()).unwrap();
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
        a.db.set_task_completed(&unknown, true, &now()),
        Err(TaskError::NotFound)
    ));

    a.db.conn
        .execute("UPDATE task SET deleted_at = 1", [])
        .unwrap();
    assert!(a.db.tasks().unwrap().is_empty());
    for completed in [true, false] {
        assert!(matches!(
            a.db.set_task_completed(&task.id, completed, &now()),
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
    a.db.set_task_completed(&one.id, true, &now()).unwrap();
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
    assert_eq!(user_version(&db.conn).unwrap(), 7);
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
    a.db.set_task_completed(&one.id, true, &now()).unwrap();
    a.publish();

    b.sync_from();
    assert_eq!(b.db.tasks().unwrap(), a.db.tasks().unwrap());

    b.db.set_task_completed(&one.id, false, &now()).unwrap();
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
    assert_eq!(user_version(&b.db.conn).unwrap(), 7);
    assert_eq!(b.get().as_deref(), Some("from 0.1"));
    assert!(b.db.tasks().unwrap().is_empty());
    b.db.add_task("new").unwrap();
    assert_eq!(titles(&b.db.tasks().unwrap()), ["new"]);
    b.publish();
    // The migration happened in a local copy, not in the folder.
    assert_eq!(fs::read(&copy).unwrap(), before);
}

/// A change and what it does to the task.
type Step = (TaskChange, fn(&mut Task));

fn due(day: i8, time: Option<(i8, i8)>) -> Due {
    Due {
        date: Date::constant(2027, 1, day),
        time: time.map(|(h, m)| Time::constant(h, m, 0, 0)),
    }
}

#[test]
fn every_change_is_saved_and_counted_once() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let added = a.db.add_task("one").unwrap();
    assert_eq!(added.note, "");
    assert_eq!(
        (added.due, added.urgent, added.important),
        (None, false, false)
    );

    let mut expected = added.clone();
    let steps: [Step; 11] = [
        (TaskChange::Title("  two \n".into()), |t| {
            t.title = "two".into()
        }),
        (TaskChange::Note(" first\nsecond\n".into()), |t| {
            t.note = " first\nsecond\n".into()
        }),
        (TaskChange::Due(Some(due(9, None))), |t| {
            t.due = Some(due(9, None))
        }),
        (TaskChange::Due(Some(due(9, Some((21, 30))))), |t| {
            t.due = Some(due(9, Some((21, 30))))
        }),
        (TaskChange::Due(Some(due(10, Some((0, 5))))), |t| {
            t.due = Some(due(10, Some((0, 5))))
        }),
        (TaskChange::Due(Some(due(10, None))), |t| {
            t.due = Some(due(10, None))
        }),
        (TaskChange::Due(None), |t| t.due = None),
        (TaskChange::Urgent(true), |t| t.urgent = true),
        (TaskChange::Important(true), |t| t.important = true),
        (TaskChange::Urgent(false), |t| t.urgent = false),
        (TaskChange::Note(String::new()), |t| t.note.clear()),
    ];
    for (change, apply) in steps {
        apply(&mut expected);
        let before = changes(&a);
        assert_eq!(
            a.db.update_task(&added.id, change.clone()).unwrap(),
            expected
        );
        assert_eq!(a.db.tasks().unwrap(), [expected.clone()], "{change:?}");
        assert_eq!(changes(&a), before + 1, "{change:?}");

        let state = a.db.state().unwrap();
        assert_eq!(a.db.update_task(&added.id, change).unwrap(), expected);
        assert_eq!(a.db.state().unwrap(), state);
    }
}

#[test]
fn a_time_is_kept_to_the_minute() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let id = a.db.add_task("one").unwrap().id;
    let exact = Due {
        time: Some(Time::constant(9, 30, 45, 1)),
        ..due(9, None)
    };
    let saved = a.db.update_task(&id, TaskChange::Due(Some(exact))).unwrap();
    assert_eq!(saved.due, Some(due(9, Some((9, 30)))));
    assert_eq!(a.db.tasks().unwrap(), [saved]);
    a.db.update_task(&id, TaskChange::Due(Some(exact))).unwrap();
    assert_eq!(changes(&a), 2);
}

#[test]
fn an_empty_title_does_not_replace_the_saved_one() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let task = a.db.add_task("one").unwrap();
    for title in ["", "  \t\n"] {
        assert!(matches!(
            a.db.update_task(&task.id, TaskChange::Title(title.into())),
            Err(TaskError::EmptyTitle)
        ));
    }
    assert_eq!(a.db.tasks().unwrap(), [task]);
    assert_eq!(changes(&a), 1);
}

#[test]
fn the_database_refuses_a_time_without_a_date() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let id = a.db.add_task("one").unwrap().id;
    let timed = TaskChange::Due(Some(due(9, Some((9, 0)))));
    a.db.update_task(&id, timed).unwrap();
    for sql in [
        "UPDATE task SET due_date = NULL",
        "INSERT INTO task (id, title, created_at, updated_at, due_time)
         VALUES ('x', 'x', 1, 1, '09:00')",
    ] {
        assert!(a.db.conn.execute(sql, []).is_err(), "{sql}");
    }
}

#[test]
fn a_deleted_task_is_gone_and_cannot_be_changed() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let one = a.db.add_task("one").unwrap();
    let two = a.db.add_task("two").unwrap();
    a.db.delete_task(&one.id).unwrap();
    assert_eq!(a.db.tasks().unwrap(), [two]);
    assert_eq!(changes(&a), 3);
    let marked: i64 =
        a.db.conn
            .query_row(
                "SELECT count(*) FROM task WHERE deleted_at IS NOT NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
    assert_eq!(marked, 1);

    assert!(matches!(
        a.db.delete_task(&one.id),
        Err(TaskError::NotFound)
    ));
    assert!(matches!(
        a.db.set_task_completed(&one.id, true, &now()),
        Err(TaskError::NotFound)
    ));
    for change in [
        TaskChange::Title("one".into()),
        TaskChange::Note("note".into()),
        TaskChange::Due(None),
        TaskChange::Urgent(true),
        TaskChange::Important(false),
    ] {
        assert!(matches!(
            a.db.update_task(&one.id, change),
            Err(TaskError::NotFound)
        ));
    }
    assert_eq!(changes(&a), 3);

    // An id this database never had.
    let mut b = Pc::new(tmp.path(), "B", &tmp.path().join("other"));
    let unknown = b.db.add_task("elsewhere").unwrap().id;
    assert!(matches!(
        a.db.delete_task(&unknown),
        Err(TaskError::NotFound)
    ));
    assert!(matches!(
        a.db.update_task(&unknown, TaskChange::Urgent(true)),
        Err(TaskError::NotFound)
    ));
    assert_eq!(changes(&a), 3);
}

/// A database with the schema of the first tasks (version 3): one pending and one completed.
fn write_schema_3(file: &Path, ws: &Workspace, author: &Device) {
    write_0_1(file, ws, author);
    let conn = Connection::open(file).unwrap();
    conn.execute_batch(MIGRATIONS[2]).unwrap();
    conn.execute_batch(
        "INSERT INTO task VALUES
             ('00000000-0000-7000-8000-000000000001', 'pending', 1, 1, NULL, NULL),
             ('00000000-0000-7000-8000-000000000002', 'done', 2, 3, 3, NULL);
         PRAGMA user_version = 3;",
    )
    .unwrap();
}

fn assert_migrated_tasks(tasks: &[Task]) {
    assert_eq!(titles(tasks), ["pending", "done"]);
    assert_eq!(
        (tasks[0].completed_at, tasks[1].completed_at),
        (None, Some(3))
    );
    for task in tasks {
        assert_eq!(task.note, "");
        assert_eq!(
            (task.due, task.urgent, task.important),
            (None, false, false)
        );
    }
}

#[test]
fn a_database_from_schema_3_keeps_its_tasks() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let ws = Workspace::create(&tmp.path().join("ws")).unwrap();
    let author = device("A");
    let dir = workspace_dir(&data, &ws);
    fs::create_dir_all(&dir).unwrap();
    write_schema_3(&dir.join(DB_FILE), &ws, &author);

    let db = Database::open(&data, &ws, &author).unwrap();
    assert_eq!(user_version(&db.conn).unwrap(), 7);
    assert_migrated_tasks(&db.tasks().unwrap());
    assert_eq!(db.state().unwrap().counters[&author.id], 1);
}

#[test]
fn loading_a_copy_from_schema_3_migrates_it() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Pc::new(tmp.path(), "B", &tmp.path().join("ws"));
    let old = device("Old");
    let shared = b.ws.root.join("data");
    fs::create_dir_all(&shared).unwrap();
    let copy = shared.join(format!("{}.db", old.id));
    write_schema_3(&copy, &b.ws, &old);

    b.sync_from();
    assert_eq!(user_version(&b.db.conn).unwrap(), 7);
    assert_migrated_tasks(&b.db.tasks().unwrap());
}

#[test]
fn task_details_and_deletion_travel_to_another_computer() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());
    let kept = a.db.add_task("kept").unwrap().id;
    let removed = a.db.add_task("removed").unwrap().id;
    for change in [
        TaskChange::Note("two\nlines".into()),
        TaskChange::Due(Some(due(9, Some((21, 30))))),
        TaskChange::Urgent(true),
        TaskChange::Important(true),
    ] {
        a.db.update_task(&kept, change).unwrap();
    }
    a.publish();
    b.sync_from();
    assert_eq!(b.db.tasks().unwrap(), a.db.tasks().unwrap());

    b.db.delete_task(&removed).unwrap();
    b.publish();
    a.sync_from();
    let tasks = a.db.tasks().unwrap();
    assert_eq!(tasks, b.db.tasks().unwrap());
    assert_eq!(titles(&tasks), ["kept"]);
    assert_eq!(tasks[0].note, "two\nlines");
    assert_eq!(tasks[0].due, Some(due(9, Some((21, 30)))));
    assert!(tasks[0].urgent && tasks[0].important);
}

#[test]
fn deleting_a_task_on_one_computer_and_editing_it_on_another_is_a_conflict() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());
    let id = a.db.add_task("one").unwrap().id;
    a.publish();
    b.sync_from();

    a.db.delete_task(&id).unwrap();
    b.db.update_task(&id, TaskChange::Title("edited".into()))
        .unwrap();
    a.publish();

    let arrival = b.check();
    let shown = versions(&arrival.status);
    assert_eq!(shown.len(), 2);
    assert!(shown.iter().any(|v| v.device == a.device && !v.local));
    // Nothing is taken until the person chooses.
    assert_eq!(titles(&b.db.tasks().unwrap()), ["edited"]);
    let other = shown.iter().position(|v| !v.local).unwrap();
    b.db.adopt(&arrival, other).unwrap();
    assert!(b.db.tasks().unwrap().is_empty());
}

#[test]
fn a_date_or_time_that_cannot_be_read_is_left_out_and_the_list_is_read() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    for title in ["date", "time", "fine"] {
        let id = a.db.add_task(title).unwrap().id;
        let change = TaskChange::Due(Some(due(9, Some((21, 30)))));
        a.db.update_task(&id, change).unwrap();
    }
    a.db.conn
        .execute_batch(
            "UPDATE task SET due_date = 'x' WHERE title = 'date';
             UPDATE task SET due_time = '25:99' WHERE title = 'time';",
        )
        .unwrap();
    let state = a.db.state().unwrap();

    let tasks = a.db.tasks().unwrap();
    assert_eq!(titles(&tasks), ["date", "time", "fine"]);
    let dues: Vec<_> = tasks.iter().map(|t| t.due).collect();
    assert_eq!(
        dues,
        [None, Some(due(9, None)), Some(due(9, Some((21, 30))))]
    );
    // Reading writes nothing.
    assert_eq!(a.db.state().unwrap(), state);
    let kept: String =
        a.db.conn
            .query_row("SELECT due_date FROM task WHERE title = 'date'", [], |r| {
                r.get(0)
            })
            .unwrap();
    assert_eq!(kept, "x");
}

#[test]
fn rescheduling_keeps_each_time_and_counts_one_change() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let mut ids = Vec::new();
    for (title, before) in [
        ("timed", Some(due(9, Some((21, 30))))),
        ("untimed", Some(due(8, None))),
        ("already there", Some(due(12, Some((7, 0))))),
        ("no date", None),
    ] {
        let id = a.db.add_task(title).unwrap().id;
        a.db.update_task(&id, TaskChange::Due(before)).unwrap();
        ids.push(id);
    }
    let date = due(12, None).date;
    let before = changes(&a);

    let (saved, _) = a.db.reschedule(&ids, date).unwrap();
    assert_eq!(a.db.tasks().unwrap(), saved);
    let dues: Vec<_> = saved.iter().map(|t| t.due).collect();
    assert_eq!(
        dues,
        [
            Some(due(12, Some((21, 30)))),
            Some(due(12, None)),
            Some(due(12, Some((7, 0)))),
            Some(due(12, None)),
        ]
    );
    assert_eq!(changes(&a), before + 1);

    let state = a.db.state().unwrap();
    assert_eq!(a.db.reschedule(&ids, date).unwrap().0, saved);
    assert!(a.db.reschedule(&[], date).unwrap().0.is_empty());
    assert_eq!(a.db.state().unwrap(), state);
}

#[test]
fn rescheduling_a_missing_or_deleted_task_changes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let kept = a.db.add_task("kept").unwrap().id;
    let deleted = a.db.add_task("deleted").unwrap().id;
    a.db.delete_task(&deleted).unwrap();
    let mut b = Pc::new(tmp.path(), "B", &tmp.path().join("other"));
    let unknown = b.db.add_task("elsewhere").unwrap().id;
    let tasks = a.db.tasks().unwrap();
    let state = a.db.state().unwrap();

    for missing in [deleted, unknown] {
        assert!(matches!(
            a.db.reschedule(&[kept, missing], due(12, None).date),
            Err(TaskError::NotFound)
        ));
    }
    assert_eq!(a.db.tasks().unwrap(), tasks);
    assert_eq!(a.db.state().unwrap(), state);
}

#[test]
fn rescheduled_tasks_travel_to_another_computer() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());
    let id = a.db.add_task("one").unwrap().id;
    let timed = TaskChange::Due(Some(due(9, Some((21, 30)))));
    a.db.update_task(&id, timed).unwrap();
    a.publish();
    b.sync_from();

    a.db.reschedule(&[id], due(12, None).date).unwrap();
    a.publish();
    b.sync_from();
    assert_eq!(b.db.tasks().unwrap()[0].due, Some(due(12, Some((21, 30)))));
}

#[test]
fn a_task_added_with_a_date_is_one_change() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let date = Date::constant(2027, 1, 9);
    let due = Some(Due { date, time: None });
    let task = a.db.add_task_in(" milk ", None, due).unwrap();
    assert_eq!(task.title, "milk");
    assert_eq!(task.due, due);
    assert_eq!(changes(&a), 1);
    assert_eq!(a.db.tasks().unwrap(), vec![task]);
}
