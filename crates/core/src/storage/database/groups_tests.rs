// SPDX-License-Identifier: GPL-3.0-or-later

//! Groups and the manual order: the rules, what counts as a change, the migration from the
//! schema without them and what travels to another computer.

use std::fs;

use super::scenarios::{Pc, synced_pair, versions};
use super::tests::{device, now};
use super::*;
use crate::domain::dates::Date;

fn pc(tmp: &Path) -> Pc {
    Pc::new(tmp, "A", &tmp.join("ws"))
}

fn changes(pc: &Pc) -> i64 {
    let state = pc.db.state().unwrap();
    state.counters.get(&pc.device.id).copied().unwrap_or(0)
}

fn add_group(pc: &mut Pc, name: &str, parent: Option<GroupId>) -> GroupId {
    pc.db.add_group(name, parent).unwrap().id
}

fn add(pc: &mut Pc, title: &str, group: Option<GroupId>) -> TaskId {
    pc.db.add_task_in(title, group, None).unwrap().id
}

/// The names under `parent`, checking that they are numbered from 0.
fn names(pc: &Pc, parent: Option<GroupId>) -> Vec<String> {
    let mut groups = pc.db.groups().unwrap();
    groups.retain(|g| g.parent == parent);
    let positions: Vec<i64> = groups.iter().map(|g| g.position).collect();
    assert_eq!(positions, (0..groups.len() as i64).collect::<Vec<_>>());
    groups.into_iter().map(|g| g.name).collect()
}

/// The titles in `group` in manual order, completed ones included, with their positions.
fn ordered(pc: &Pc, group: Option<GroupId>) -> Vec<(String, i64)> {
    let mut tasks = pc.db.tasks().unwrap();
    tasks.retain(|t| t.group == group);
    tasks.sort_by_key(|t| t.position);
    tasks.into_iter().map(|t| (t.title, t.position)).collect()
}

/// `titles` numbered from 0.
fn numbered(titles: &[&str]) -> Vec<(String, i64)> {
    titles.iter().map(|t| t.to_string()).zip(0..).collect()
}

#[test]
fn groups_are_added_after_their_siblings_with_the_name_trimmed() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let home = a.db.add_group("  Home \n", None).unwrap();
    assert_eq!(
        (home.name.as_str(), home.parent, home.position),
        ("Home", None, 0)
    );
    add_group(&mut a, "Work", None);
    add_group(&mut a, "Kitchen", Some(home.id));
    add_group(&mut a, "Office", Some(home.id));
    assert_eq!(changes(&a), 4);
    assert_eq!(names(&a, None), ["Home", "Work"]);
    assert_eq!(names(&a, Some(home.id)), ["Kitchen", "Office"]);
    // The top level comes first.
    let groups = a.db.groups().unwrap();
    assert!(groups[..2].iter().all(|g| g.parent.is_none()));
}

#[test]
fn a_refused_group_change_changes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let home = add_group(&mut a, "Home", None);
    let kitchen = add_group(&mut a, "Kitchen", Some(home));
    let work = add_group(&mut a, "Work", None);
    add_group(&mut a, "KITCHEN", Some(work));
    let gone = add_group(&mut a, "Gone", None);
    a.db.delete_group(gone).unwrap();
    let groups = a.db.groups().unwrap();
    let state = a.db.state().unwrap();

    use GroupError::*;
    let db = &mut a.db;
    for name in ["", " \t\n\u{a0}"] {
        assert!(matches!(db.add_group(name, None), Err(EmptyName)));
        assert!(matches!(db.rename_group(home, name), Err(EmptyName)));
    }
    assert!(matches!(db.add_group(" hOME ", None), Err(DuplicateName)));
    assert!(matches!(
        db.add_group("kitchen", Some(home)),
        Err(DuplicateName)
    ));
    assert!(matches!(db.rename_group(work, "home"), Err(DuplicateName)));
    assert!(matches!(
        db.move_group(kitchen, Some(work), 0),
        Err(DuplicateName)
    ));
    assert!(matches!(db.add_group("x", Some(kitchen)), Err(TooDeep)));
    assert!(matches!(
        db.move_group(work, Some(kitchen), 0),
        Err(TooDeep)
    ));
    assert!(matches!(db.move_group(work, Some(work), 0), Err(TooDeep)));
    assert!(matches!(
        db.move_group(work, Some(home), 0),
        Err(HasSubgroups)
    ));
    assert!(matches!(db.add_group("x", Some(gone)), Err(NotFound)));
    assert!(matches!(db.rename_group(gone, "x"), Err(NotFound)));
    assert!(matches!(db.move_group(gone, None, 0), Err(NotFound)));
    assert!(matches!(
        db.move_group(kitchen, Some(gone), 0),
        Err(NotFound)
    ));
    assert!(matches!(db.delete_group(gone), Err(NotFound)));

    assert_eq!(a.db.groups().unwrap(), groups);
    assert_eq!(a.db.state().unwrap(), state);
}

