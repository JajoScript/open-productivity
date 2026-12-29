// SPDX-License-Identifier: GPL-3.0-or-later

//! What the review of slice 06 found: several publications and checks at once, copies that
//! are not ours, counters out of range, backups pushed out, names that are not names.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Barrier, mpsc};
use std::thread;
use std::time::Duration;

use super::scenarios::{Pc, synced_pair, value_in, versions};
use super::tests::device;
use super::*;
use crate::storage::sync::lock::Lock;

/// Enough data that copying it takes a while, so overlaps are likely.
fn fill(pc: &mut Pc, values: usize) {
    for n in 0..values {
        pc.db
            .set_setting(&format!("big-{n}"), &"x".repeat(300_000))
            .unwrap();
    }
}

fn is_complete(file: &Path) -> bool {
    match fs::read(file) {
        Ok(bytes) => bytes.starts_with(b"SQLite format 3\0"),
        // Replaced between listing and reading: nothing to complain about.
        Err(_) => true,
    }
}

// A1

#[test]
fn publications_at_the_same_time_never_leave_an_empty_or_damaged_copy() {
    const THREADS: usize = 6;
    let tmp = tempfile::tempdir().unwrap();
    let mut a = Pc::new(tmp.path(), "A", &tmp.path().join("ws"));
    fill(&mut a, 4);
    a.publish();

    let (data, ws, device) = (a.data.clone(), a.ws.clone(), a.device.clone());
    let published = a.published();
    let stop = AtomicBool::new(false);
    // Also on a failure, or the reader would keep the scope from ending.
    struct Stop<'a>(&'a AtomicBool);
    impl Drop for Stop<'_> {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Relaxed);
        }
    }
    thread::scope(|scope| {
        let _stop = Stop(&stop);
        // Whoever looks at the folder meanwhile (another computer) never sees half a copy.
        scope.spawn(|| {
            while !stop.load(Ordering::Relaxed) {
                if let Ok(meta) = fs::metadata(&published) {
                    assert!(meta.len() > 0, "an empty copy was published");
                }
                assert!(is_complete(&published));
            }
        });
        for round in 0..8 {
            a.db.set_setting("k", &round.to_string()).unwrap();
            let barrier = Barrier::new(THREADS);
            thread::scope(|inner| {
                for _ in 0..THREADS {
                    inner.spawn(|| {
                        barrier.wait();
                        publish(&data, &ws, &device).unwrap();
                    });
                }
            });
            let state = review_copy(&published, &ws).ok().unwrap();
            assert_eq!(state, a.db.state().unwrap());
        }
    });
    let names: Vec<_> = fs::read_dir(a.ws.root.join("data")).unwrap().collect();
    assert_eq!(names.len(), 1, "no temporary file is left");
    assert!(!a.db.dir.join("publish").exists());
}

#[test]
fn a_publication_waits_for_the_one_in_progress() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = Pc::new(tmp.path(), "A", &tmp.path().join("ws"));
    a.set("one");
    let held = Lock::wait(&a.db.dir.join("publish.lock")).unwrap();

    let (data, ws, device) = (a.data.clone(), a.ws.clone(), a.device.clone());
    let (done, finished) = mpsc::channel();
    thread::scope(|scope| {
        scope.spawn(|| {
            publish(&data, &ws, &device).unwrap();
            done.send(()).unwrap();
        });
        assert!(
            finished.recv_timeout(Duration::from_millis(150)).is_err(),
            "it did not wait"
        );
        assert!(!a.published().exists());
        drop(held);
        finished.recv_timeout(Duration::from_secs(10)).unwrap();
    });
    assert!(a.published().exists());
}

// M4

