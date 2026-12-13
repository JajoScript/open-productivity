// SPDX-License-Identifier: GPL-3.0-or-later

//! Several computers on one workspace folder, each with its own local data folder.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::tests::{device, legacy_database};
use super::*;

pub(super) struct Pc {
    pub(super) data: PathBuf,
    pub(super) device: Device,
    pub(super) ws: Workspace,
    pub(super) db: Database,
}

impl Pc {
    /// A computer that opens the workspace folder `root` (creating the workspace if needed).
    pub(super) fn new(tmp: &Path, name: &str, root: &Path) -> Pc {
        let data = tmp.join(format!("data-{name}"));
        let ws = Workspace::create(root).unwrap();
        let device = device(name);
        let db = Database::open(&data, &ws, &device).unwrap();
        Pc {
            data,
            device,
            ws,
            db,
        }
    }

    pub(super) fn set(&mut self, value: &str) {
        self.db.set_setting("k", value).unwrap();
    }

    pub(super) fn get(&self) -> Option<String> {
        self.db.get_setting("k").unwrap()
    }

    pub(super) fn publish(&self) {
        publish(&self.data, &self.ws, &self.device).unwrap();
    }

    pub(super) fn check(&mut self) -> Arrival {
        self.db.check_arrival().unwrap()
    }

    /// Opens the folder, takes what is there, as a user would.
    pub(super) fn sync_from(&mut self) {
        let arrival = self.check();
        assert!(matches!(arrival.status, ArrivalStatus::Newer(_)));
        self.db.adopt(&arrival, 0).unwrap();
    }

    pub(super) fn published(&self) -> PathBuf {
        self.ws
            .root
            .join("data")
            .join(format!("{}.db", self.device.id))
    }

    pub(super) fn backups(&self) -> Vec<PathBuf> {
        let mut files: Vec<PathBuf> = match fs::read_dir(self.db.dir.join("backups")) {
            Ok(entries) => entries.map(|e| e.unwrap().path()).collect(),
            Err(_) => Vec::new(),
        };
        files.sort();
        files
    }
}

/// The value saved under "k" in a backup, read like any database.
pub(super) fn value_in(file: &Path) -> Option<String> {
    let conn = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    conn.query_row("SELECT value FROM setting WHERE key = 'k'", [], |r| {
        r.get(0)
    })
    .optional()
    .unwrap()
}

fn backup_values(pc: &Pc) -> Vec<Option<String>> {
    pc.backups().iter().map(|f| value_in(f)).collect()
}

fn snapshot_dir(dir: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    fn walk(dir: &Path, out: &mut BTreeMap<PathBuf, Option<Vec<u8>>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                out.insert(path.clone(), None);
                walk(&path, out);
            } else {
                out.insert(path.clone(), Some(fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, &mut out);
    out
}

pub(super) fn versions(status: &ArrivalStatus) -> &[Version] {
    match status {
        ArrivalStatus::Conflict(v) => v,
        other => panic!("not a conflict: {other:?}"),
    }
}

/// Two computers that have the same data, as after a round trip.
pub(super) fn synced_pair(tmp: &Path) -> (Pc, Pc) {
    let root = tmp.join("ws");
    let mut a = Pc::new(tmp, "A", &root);
    a.set("base");
    a.publish();
    let mut b = Pc::new(tmp, "B", &root);
    b.sync_from();
    assert_eq!(b.get().as_deref(), Some("base"));
    (a, b)
}

#[test]
fn a_new_computer_recovers_everything_and_it_goes_back_and_forth() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());

    b.set("from B");
    b.publish();
    let arrival = a.check();
    match &arrival.status {
        ArrivalStatus::Newer(v) => {
            assert_eq!(v.device, b.device);
            assert!(!v.local);
            assert!(v.changed_at > 0);
        }
        other => panic!("{other:?}"),
    }
    a.db.adopt(&arrival, 0).unwrap();
    assert_eq!(a.get().as_deref(), Some("from B"));

    // Both are now up to date, and nothing needs publishing.
    for pc in [&mut a, &mut b] {
        let arrival = pc.check();
        assert_eq!(arrival.status, ArrivalStatus::UpToDate);
        assert!(arrival.problems.is_empty());
        assert!(!arrival.needs_publish);
    }

    // A's changes still count after loading B's version.
    a.set("from A again");
    a.publish();
    b.sync_from();
    assert_eq!(b.get().as_deref(), Some("from A again"));
}