#[test]
fn a_name_is_only_taken_among_siblings_that_are_not_deleted() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let home = add_group(&mut a, "Home", None);
    add_group(&mut a, "Home", Some(home));
    a.db.delete_group(home).unwrap();
    add_group(&mut a, "home", None);
    assert_eq!(names(&a, None), ["home"]);
}

#[test]
fn renaming_counts_once_and_the_same_name_does_not() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let id = add_group(&mut a, "home", None);
    // Only the case changes: it is not a duplicate of itself.
    assert_eq!(a.db.rename_group(id, " Home ").unwrap().name, "Home");
    assert_eq!(changes(&a), 2);
    assert_eq!(a.db.rename_group(id, "Home").unwrap().name, "Home");
    assert_eq!(changes(&a), 2);
    assert_eq!(names(&a, None), ["Home"]);
}

#[test]
fn moving_groups_renumbers_the_siblings_and_the_same_place_is_not_a_change() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let one = add_group(&mut a, "one", None);
    let two = add_group(&mut a, "two", None);
    let three = add_group(&mut a, "three", None);
    let before = changes(&a);

    a.db.move_group(one, None, 2).unwrap();
    assert_eq!(names(&a, None), ["two", "three", "one"]);
    a.db.move_group(one, None, 0).unwrap();
    assert_eq!(names(&a, None), ["one", "two", "three"]);
    a.db.move_group(one, None, 0).unwrap();
    a.db.move_group(three, None, 2).unwrap();
    a.db.move_group(three, None, 99).unwrap();
    assert_eq!(changes(&a), before + 2);

    // Into another and out again.
    a.db.move_group(two, Some(one), 0).unwrap();
    a.db.move_group(three, Some(one), 0).unwrap();
    assert_eq!(names(&a, None), ["one"]);
    assert_eq!(names(&a, Some(one)), ["three", "two"]);
    a.db.move_group(three, None, 0).unwrap();
    assert_eq!(names(&a, None), ["three", "one"]);
    assert_eq!(names(&a, Some(one)), ["two"]);
    assert_eq!(changes(&a), before + 5);
}

#[test]
fn a_new_task_goes_at_the_end_of_its_group() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let home = add_group(&mut a, "Home", None);
    add(&mut a, "inbox 1", None);
    add(&mut a, "home 1", Some(home));
    add(&mut a, "inbox 2", None);
    let due = Some(Due {
        date: Date::constant(2027, 1, 9),
        time: None,
    });
    let before = changes(&a);
    let task = a.db.add_task_in("home 2", Some(home), due).unwrap();
    assert_eq!((task.group, task.position, task.due), (Some(home), 1, due));
    assert_eq!(changes(&a), before + 1);
    assert_eq!(ordered(&a, None), numbered(&["inbox 1", "inbox 2"]));
    assert_eq!(ordered(&a, Some(home)), numbered(&["home 1", "home 2"]));

    a.db.delete_group(home).unwrap();
    let state = a.db.state().unwrap();
    assert!(matches!(
        a.db.add_task_in("x", Some(home), None),
        Err(TaskError::NotFound)
    ));
    assert_eq!(a.db.state().unwrap(), state);
    assert_eq!(a.db.tasks().unwrap().len(), 4);
}

#[test]
fn moving_tasks_places_them_among_the_pending_ones_and_renumbers() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let home = add_group(&mut a, "Home", None);
    let one = add(&mut a, "one", None);
    let done = add(&mut a, "done", None);
    let two = add(&mut a, "two", None);
    let three = add(&mut a, "three", None);
    add(&mut a, "there", Some(home));
    a.db.set_task_completed(&done, true, &now()).unwrap();
    let before = changes(&a);

    // Index 1 among the pending ones is before "two".
    a.db.move_task(&three, None, Some(1)).unwrap();
    assert_eq!(
        ordered(&a, None),
        numbered(&["one", "done", "three", "two"])
    );
    a.db.move_task(&three, None, Some(0)).unwrap();
    assert_eq!(
        ordered(&a, None),
        numbered(&["three", "one", "done", "two"])
    );
    a.db.move_task(&three, None, None).unwrap();
    assert_eq!(
        ordered(&a, None),
        numbered(&["one", "done", "two", "three"])
    );
    assert_eq!(changes(&a), before + 3);

    let moved = a.db.move_task(&one, Some(home), Some(0)).unwrap();
    assert_eq!((moved.group, moved.position), (Some(home), 0));
    assert_eq!(ordered(&a, None), numbered(&["done", "two", "three"]));
    assert_eq!(ordered(&a, Some(home)), numbered(&["one", "there"]));
    a.db.move_task(&two, Some(home), None).unwrap();
    assert_eq!(ordered(&a, Some(home)), numbered(&["one", "there", "two"]));
    a.db.move_task(&done, Some(home), None).unwrap();
    assert_eq!(ordered(&a, None), numbered(&["three"]));
    assert_eq!(changes(&a), before + 6);
}