#[test]
fn checks_and_loads_at_the_same_time_succeed_or_ask_to_check_again() {
    const THREADS: usize = 5;
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, b) = synced_pair(tmp.path());
    fill(&mut a, 3);
    let (data, ws, device) = (b.data.clone(), b.ws.clone(), b.device.clone());
    for round in 0..6 {
        a.set(&format!("round {round}"));
        a.publish();
        let barrier = Barrier::new(THREADS);
        let loaded: Vec<bool> = thread::scope(|scope| {
            let handles: Vec<_> = (0..THREADS)
                .map(|_| {
                    scope.spawn(|| {
                        let mut db = Database::open(&data, &ws, &device).unwrap();
                        barrier.wait();
                        let arrival = db.check_arrival().unwrap();
                        assert!(arrival.problems.is_empty(), "{:?}", arrival.problems);
                        match &arrival.status {
                            ArrivalStatus::Newer(_) => match db.adopt(&arrival, 0) {
                                Ok(_) => true,
                                Err(DatabaseError::StaleArrival) => false,
                                Err(e) => panic!("{e}"),
                            },
                            // Another one already loaded it.
                            ArrivalStatus::UpToDate => false,
                            other => panic!("{other:?}"),
                        }
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        assert!(loaded.iter().any(|ok| *ok), "round {round}: nobody loaded");
        let db = Database::open(&data, &ws, &device).unwrap();
        assert_eq!(
            db.get_setting("k").unwrap().as_deref(),
            Some(format!("round {round}").as_str())
        );
        assert!(!b.db.dir.join("arrival").exists());
    }
}

#[test]
fn every_check_has_a_folder_of_its_own_that_goes_with_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());
    a.set("A says");
    a.publish();
    let scratch = b.db.dir.join("arrival");
    let first = b.check();
    let second = b.check();
    assert_eq!(fs::read_dir(&scratch).unwrap().count(), 2);
    // The first is out of date, but what it was shown is still there to look at.
    assert!(matches!(
        b.db.adopt(&first, 0),
        Err(DatabaseError::StaleArrival)
    ));
    drop(first);
    assert_eq!(fs::read_dir(&scratch).unwrap().count(), 1);
    b.db.adopt(&second, 0).unwrap();
    assert_eq!(b.get().as_deref(), Some("A says"));
    drop(second);
    assert!(!scratch.exists());
}

#[test]
fn loading_does_not_start_while_another_process_loads_or_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());
    a.set("A says");
    a.publish();
    let arrival = b.check();
    let lock = b.db.dir.join("apply.lock");

    let held = Lock::wait(&lock).unwrap();
    let state = b.db.state().unwrap();
    assert!(matches!(
        b.db.adopt(&arrival, 0),
        Err(DatabaseError::StaleArrival)
    ));
    assert!(matches!(
        b.db.keep_local(&arrival),
        Err(DatabaseError::StaleArrival)
    ));
    assert_eq!(b.db.state().unwrap(), state);
    assert!(b.backups().is_empty());

    // Once it is free the same check still works: nothing changed.
    drop(held);
    b.db.adopt(&arrival, 0).unwrap();
    assert_eq!(b.get().as_deref(), Some("A says"));
    assert!(Lock::try_take(&lock).unwrap().is_some(), "released");
}

#[test]
fn a_change_waits_for_a_load_in_progress() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = Pc::new(tmp.path(), "A", &tmp.path().join("ws"));
    let held = Lock::wait(&a.db.dir.join("apply.lock")).unwrap();

    let (data, ws, device) = (a.data.clone(), a.ws.clone(), a.device.clone());
    let (done, finished) = mpsc::channel();
    thread::scope(|scope| {
        scope.spawn(|| {
            let mut other = Database::open(&data, &ws, &device).unwrap();
            other.set_setting("k", "later").unwrap();
            done.send(()).unwrap();
        });
        assert!(finished.recv_timeout(Duration::from_millis(150)).is_err());
        assert_eq!(a.get(), None);
        drop(held);
        finished.recv_timeout(Duration::from_secs(10)).unwrap();
    });
    a.set("again");
}

#[test]
fn a_publication_does_not_hold_up_changes() {
    // The two locks are separate: `apply` runs in the window's thread and must not wait for
    // a publication, which can take as long as a cloud folder takes.
    let tmp = tempfile::tempdir().unwrap();
    let mut a = Pc::new(tmp.path(), "A", &tmp.path().join("ws"));
    a.set("one");
    let _publishing = Lock::wait(&a.db.dir.join("publish.lock")).unwrap();
    a.set("two");
    assert_eq!(a.get().as_deref(), Some("two"));
}

// M1 and B7

/// A copy of what `pc` has, changed with `sql`.
fn tampered(pc: &Pc, name: &str, sql: &str) -> PathBuf {
    let path = pc.data.join(format!("{name}.db"));
    snapshot(&pc.db.conn, &path).unwrap();
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(sql).unwrap();
    path
}