#[test]
fn choosing_the_local_version_keeps_the_other_as_a_backup_and_the_other_computer_follows() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());
    a.set("A says");
    a.publish();
    b.set("B says");
    b.publish();

    let arrival = b.check();
    let shown = versions(&arrival.status);
    assert_eq!(shown.len(), 2);
    assert_eq!(shown.iter().filter(|v| v.local).count(), 1);
    assert!(shown.iter().any(|v| v.device == a.device && !v.local));
    let local = shown.iter().position(|v| v.local).unwrap();
    b.db.adopt(&arrival, local).unwrap();

    assert_eq!(b.get().as_deref(), Some("B says"));
    assert_eq!(backup_values(&b), [Some("A says".to_string())]);
    assert!(b.check().needs_publish);
    b.publish();

    let arrival = a.check();
    assert!(matches!(arrival.status, ArrivalStatus::Newer(_)));
    a.db.adopt(&arrival, 0).unwrap();
    assert_eq!(a.get().as_deref(), Some("B says"));
    assert_eq!(a.check().status, ArrivalStatus::UpToDate);
}

#[test]
fn choosing_the_other_version_backs_up_the_local_one() {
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
    let backup = b.db.adopt(&arrival, other).unwrap().unwrap();
    assert_eq!(value_in(&backup).as_deref(), Some("B says"));
    assert_eq!(b.get().as_deref(), Some("A says"));
    assert_eq!(backup_values(&b), [Some("B says".to_string())]);

    // Resolving counts as a change: it has to be published, and A receives it as newer.
    assert!(b.check().needs_publish);
    b.publish();
    let arrival = a.check();
    assert!(matches!(arrival.status, ArrivalStatus::Newer(_)));
}

#[test]
fn both_computers_resolving_the_same_conflict_separately_conflict_again() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());
    a.set("A says");
    a.publish();
    b.set("B says");
    b.publish();

    let for_a = a.check();
    let for_b = b.check();
    a.db.keep_local(&for_a).unwrap();
    b.db.keep_local(&for_b).unwrap();
    a.publish();
    b.publish();

    let arrival = a.check();
    assert_eq!(versions(&arrival.status).len(), 2);
    assert_eq!(versions(&b.check().status).len(), 2);
}

#[test]
fn three_computers_that_changed_separately() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("ws");
    let (mut a, mut b) = synced_pair(tmp.path());
    let mut c = Pc::new(tmp.path(), "C", &root);
    c.sync_from();
    a.set("A says");
    b.set("B says");
    c.set("C says");
    for pc in [&a, &b, &c] {
        pc.publish();
    }

    // A has its own copy, which every other copy contains or conflicts with: the local one
    // is not shown because B's contains it.
    let arrival = a.check();
    let shown = versions(&arrival.status);
    assert_eq!(shown.len(), 3);
    assert_eq!(shown.iter().filter(|v| v.local).count(), 1);

    // A new computer sees all of them and none is local.
    let mut d = Pc::new(tmp.path(), "D", &root);
    let arrival = d.check();
    let shown = versions(&arrival.status);
    assert_eq!(shown.len(), 3);
    assert!(shown.iter().all(|v| !v.local));
    let b_at = shown.iter().position(|v| v.device == b.device).unwrap();
    d.db.adopt(&arrival, b_at).unwrap();
    assert_eq!(d.get().as_deref(), Some("B says"));
    let mut saved = backup_values(&d);
    saved.sort();
    assert_eq!(
        saved,
        [Some("A says".to_string()), Some("C says".to_string())]
    );
    // The local data was empty, so it needed no backup of its own.
}

#[test]
fn a_new_computer_with_two_conflicting_copies_does_not_show_the_local_one() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());
    a.set("A says");
    b.set("B says");
    a.publish();
    b.publish();
    let mut c = Pc::new(tmp.path(), "C", &tmp.path().join("ws"));
    let arrival = c.check();
    assert_eq!(versions(&arrival.status).len(), 2);
    assert!(versions(&arrival.status).iter().all(|v| !v.local));
    assert!(matches!(
        c.db.keep_local(&arrival),
        Err(DatabaseError::InvalidChoice)
    ));
    assert_eq!(c.get(), None);
}