#[test]
fn moving_a_task_where_it_is_or_nowhere_is_not_a_change() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let gone = add_group(&mut a, "Gone", None);
    a.db.delete_group(gone).unwrap();
    let one = add(&mut a, "one", None);
    let two = add(&mut a, "two", None);
    let done = add(&mut a, "done", None);
    let deleted = add(&mut a, "deleted", None);
    a.db.set_task_completed(&done, true, &now()).unwrap();
    a.db.delete_task(&deleted).unwrap();
    let tasks = a.db.tasks().unwrap();
    let state = a.db.state().unwrap();

    a.db.move_task(&one, None, Some(0)).unwrap();
    // The last pending one, although a completed one is after it.
    a.db.move_task(&two, None, None).unwrap();
    a.db.move_task(&two, None, Some(1)).unwrap();
    a.db.move_task(&two, None, Some(99)).unwrap();
    a.db.move_task(&done, None, Some(0)).unwrap();
    assert!(matches!(
        a.db.move_task(&deleted, None, None),
        Err(TaskError::NotFound)
    ));
    assert!(matches!(
        a.db.move_task(&one, Some(gone), None),
        Err(TaskError::NotFound)
    ));
    assert_eq!(a.db.tasks().unwrap(), tasks);
    assert_eq!(a.db.state().unwrap(), state);
}

#[test]
fn deleting_a_group_sends_its_tasks_to_the_inbox_in_order() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    add_group(&mut a, "first", None);
    let home = add_group(&mut a, "Home", None);
    let last = add_group(&mut a, "last", None);
    let kitchen = add_group(&mut a, "Kitchen", Some(home));
    let office = add_group(&mut a, "Office", Some(home));
    add(&mut a, "inbox", None);
    add(&mut a, "office", Some(office));
    add(&mut a, "kitchen", Some(kitchen));
    add(&mut a, "home 1", Some(home));
    let done = add(&mut a, "home done", Some(home));
    let second = add(&mut a, "home 2", Some(home));
    add(&mut a, "elsewhere", Some(last));
    a.db.move_task(&second, Some(home), Some(0)).unwrap();
    a.db.set_task_completed(&done, true, &now()).unwrap();
    let before = changes(&a);

    a.db.delete_group(home).unwrap();
    assert_eq!(changes(&a), before + 1);
    assert_eq!(names(&a, None), ["first", "last"]);
    assert_eq!(a.db.groups().unwrap().len(), 2);
    assert_eq!(
        ordered(&a, None),
        numbered(&[
            "inbox",
            "home 2",
            "home 1",
            "home done",
            "kitchen",
            "office"
        ])
    );
    assert_eq!(a.db.tasks().unwrap().len(), 7);

    // A subgroup on its own.
    let top = add_group(&mut a, "Top", None);
    let below = add_group(&mut a, "below", Some(top));
    add_group(&mut a, "stays", Some(top));
    a.db.delete_group(below).unwrap();
    assert_eq!(names(&a, Some(top)), ["stays"]);
}

#[test]
fn deleting_a_group_leaves_no_deleted_task_pointing_at_it() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = pc(tmp.path());
    let home = add_group(&mut a, "Home", None);
    let kitchen = add_group(&mut a, "Kitchen", Some(home));
    for group in [home, kitchen] {
        let gone = add(&mut a, "gone", Some(group));
        a.db.delete_task(&gone).unwrap();
    }
    add(&mut a, "kept", None);
    let rows = |a: &Pc| -> Vec<(Option<String>, i64, i64)> {
        let mut stmt =
            a.db.conn
                .prepare("SELECT group_id, position, updated_at FROM task ORDER BY id")
                .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    let before = rows(&a);
    let counted = changes(&a);
    a.db.delete_group(home).unwrap();
    assert_eq!(changes(&a), counted + 1);
    let after = rows(&a);
    assert!(after.iter().all(|(group, ..)| group.is_none()), "{after:?}");
    // Nothing else of them moves, nor of the one that was in the inbox.
    let rest = |rows: &[(Option<String>, i64, i64)]| -> Vec<(i64, i64)> {
        rows.iter().map(|&(_, at, when)| (at, when)).collect()
    };
    assert_eq!(rest(&after), rest(&before));
}