fn damaged(path: &Path, ws: &Workspace) -> bool {
    matches!(review_copy(path, ws), Err(ReviewFailure::Damaged(_)))
}

#[test]
fn a_copy_that_is_laid_out_differently_is_damaged() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = Pc::new(tmp.path(), "A", &tmp.path().join("ws"));
    a.set("one");
    fs::create_dir_all(&a.data).unwrap();

    let sound = tampered(&a, "sound", "SELECT 1;");
    assert!(review_copy(&sound, &a.ws).is_ok());
    let cases = [
        (
            "trigger",
            "CREATE TRIGGER wipe AFTER INSERT ON setting BEGIN DELETE FROM setting; END;",
        ),
        ("no table", "DROP TABLE setting;"),
        (
            "view",
            "DROP TABLE device; CREATE VIEW device AS SELECT 'a' AS id, 'a' AS name, 1 AS counter;",
        ),
        ("extra column", "ALTER TABLE setting ADD COLUMN extra TEXT;"),
        ("extra index", "CREATE INDEX extra ON setting (updated_at);"),
        ("extra table", "CREATE TABLE extra (x);"),
        ("page size", "PRAGMA page_size = 8192; VACUUM;"),
    ];
    for (name, sql) in cases {
        let path = tampered(&a, name, sql);
        assert!(damaged(&path, &a.ws), "{name} was accepted");
    }
}

#[test]
fn a_copy_with_a_trigger_is_ignored_and_the_local_data_still_works() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());
    a.set("A says");
    let bad = tampered(
        &a,
        "bad",
        "CREATE TRIGGER wipe AFTER INSERT ON setting BEGIN DELETE FROM setting; END;",
    );
    fs::copy(&bad, a.published()).unwrap();

    let arrival = b.check();
    assert_eq!(arrival.status, ArrivalStatus::UpToDate);
    assert_eq!(arrival.problems.len(), 1);
    assert!(matches!(
        arrival.problems[0].kind,
        CopyProblemKind::Damaged(_)
    ));
    b.set("B says");
    assert_eq!(b.get().as_deref(), Some("B says"));
}

// M2

#[test]
fn counters_out_of_range_are_not_accepted_and_the_largest_still_counts() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = Pc::new(tmp.path(), "A", &tmp.path().join("ws"));
    a.set("one");
    fs::create_dir_all(&a.data).unwrap();
    let set = |n: i64| format!("UPDATE device SET counter = {n};");

    for n in [i64::MAX, MAX_COUNTER + 1] {
        let path = tampered(&a, "big", &set(n));
        assert!(damaged(&path, &a.ws), "{n} was accepted");
    }
    let path = tampered(&a, "edge", &set(MAX_COUNTER));
    assert!(review_copy(&path, &a.ws).is_ok());
    // Not even a database that got there some other way stops counting.
    a.db.conn
        .execute("UPDATE device SET counter = ?1", [i64::MAX])
        .unwrap();
    a.set("two");
    assert_eq!(a.get().as_deref(), Some("two"));
    let counter = a.db.state().unwrap().counters[&a.device.id];
    assert!((1..=MAX_COUNTER).contains(&counter));
}

// M3

fn backups_named(pc: &Pc, kind: &str) -> Vec<PathBuf> {
    pc.backups()
        .into_iter()
        .filter(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .contains(&format!("-{kind}-"))
        })
        .collect()
}

#[test]
fn what_a_conflict_discarded_survives_ordinary_loads() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());
    a.set("A says");
    a.publish();
    b.set("B says");
    b.publish();
    let arrival = b.check();
    let other = versions(&arrival.status)
        .iter()
        .position(|v| !v.local)
        .unwrap();
    b.db.adopt(&arrival, other).unwrap();
    drop(arrival);
    let discarded = backups_named(&b, "conflict");
    assert_eq!(discarded.len(), 1);
    assert_eq!(value_in(&discarded[0]).as_deref(), Some("B says"));

    // The result goes to A, and then days of ordinary use.
    b.publish();
    a.sync_from();
    for n in 0..15 {
        a.set(&format!("A {n}"));
        a.publish();
        // B has changes, all of them in A's copy: loaded without asking.
        b.sync_from();
    }
    assert_eq!(backups_named(&b, "load").len(), 10);
    assert_eq!(backups_named(&b, "conflict"), discarded);
    assert_eq!(value_in(&discarded[0]).as_deref(), Some("B says"));
}