#[test]
fn an_older_database_with_data_conflicts_with_another_computers_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("ws");
    let mut a = Pc::new(tmp.path(), "A", &root);
    a.set("from A");
    a.publish();

    let data = tmp.path().join("data-old");
    legacy_database(&data, &a.ws);
    let device = device("Old");
    let mut db = Database::open(&data, &a.ws, &device).unwrap();
    let arrival = db.check_arrival().unwrap();
    assert_eq!(versions(&arrival.status).len(), 2);
    assert!(arrival.needs_publish);
    assert_eq!(
        db.get_setting("week.first_day").unwrap().as_deref(),
        Some("friday")
    );
}

/// Writes `bytes` as the copy of an unrelated computer.
fn plant(root: &Path, bytes: &[u8]) -> Uuid {
    let id = Uuid::now_v7();
    fs::create_dir_all(root.join("data")).unwrap();
    fs::write(root.join("data").join(format!("{id}.db")), bytes).unwrap();
    id
}

#[test]
fn bad_copies_are_reported_and_a_good_one_is_still_found() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());
    a.set("A later");
    a.publish();
    let root = a.ws.root.clone();
    let good = fs::read(a.published()).unwrap();

    let empty = plant(&root, b"");
    let half = plant(&root, &good[..good.len() / 2]);
    let mut header = good.clone();
    header[..16].fill(b'x');
    let header = plant(&root, &header);
    let mut page = good.clone();
    page[4096..8192].fill(0xff);
    let page = plant(&root, &page);
    let text = plant(&root, b"this is not sqlite at all");

    // A copy from a newer version of the application.
    let newer_file = tmp.path().join("newer.db");
    fs::write(&newer_file, &good).unwrap();
    Connection::open(&newer_file)
        .unwrap()
        .execute_batch("PRAGMA journal_mode = DELETE; PRAGMA user_version = 99;")
        .unwrap();
    let newer = plant(&root, &fs::read(&newer_file).unwrap());

    // A copy of another workspace.
    let other_ws = Workspace::create(&tmp.path().join("other")).unwrap();
    let other_pc = Pc {
        data: tmp.path().join("data-other"),
        device: device("Other"),
        db: Database::open(&tmp.path().join("data-other"), &other_ws, &device("Other")).unwrap(),
        ws: other_ws,
    };
    let mut other_pc = other_pc;
    other_pc.set("x");
    other_pc.publish();
    let foreign = plant(&root, &fs::read(other_pc.published()).unwrap());

    // Files that are not copies are ignored.
    fs::write(root.join("data").join("notes.txt"), "hi").unwrap();
    fs::write(root.join("data").join("x.db"), "hi").unwrap();
    fs::write(
        root.join("data")
            .join(format!("{}.db", Uuid::now_v7()).to_uppercase()),
        "hi",
    )
    .unwrap();

    b.set("local only");
    let before = b.get();
    let arrival = b.check();
    let kind = |id: Uuid| {
        arrival
            .problems
            .iter()
            .find(|p| p.device_id == id)
            .unwrap_or_else(|| panic!("no problem for {id}"))
            .kind
            .clone()
    };
    assert!(matches!(kind(empty), CopyProblemKind::Damaged(_)));
    assert!(matches!(kind(half), CopyProblemKind::Damaged(_)));
    assert!(matches!(kind(header), CopyProblemKind::Damaged(_)));
    assert!(matches!(kind(page), CopyProblemKind::Damaged(_)));
    assert!(matches!(kind(text), CopyProblemKind::Damaged(_)));
    assert_eq!(kind(newer), CopyProblemKind::NewerSchema { found: 99 });
    assert_eq!(kind(foreign), CopyProblemKind::OtherWorkspace);
    assert_eq!(arrival.problems.len(), 7);
    // The good copy of A is a conflict with B's own change, and the local data is untouched.
    assert_eq!(versions(&arrival.status).len(), 2);
    assert_eq!(b.get(), before);
}

#[test]
fn the_copy_that_was_checked_is_the_one_loaded() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());
    a.set("checked");
    a.publish();
    let arrival = b.check();
    assert!(matches!(arrival.status, ArrivalStatus::Newer(_)));

    // The folder changes after the check: a newer copy, then garbage.
    a.set("changed later");
    a.publish();
    fs::write(a.published(), b"garbage").unwrap();
    b.db.adopt(&arrival, 0).unwrap();
    assert_eq!(b.get().as_deref(), Some("checked"));
}