#[test]
fn groups_order_and_moves_travel_to_another_computer() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());
    let home = add_group(&mut a, "Home", None);
    let kitchen = add_group(&mut a, "Kitchen", Some(home));
    add(&mut a, "one", Some(kitchen));
    let two = add(&mut a, "two", None);
    a.publish();
    b.sync_from();
    assert_eq!(b.db.groups().unwrap(), a.db.groups().unwrap());
    assert_eq!(b.db.tasks().unwrap(), a.db.tasks().unwrap());

    b.db.move_task(&two, Some(kitchen), Some(0)).unwrap();
    b.db.move_group(kitchen, None, 0).unwrap();
    b.db.rename_group(home, "House").unwrap();
    b.publish();
    a.sync_from();
    assert_eq!(names(&a, None), ["Kitchen", "House"]);
    assert_eq!(ordered(&a, Some(kitchen)), numbered(&["two", "one"]));

    a.db.delete_group(kitchen).unwrap();
    a.publish();
    b.sync_from();
    assert_eq!(b.db.groups().unwrap(), a.db.groups().unwrap());
    assert_eq!(ordered(&b, None), numbered(&["two", "one"]));
}

/// A database with the schema before groups (version 4). Written in an order that is not the
/// one of creation, with two tasks created at once, a completed one and a deleted one.
fn write_schema_4(file: &Path, ws: &Workspace, author: &Device) {
    let conn = Connection::open(file).unwrap();
    for sql in &MIGRATIONS[..4] {
        conn.execute_batch(sql).unwrap();
    }
    conn.execute(
        "INSERT INTO workspace_state VALUES (1, ?1, ?2, 0)",
        params![ws.id.to_string(), author.id.to_string()],
    )
    .unwrap();
    record_change(&conn, author).unwrap();
    for (n, title, created_at, completed_at, deleted_at) in [
        (4, "third", 2, None, None),
        (3, "second", 1, Some(5), None),
        (2, "first", 1, None, None),
        (1, "deleted", 0, None, Some(6)),
        (5, "fourth", 3, None, None),
    ] {
        conn.execute(
            "INSERT INTO task (id, title, created_at, updated_at, completed_at, deleted_at)
             VALUES (?1, ?2, ?3, ?3, ?4, ?5)",
            params![
                format!("00000000-0000-7000-8000-00000000000{n}"),
                title,
                created_at,
                completed_at,
                deleted_at
            ],
        )
        .unwrap();
    }
    conn.execute_batch("PRAGMA user_version = 4;").unwrap();
}

fn assert_migrated(db: &Database) {
    assert_eq!(user_version(&db.conn).unwrap(), 8);
    assert!(db.groups().unwrap().is_empty());
    let mut tasks = db.tasks().unwrap();
    assert!(tasks.iter().all(|t| t.group.is_none()));
    tasks.sort_by_key(|t| t.position);
    let found: Vec<_> = tasks
        .iter()
        .map(|t| (t.title.as_str(), t.position))
        .collect();
    assert_eq!(
        found,
        [("first", 0), ("second", 1), ("third", 2), ("fourth", 3)]
    );
}

#[test]
fn a_database_from_schema_4_has_its_tasks_in_the_inbox_in_creation_order() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let ws = Workspace::create(&tmp.path().join("ws")).unwrap();
    let author = device("A");
    let dir = workspace_dir(&data, &ws);
    fs::create_dir_all(&dir).unwrap();
    write_schema_4(&dir.join(DB_FILE), &ws, &author);

    let db = Database::open(&data, &ws, &author).unwrap();
    assert_migrated(&db);
    // Migrating is not a change of the user's.
    assert_eq!(db.state().unwrap().counters[&author.id], 1);
}

#[test]
fn loading_a_copy_from_schema_4_migrates_it() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Pc::new(tmp.path(), "B", &tmp.path().join("ws"));
    let old = device("Old");
    let shared = b.ws.root.join("data");
    fs::create_dir_all(&shared).unwrap();
    write_schema_4(&shared.join(format!("{}.db", old.id)), &b.ws, &old);

    b.sync_from();
    assert_migrated(&b.db);
}

#[test]
fn a_copy_from_schema_4_in_a_conflict_is_reviewed_and_loaded() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Pc::new(tmp.path(), "B", &tmp.path().join("ws"));
    add(&mut b, "of B", None);
    let old = device("Old");
    let shared = b.ws.root.join("data");
    fs::create_dir_all(&shared).unwrap();
    write_schema_4(&shared.join(format!("{}.db", old.id)), &b.ws, &old);

    let arrival = b.check();
    assert!(arrival.problems.is_empty());
    let shown = versions(&arrival.status);
    assert_eq!(shown.len(), 2);
    let other = shown.iter().position(|v| !v.local).unwrap();
    b.db.adopt(&arrival, other).unwrap();
    assert_migrated(&b.db);
}