#[test]
fn each_kind_keeps_its_last_ten_and_backups_of_other_names_are_never_deleted() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("backups");
    fs::create_dir_all(&dir).unwrap();
    // Made before the kind was in the name, plus things that are not backups at all.
    let others = [
        format!("{:015}-local-x.db", 1),
        format!("{:015}-other-x.db", 2),
        "notes.db".to_string(),
        "0000000000000x1-load-x.db".to_string(),
    ];
    for name in &others {
        fs::write(dir.join(name), "x").unwrap();
    }
    let source = tmp.path().join("source.db");
    fs::write(&source, "x").unwrap();

    let mut batch = backup::Batch::new(dir.clone()).unwrap();
    for n in 0..13 {
        batch
            .add_copy(&source, backup::Kind::Load, &format!("l{n}"))
            .unwrap();
        batch
            .add_copy(&source, backup::Kind::Conflict, &format!("c{n}"))
            .unwrap();
    }
    // Nothing made by the operation is deleted, however many.
    batch.prune();
    assert_eq!(fs::read_dir(&dir).unwrap().count(), others.len() + 26);

    // The next operation prunes each kind separately.
    let mut batch = backup::Batch::new(dir.clone()).unwrap();
    batch
        .add_copy(&source, backup::Kind::Load, "newest")
        .unwrap();
    batch.prune();
    let names: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    let count = |kind: &str| names.iter().filter(|n| n.contains(kind)).count();
    // Ten of each, and the one that looks like a load but has no date is not one of them.
    assert_eq!(count("-load-"), 10 + 1);
    assert_eq!(count("-conflict-"), 10);
    assert!(names.iter().any(|n| n.ends_with("-load-newest.db")));
    for name in &others {
        assert!(dir.join(name).exists(), "{name}");
    }
}

// B1

#[test]
fn a_computer_name_from_a_copy_is_shown_clean_and_short() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("ws");
    let mut a = Pc::new(tmp.path(), "A", &root);
    a.set("one");
    a.publish();

    let hostile = Device {
        id: Uuid::now_v7(),
        name: format!("Evil\n\u{1b}[31m\u{202e}{}", "y".repeat(500)),
    };
    let data = tmp.path().join("data-evil");
    let ws = Workspace::open(&root).unwrap();
    let mut other = Database::open(&data, &ws, &hostile).unwrap();
    let arrival = other.check_arrival().unwrap();
    other.adopt(&arrival, 0).unwrap();
    drop(arrival);
    other.set_setting("k", "two").unwrap();
    publish(&data, &ws, &hostile).unwrap();

    let arrival = a.check();
    let ArrivalStatus::Newer(version) = &arrival.status else {
        panic!("{:?}", arrival.status);
    };
    let name = &version.device.name;
    assert!(name.chars().all(|c| !c.is_control()), "{name:?}");
    assert!(name.starts_with("Evil[31m"));
    assert_eq!(name.chars().count(), 100);
}

#[test]
fn a_name_that_is_only_control_characters_shows_the_id() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());
    let _ = &mut b;
    let hostile = device("\n\t\u{1b}");
    let data = tmp.path().join("data-evil");
    let ws = Workspace::open(&a.ws.root).unwrap();
    let mut other = Database::open(&data, &ws, &hostile).unwrap();
    let arrival = other.check_arrival().unwrap();
    other.adopt(&arrival, 0).unwrap();
    drop(arrival);
    other.set_setting("k", "two").unwrap();
    publish(&data, &ws, &hostile).unwrap();

    let arrival = a.check();
    let ArrivalStatus::Newer(version) = &arrival.status else {
        panic!("{:?}", arrival.status);
    };
    assert_eq!(version.device.name, hostile.id.to_string());
}

// B2

#[test]
fn a_big_copy_is_copied_whole() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    let bytes: Vec<u8> = (0..5_000_003u32).map(|n| (n % 251) as u8).collect();
    fs::write(&source, &bytes).unwrap();
    let mut batch = backup::Batch::new(tmp.path().join("backups")).unwrap();
    let made = batch
        .add_copy(&source, backup::Kind::Conflict, "big")
        .unwrap();
    assert_eq!(fs::read(made).unwrap(), bytes);
}