#[test]
fn if_the_local_data_changed_nothing_is_loaded() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());
    a.set("A says");
    a.publish();
    let arrival = b.check();
    b.set("B changed meanwhile");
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
    assert_eq!(b.get().as_deref(), Some("B changed meanwhile"));
    assert!(b.backups().is_empty());
}

#[test]
fn a_check_can_only_be_used_once_and_only_the_latest() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());
    a.set("A says");
    a.publish();
    let old = b.check();
    let latest = b.check();
    assert!(matches!(
        b.db.adopt(&old, 0),
        Err(DatabaseError::StaleArrival)
    ));
    b.db.adopt(&latest, 0).unwrap();
    assert_eq!(b.get().as_deref(), Some("A says"));
    assert!(matches!(
        b.db.adopt(&latest, 0),
        Err(DatabaseError::StaleArrival)
    ));
}

#[test]
fn invalid_choices_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());
    let arrival = b.check();
    assert_eq!(arrival.status, ArrivalStatus::UpToDate);
    assert!(matches!(
        b.db.adopt(&arrival, 0),
        Err(DatabaseError::InvalidChoice)
    ));
    assert!(matches!(
        b.db.keep_local(&arrival),
        Err(DatabaseError::InvalidChoice)
    ));

    a.set("A says");
    a.publish();
    let arrival = b.check();
    assert!(matches!(
        b.db.adopt(&arrival, 1),
        Err(DatabaseError::InvalidChoice)
    ));
    assert!(matches!(
        b.db.keep_local(&arrival),
        Err(DatabaseError::InvalidChoice)
    ));
    b.db.adopt(&arrival, 0).unwrap();
}

#[test]
fn loading_a_newer_version_backs_up_local_changes_only() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());
    a.set("A says");
    a.publish();
    // B has changes of its own that A's version contains (they came from the same line).
    let arrival = b.check();
    assert_eq!(
        b.db.adopt(&arrival, 0).unwrap().map(|p| value_in(&p)),
        Some(Some("base".into()))
    );
    assert_eq!(backup_values(&b), [Some("base".to_string())]);

    // A new computer has nothing to back up.
    let mut c = Pc::new(tmp.path(), "C", &a.ws.root);
    let arrival = c.check();
    assert_eq!(c.db.adopt(&arrival, 0).unwrap(), None);
    assert!(c.backups().is_empty());
}

#[test]
fn after_loading_the_database_is_still_in_wal_with_foreign_keys_and_counts_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());
    a.set("A says");
    a.publish();
    b.sync_from();
    let mode: String =
        b.db.conn
            .pragma_query_value(None, "journal_mode", |r| r.get(0))
            .unwrap();
    assert_eq!(mode, "wal");
    let fk: bool =
        b.db.conn
            .pragma_query_value(None, "foreign_keys", |r| r.get(0))
            .unwrap();
    assert!(fk);
    let before = b.db.state().unwrap();
    b.set("B says");
    let after = b.db.state().unwrap();
    assert_eq!(
        after.counters.get(&b.device.id),
        Some(&(before.counters.get(&b.device.id).copied().unwrap_or(0) + 1))
    );
    // Reopening gives the same data.
    drop(b.db);
    let db = Database::open(&b.data, &b.ws, &b.device).unwrap();
    assert_eq!(db.get_setting("k").unwrap().as_deref(), Some("B says"));
}

#[test]
fn a_failed_backup_replaces_nothing() {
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

    // A file where the backups folder should be.
    let _ = fs::remove_dir_all(b.db.dir.join("backups"));
    fs::write(b.db.dir.join("backups"), "in the way").unwrap();
    let state = b.db.state().unwrap();
    assert!(b.db.adopt(&arrival, other).is_err());
    assert_eq!(b.get().as_deref(), Some("B says"));
    assert_eq!(b.db.state().unwrap(), state);
    let local = versions(&arrival.status)
        .iter()
        .position(|v| v.local)
        .unwrap();
    assert!(b.db.adopt(&arrival, local).is_err());
    assert_eq!(b.db.state().unwrap(), state);

    // Once it can be written, the same check works.
    fs::remove_file(b.db.dir.join("backups")).unwrap();
    b.db.adopt(&arrival, other).unwrap();
    assert_eq!(b.get().as_deref(), Some("A says"));
}

#[test]
fn a_failed_publication_keeps_the_previous_copy_and_creates_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, _b) = synced_pair(tmp.path());
    let previous = fs::read(a.published()).unwrap();
    a.set("changed");

    // `data` is a file now.
    let shared = a.ws.root.join("data");
    let moved = tmp.path().join("data-moved");
    fs::rename(&shared, &moved).unwrap();
    fs::write(&shared, "in the way").unwrap();
    assert!(publish(&a.data, &a.ws, &a.device).is_err());
    assert_eq!(fs::read(&shared).unwrap(), b"in the way");
    assert!(!a.db.dir.join("publish").exists());
    fs::remove_file(&shared).unwrap();
    fs::rename(&moved, &shared).unwrap();
    assert_eq!(fs::read(a.published()).unwrap(), previous);

    // The folder is gone, or is not that workspace.
    let gone = tmp.path().join("gone");
    fs::rename(&a.ws.root, &gone).unwrap();
    assert!(matches!(
        publish(&a.data, &a.ws, &a.device),
        Err(DatabaseError::WorkspaceUnavailable)
    ));
    assert!(!a.ws.root.exists());
    Workspace::create(&a.ws.root).unwrap();
    assert!(matches!(
        publish(&a.data, &a.ws, &a.device),
        Err(DatabaseError::WorkspaceUnavailable)
    ));
    assert_eq!(fs::read_dir(a.ws.root.join("data")).unwrap().count(), 0);
    assert!(!a.db.dir.join("publish").exists());
}

#[test]
fn leftovers_of_interrupted_steps_do_not_get_in_the_way() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut a, mut b) = synced_pair(tmp.path());
    a.set("A says");
    a.publish();

    // Leftovers: a scratch folder with junk, an interrupted publication, a partial backup.
    fs::create_dir_all(b.db.dir.join("arrival")).unwrap();
    fs::write(b.db.dir.join("arrival").join("junk.db"), "junk").unwrap();
    fs::create_dir_all(b.db.dir.join("publish")).unwrap();
    let old_publication = b.db.dir.join("publish").join(format!("{}.db", b.device.id));
    fs::write(&old_publication, "junk").unwrap();
    // Left by processes that died long ago: only what is that old is deleted.
    for junk in [b.db.dir.join("arrival").join("junk.db"), old_publication] {
        let file = fs::File::options().write(true).open(junk).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(2 * 86_400))
            .unwrap();
    }
    fs::create_dir_all(b.db.dir.join("backups")).unwrap();
    fs::write(b.db.dir.join("backups").join(".000-x.db.tmp"), "junk").unwrap();
    let own_tmp =
        a.ws.root
            .join("data")
            .join(format!("{}.{}.tmp", b.device.id, Uuid::now_v7()));
    fs::write(&own_tmp, "junk").unwrap();
    let foreign_tmp =
        a.ws.root
            .join("data")
            .join(format!("{}.{}.tmp", a.device.id, Uuid::now_v7()));
    fs::write(&foreign_tmp, "junk").unwrap();

    // Checking changes nothing in the workspace folder.
    let before = snapshot_dir(&b.ws.root);
    let arrival = b.check();
    assert_eq!(snapshot_dir(&b.ws.root), before);
    assert!(matches!(arrival.status, ArrivalStatus::Newer(_)));
    assert!(arrival.problems.is_empty());
    assert!(!b.db.dir.join("arrival").join("junk.db").exists());

    b.db.adopt(&arrival, 0).unwrap();
    // The scratch folder of a check belongs to it and goes with it.
    drop(arrival);
    b.set("B says");
    b.publish();
    assert!(!own_tmp.exists());
    assert!(
        foreign_tmp.exists(),
        "another computer's files are not touched"
    );
    assert!(!b.db.dir.join("publish").exists());
    assert!(!b.db.dir.join("arrival").exists());
}

#[test]
fn the_published_copy_is_a_single_file_and_nothing_else_is_left() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("ws");
    let mut a = Pc::new(tmp.path(), "A", &root);
    a.set("one");
    a.set("two");
    a.publish();
    a.publish();
    let names: Vec<String> = fs::read_dir(root.join("data"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, [format!("{}.db", a.device.id)]);
    // Rollback-journal mode: bytes 18 and 19 of the header are 1, not 2 (WAL).
    let header = fs::read(a.published()).unwrap();
    assert_eq!(&header[18..20], [1, 1]);
    assert!(a.db.dir.read_dir().unwrap().all(|e| {
        let name = e.unwrap().file_name();
        name != "publish"
    }));
}

#[test]
fn a_database_without_changes_is_not_published() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("ws");
    let a = Pc::new(tmp.path(), "A", &root);
    a.publish();
    assert!(!root.join("data").read_dir().unwrap().any(|_| true));
    assert!(!a.db.dir.join("publish").exists());
}

#[test]
fn needs_publish_follows_the_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("ws");
    let mut a = Pc::new(tmp.path(), "A", &root);
    assert!(!a.check().needs_publish);
    a.set("one");
    assert!(a.check().needs_publish);
    a.publish();
    assert!(!a.check().needs_publish);
    a.set("two");
    assert!(a.check().needs_publish);
    a.publish();

    let mut b = Pc::new(tmp.path(), "B", &root);
    b.sync_from();
    assert!(!b.check().needs_publish);

    // The only copy that contained the local data is damaged.
    fs::write(a.published(), b"damaged").unwrap();
    let arrival = a.check();
    assert!(arrival.needs_publish);
    assert_eq!(arrival.problems.len(), 1);
    // B's copy does not exist yet, so the copy of A is still the only candidate.
    a.publish();
    assert!(!a.check().needs_publish);
}

#[test]
fn a_folder_without_data_has_no_copies_and_no_errors() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = Pc::new(tmp.path(), "A", &tmp.path().join("ws"));
    fs::remove_dir(a.ws.root.join("data")).unwrap();
    let arrival = a.check();
    assert_eq!(arrival.status, ArrivalStatus::UpToDate);
    assert!(arrival.problems.is_empty());
    assert!(!arrival.needs_publish);
}

#[test]
fn a_restored_local_folder_can_be_older_than_its_own_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = Pc::new(tmp.path(), "A", &tmp.path().join("ws"));
    a.set("one");
    a.set("two");
    a.publish();

    // The local data is lost and starts again, with fewer changes under the same id.
    drop(a.db);
    fs::remove_dir_all(a.data.join("workspaces")).unwrap();
    let mut db = Database::open(&a.data, &a.ws, &a.device).unwrap();
    db.set_setting("k", "one").unwrap();
    let arrival = db.check_arrival().unwrap();
    assert!(matches!(arrival.status, ArrivalStatus::Newer(_)));
    assert!(!arrival.needs_publish);
    db.adopt(&arrival, 0).unwrap();
    assert_eq!(db.get_setting("k").unwrap().as_deref(), Some("two"));
    // Its counter went on from the copy, so new changes are not mistaken for old ones.
    db.set_setting("k", "three").unwrap();
    assert_eq!(db.state().unwrap().counters.get(&a.device.id), Some(&3));
}

#[test]
fn only_the_last_ten_backups_stay_and_new_ones_never_go() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("backups");
    fs::create_dir_all(&dir).unwrap();
    for n in 0..12 {
        fs::write(dir.join(format!("{n:015}-load-old.db")), "x").unwrap();
    }
    let source = tmp.path().join("source.db");
    fs::write(&source, "x").unwrap();
    // New backups sort after the old ones.
    let mut batch = backup::Batch::new(dir.clone()).unwrap();
    let new = batch.add_copy(&source, backup::Kind::Load, "new").unwrap();
    batch.prune();
    let names: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(names.len(), 10);
    assert!(names.contains(&new));
    assert!(!dir.join(format!("{:015}-load-old.db", 0)).exists());
    assert!(dir.join(format!("{:015}-load-old.db", 11)).exists());

    // More than ten in one operation: all are kept.
    let mut batch = backup::Batch::new(dir.clone()).unwrap();
    let made: Vec<_> = (0..11)
        .map(|n| {
            batch
                .add_copy(&source, backup::Kind::Load, &format!("n{n}"))
                .unwrap()
        })
        .collect();
    batch.prune();
    assert!(made.iter().all(|p| p.exists()));
}

#[test]
fn backups_with_the_same_tag_do_not_overwrite_each_other() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("backups");
    let source = tmp.path().join("source.db");
    fs::write(&source, "x").unwrap();
    let mut batch = backup::Batch::new(dir.clone()).unwrap();
    let first = batch.add_copy(&source, backup::Kind::Load, "same").unwrap();
    let second = batch.add_copy(&source, backup::Kind::Load, "same").unwrap();
    assert_ne!(first, second);
    assert!(first < second);
}
