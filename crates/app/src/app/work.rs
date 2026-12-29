// SPDX-License-Identifier: GPL-3.0-or-later

//! The slow parts of the application: opening a workspace (reading its folder, opening the
//! database, checking the copies other computers left, loading the newer one), resolving a
//! conflict and publishing. No window code, so each is tested directly and the window only
//! waits for the result.

use std::collections::VecDeque;
use std::path::PathBuf;

use open_productivity_core::{
    Arrival, ArrivalStatus, CopyProblem, Database, DatabaseError, Device, Version, Workspace,
};

use crate::state::cause::Cause;

/// How many times a check is repeated when the local data changes under it (another
/// process of the application). After that the opening fails.
const CHECKS: usize = 3;

pub struct OpenRequest {
    pub data: PathBuf,
    pub device: Device,
    pub root: PathBuf,
    /// Create the workspace instead of opening an existing one.
    pub create: bool,
}

/// A workspace that can be entered.
pub struct Ready {
    pub workspace: Workspace,
    pub database: Database,
    /// The version that was loaded in place of the local data, if one was.
    pub loaded: Option<Version>,
    /// Copies that were ignored.
    pub problems: Vec<CopyProblem>,
    /// The local data is not in the folder yet.
    pub publish: bool,
}

/// Versions that cannot be told apart by what they contain: someone has to choose.
pub struct Conflict {
    pub workspace: Workspace,
    pub database: Database,
    pub arrival: Arrival,
}

pub enum Opened {
    Ready(Ready),
    Conflict(Conflict),
    Failed(Cause),
}

/// Everything that may block: a folder in the cloud can take its time.
pub fn open_job(request: OpenRequest) -> Opened {
    let loaded = if request.create {
        Workspace::create(&request.root)
    } else {
        Workspace::open(&request.root)
    };
    let workspace = match loaded {
        Ok(workspace) => workspace,
        Err(e) => return Opened::Failed(Cause::from(&e)),
    };
    match Database::open(&request.data, &workspace, &request.device) {
        Ok(database) => settle(workspace, database),
        Err(e) => Opened::Failed(Cause::from(&e)),
    }
}

/// Checks the copies and acts on what they say: nothing, loading the newer one, or asking.
fn settle(workspace: Workspace, mut database: Database) -> Opened {
    for _ in 0..CHECKS {
        let arrival = match database.check_arrival() {
            Ok(arrival) => arrival,
            Err(e) => return Opened::Failed(Cause::from(&e)),
        };
        match &arrival.status {
            ArrivalStatus::UpToDate => {
                return Opened::Ready(Ready {
                    workspace,
                    database,
                    loaded: None,
                    publish: arrival.needs_publish,
                    problems: arrival.problems,
                });
            }
            ArrivalStatus::Newer(version) => match database.adopt(&arrival, 0) {
                Ok(_) => {
                    return Opened::Ready(Ready {
                        workspace,
                        database,
                        loaded: Some(version.clone()),
                        publish: false,
                        problems: arrival.problems,
                    });
                }
                Err(DatabaseError::StaleArrival) => continue,
                Err(e) => return Opened::Failed(Cause::from(&e)),
            },
            ArrivalStatus::Conflict(_) => {
                return Opened::Conflict(Conflict {
                    workspace,
                    database,
                    arrival,
                });
            }
        }
    }
    Opened::Failed(Cause::from(&DatabaseError::StaleArrival))
}

pub struct ResolveRequest {
    pub conflict: Conflict,
    pub index: usize,
}

pub enum Resolved {
    /// The conflict is over, or the check made again found something else to show.
    Opened(Opened),
    /// The version could not be loaded; the conflict is still there to choose again.
    Failed { conflict: Conflict, cause: Cause },
}

pub fn resolve_job(request: ResolveRequest) -> Resolved {
    let ResolveRequest {
        conflict:
            Conflict {
                workspace,
                mut database,
                arrival,
            },
        index,
    } = request;
    match database.adopt(&arrival, index) {
        Ok(_) => Resolved::Opened(Opened::Ready(Ready {
            workspace,
            database,
            loaded: None,
            // The result is a new version that no copy has.
            publish: true,
            problems: arrival.problems,
        })),
        // The local data changed meanwhile: what was shown no longer holds.
        Err(DatabaseError::StaleArrival) => Resolved::Opened(settle(workspace, database)),
        Err(e) => Resolved::Failed {
            cause: Cause::from(&e),
            conflict: Conflict {
                workspace,
                database,
                arrival,
            },
        },
    }
}

/// A tasks file to write: everything is already read, so this is only the disk.
pub struct ExportJob {
    pub export: open_productivity_core::TasksExport,
    pub path: PathBuf,
}

impl ExportJob {
    /// The file is complete or it is not there; one that was there stays if this fails.
    pub fn run(&self) -> Result<(), String> {
        self.export.write(&self.path).map_err(|e| e.to_string())
    }
}

/// What publishing needs, and nothing that is tied to a window.
#[derive(Clone, Debug)]
pub struct PublishJob {
    pub data: PathBuf,
    pub workspace: Workspace,
    pub device: Device,
}

impl PublishJob {
    pub fn run(&self) -> Result<(), String> {
        open_productivity_core::publish(&self.data, &self.workspace, &self.device)
            .map_err(|e| e.to_string())
    }
}

/// The publications waiting for their turn. Only one runs at a time in the whole
/// application, in the order they were asked for: an old one must not end after a new one.
/// Two requests for the same workspace that are still waiting are one, since the copy is
/// made when its turn comes.
///
/// A publication that failed is kept to be tried once more when the workspace is left or the
/// window closes (`retry_failed`), unless a newer one for that workspace was asked for.
#[derive(Default)]
pub struct PublishQueue {
    running: Option<Running>,
    waiting: VecDeque<Running>,
    failed: Vec<PublishJob>,
}

/// A publication, and whether it is the second attempt.
struct Running {
    job: PublishJob,
    retry: bool,
}

impl PublishQueue {
    pub fn request(&mut self, job: PublishJob) {
        // What failed will be published again by this one.
        self.failed.retain(|f| f.workspace.id != job.workspace.id);
        if self
            .waiting
            .iter()
            .any(|waiting| waiting.job.workspace.id == job.workspace.id)
        {
            return;
        }
        self.waiting.push_back(Running { job, retry: false });
    }

    /// The next job to start, if none is running.
    pub fn next(&mut self) -> Option<PublishJob> {
        if self.running.is_some() {
            return None;
        }
        let next = self.waiting.pop_front()?;
        let job = next.job.clone();
        self.running = Some(next);
        Some(job)
    }

    /// The running one ended, well or not. A second attempt that fails is not kept.
    pub fn finished(&mut self, succeeded: bool) {
        if let Some(Running { job, retry: false }) = self.running.take()
            && !succeeded
        {
            self.failed.retain(|f| f.workspace.id != job.workspace.id);
            self.failed.push(job);
        }
    }

    /// Asks for one more attempt of every publication that failed.
    pub fn retry_failed(&mut self) {
        for job in std::mem::take(&mut self.failed) {
            let queued = self
                .waiting
                .iter()
                .chain(&self.running)
                .any(|other| other.job.workspace.id == job.workspace.id);
            if !queued {
                self.waiting.push_back(Running { job, retry: true });
            }
        }
    }

    pub fn is_idle(&self) -> bool {
        self.running.is_none() && self.waiting.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use open_productivity_core::{Weekday, first_weekday, set_first_weekday, this_device};
    use std::fs;

    /// One computer: its own data folder and identity.
    struct Computer {
        data: PathBuf,
        device: Device,
    }

    impl Computer {
        fn new(base: &std::path::Path, name: &str) -> Computer {
            let data = base.join(format!("data-{name}"));
            // Each data folder is a computer of its own, with its own id.
            let device = Device {
                name: name.to_string(),
                ..this_device(&data).unwrap()
            };
            Computer { data, device }
        }

        fn request(&self, root: &std::path::Path, create: bool) -> OpenRequest {
            OpenRequest {
                data: self.data.clone(),
                device: self.device.clone(),
                root: root.to_path_buf(),
                create,
            }
        }

        fn job(&self, workspace: &Workspace) -> PublishJob {
            PublishJob {
                data: self.data.clone(),
                workspace: workspace.clone(),
                device: self.device.clone(),
            }
        }
    }

    fn ready(opened: Opened) -> Ready {
        match opened {
            Opened::Ready(ready) => ready,
            Opened::Conflict(_) => panic!("a conflict, not a workspace"),
            Opened::Failed(cause) => panic!("failed: {cause:?}"),
        }
    }

    fn conflict(opened: Opened) -> Conflict {
        match opened {
            Opened::Conflict(conflict) => conflict,
            Opened::Ready(_) => panic!("a workspace, not a conflict"),
            Opened::Failed(cause) => panic!("failed: {cause:?}"),
        }
    }

    fn day(ready: &Ready) -> Weekday {
        first_weekday(&ready.database).unwrap()
    }

    fn set_day(ready: &mut Ready, day: Weekday) {
        set_first_weekday(&mut ready.database, day).unwrap();
    }

    #[test]
    fn opening_a_new_workspace_has_nothing_to_load_or_publish() {
        let tmp = tempfile::tempdir().unwrap();
        let a = Computer::new(tmp.path(), "a");
        let root = tmp.path().join("ws");
        let ready = ready(open_job(a.request(&root, true)));
        assert!(ready.loaded.is_none() && ready.problems.is_empty() && !ready.publish);
    }

    #[test]
    fn a_failure_to_open_says_why_and_leaves_the_folder_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let a = Computer::new(tmp.path(), "a");
        let missing = tmp.path().join("nope");
        assert!(matches!(
            open_job(a.request(&missing, false)),
            Opened::Failed(Cause::NotFound(_))
        ));
        assert!(!missing.exists());
    }

    #[test]
    fn a_new_computer_recovers_what_another_published() {
        let tmp = tempfile::tempdir().unwrap();
        let (a, b) = (
            Computer::new(tmp.path(), "a"),
            Computer::new(tmp.path(), "b"),
        );
        let root = tmp.path().join("ws");
        let mut first = ready(open_job(a.request(&root, true)));
        set_day(&mut first, Weekday::Wednesday);
        a.job(&first.workspace).run().unwrap();

        let second = ready(open_job(b.request(&root, false)));
        assert_eq!(day(&second), Weekday::Wednesday);
        let loaded = second.loaded.expect("a notice says it was loaded");
        assert_eq!(loaded.device, a.device);
        assert!(!loaded.local);
    }

    #[test]
    fn changes_go_and_come_back_without_asking() {
        let tmp = tempfile::tempdir().unwrap();
        let (a, b) = (
            Computer::new(tmp.path(), "a"),
            Computer::new(tmp.path(), "b"),
        );
        let root = tmp.path().join("ws");
        let mut at_a = ready(open_job(a.request(&root, true)));
        set_day(&mut at_a, Weekday::Wednesday);
        a.job(&at_a.workspace).run().unwrap();
        drop(at_a);

        let mut at_b = ready(open_job(b.request(&root, false)));
        set_day(&mut at_b, Weekday::Thursday);
        b.job(&at_b.workspace).run().unwrap();
        drop(at_b);

        let again = ready(open_job(a.request(&root, false)));
        assert_eq!(day(&again), Weekday::Thursday);
        assert_eq!(again.loaded.unwrap().device, b.device);
        assert!(!again.publish);
    }

    #[test]
    fn the_data_not_yet_in_the_folder_is_to_be_published() {
        let tmp = tempfile::tempdir().unwrap();
        let a = Computer::new(tmp.path(), "a");
        let root = tmp.path().join("ws");
        let mut first = ready(open_job(a.request(&root, true)));
        set_day(&mut first, Weekday::Friday);
        drop(first);
        // The application closed before publishing.
        let again = ready(open_job(a.request(&root, false)));
        assert!(again.publish);
        assert_eq!(day(&again), Weekday::Friday);
    }

    /// Both computers changed the same workspace separately.
    fn diverged(base: &std::path::Path) -> (Computer, Computer, PathBuf) {
        let (a, b) = (Computer::new(base, "a"), Computer::new(base, "b"));
        let root = base.join("ws");
        let mut at_a = ready(open_job(a.request(&root, true)));
        a.job(&at_a.workspace).run().unwrap();
        let mut at_b = ready(open_job(b.request(&root, false)));
        set_day(&mut at_a, Weekday::Wednesday);
        set_day(&mut at_b, Weekday::Thursday);
        a.job(&at_a.workspace).run().unwrap();
        b.job(&at_b.workspace).run().unwrap();
        (a, b, root)
    }

    fn resolve(conflict: Conflict, index: usize) -> Ready {
        match resolve_job(ResolveRequest { conflict, index }) {
            Resolved::Opened(opened) => ready(opened),
            Resolved::Failed { cause, .. } => panic!("failed: {cause:?}"),
        }
    }

    fn versions(conflict: &Conflict) -> Vec<Version> {
        match &conflict.arrival.status {
            ArrivalStatus::Conflict(versions) => versions.clone(),
            other => panic!("{other:?}"),
        }
    }

    fn index_of(versions: &[Version], device: &Device) -> usize {
        versions
            .iter()
            .position(|v| v.device == *device)
            .expect("the version of that computer")
    }

    #[test]
    fn two_computers_that_both_changed_are_a_conflict_with_each_version() {
        let tmp = tempfile::tempdir().unwrap();
        let (a, b, root) = diverged(tmp.path());
        let conflict = conflict(open_job(a.request(&root, false)));
        let shown = versions(&conflict);
        assert_eq!(shown.len(), 2);
        assert!(shown[index_of(&shown, &a.device)].local);
        assert!(!shown[index_of(&shown, &b.device)].local);
    }

    #[test]
    fn choosing_the_other_version_loads_it_and_backs_up_the_local_one() {
        let tmp = tempfile::tempdir().unwrap();
        let (a, b, root) = diverged(tmp.path());
        let conflict = conflict(open_job(a.request(&root, false)));
        let other = index_of(&versions(&conflict), &b.device);
        let chosen = resolve(conflict, other);
        assert_eq!(day(&chosen), Weekday::Thursday);
        assert!(chosen.publish, "the result is in no copy yet");
        let backups = a
            .data
            .join("workspaces")
            .join(chosen.workspace.id.to_string())
            .join("backups");
        assert!(fs::read_dir(backups).unwrap().count() >= 1);
    }

    #[test]
    fn choosing_the_local_version_keeps_it_and_backs_up_the_other() {
        let tmp = tempfile::tempdir().unwrap();
        let (a, _b, root) = diverged(tmp.path());
        let conflict = conflict(open_job(a.request(&root, false)));
        let local = index_of(&versions(&conflict), &a.device);
        let chosen = resolve(conflict, local);
        assert_eq!(day(&chosen), Weekday::Wednesday);
        assert!(chosen.publish);
        let backups = a
            .data
            .join("workspaces")
            .join(chosen.workspace.id.to_string())
            .join("backups");
        assert!(fs::read_dir(backups).unwrap().count() >= 1);
    }

    #[test]
    fn the_other_computer_receives_what_was_chosen_without_asking() {
        for choose_local in [true, false] {
            let tmp = tempfile::tempdir().unwrap();
            let (a, b, root) = diverged(tmp.path());
            let conflict = conflict(open_job(a.request(&root, false)));
            let pick = if choose_local { &a } else { &b };
            let index = index_of(&versions(&conflict), &pick.device);
            let chosen = resolve(conflict, index);
            a.job(&chosen.workspace).run().unwrap();
            let expected = day(&chosen);
            drop(chosen);

            let at_b = ready(open_job(b.request(&root, false)));
            assert_eq!(day(&at_b), expected, "local: {choose_local}");
            assert_eq!(at_b.loaded.unwrap().device, a.device);
        }
    }

    #[test]
    fn dropping_the_conflict_changes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let (a, _b, root) = diverged(tmp.path());
        let shown = conflict(open_job(a.request(&root, false)));
        let id = shown.workspace.id;
        drop(shown);
        let again = conflict(open_job(a.request(&root, false)));
        assert_eq!(again.workspace.id, id);
        // Still the same two versions, and nothing was backed up or replaced.
        assert_eq!(versions(&again).len(), 2);
        assert!(
            !a.data
                .join("workspaces")
                .join(id.to_string())
                .join("backups")
                .exists()
        );
    }

    #[test]
    fn a_bad_index_fails_and_gives_the_conflict_back() {
        let tmp = tempfile::tempdir().unwrap();
        let (a, _b, root) = diverged(tmp.path());
        let conflict = conflict(open_job(a.request(&root, false)));
        match resolve_job(ResolveRequest { conflict, index: 9 }) {
            Resolved::Failed { conflict, cause } => {
                assert_eq!(cause, Cause::from(&DatabaseError::InvalidChoice));
                assert_eq!(versions(&conflict).len(), 2);
            }
            Resolved::Opened(_) => panic!("nothing could be chosen"),
        }
    }

    #[test]
    fn a_change_under_the_conflict_makes_it_be_checked_again() {
        let tmp = tempfile::tempdir().unwrap();
        let (a, b, root) = diverged(tmp.path());
        let mut shown = conflict(open_job(a.request(&root, false)));
        // Something else changes the local database after the check.
        set_first_weekday(&mut shown.database, Weekday::Sunday).unwrap();
        let index = index_of(&versions(&shown), &b.device);
        match resolve_job(ResolveRequest {
            conflict: shown,
            index,
        }) {
            // Still different from both of the others: asked again, with what is there now.
            Resolved::Opened(Opened::Conflict(again)) => {
                assert_eq!(versions(&again).len(), 2);
                assert_eq!(first_weekday(&again.database).unwrap(), Weekday::Sunday);
            }
            Resolved::Opened(_) => panic!("it is still a conflict"),
            Resolved::Failed { cause, .. } => panic!("failed: {cause:?}"),
        }
    }

    #[test]
    fn damaged_and_foreign_copies_are_ignored_and_reported() {
        let tmp = tempfile::tempdir().unwrap();
        let a = Computer::new(tmp.path(), "a");
        let root = tmp.path().join("ws");
        let first = ready(open_job(a.request(&root, true)));
        drop(first);
        // Any id will do: the copies are found by the name of the file.
        let bad = this_device(&tmp.path().join("other")).unwrap().id;
        fs::write(
            root.join("data").join(format!("{bad}.db")),
            b"not a database",
        )
        .unwrap();
        let opened = ready(open_job(a.request(&root, false)));
        assert_eq!(opened.problems.len(), 1);
        assert_eq!(opened.problems[0].device_id, bad);
        assert!(opened.loaded.is_none());
    }

    fn job_for(name: &str) -> (tempfile::TempDir, PublishJob) {
        let tmp = tempfile::tempdir().unwrap();
        let computer = Computer::new(tmp.path(), name);
        let workspace = Workspace::create(&tmp.path().join(name)).unwrap();
        let job = computer.job(&workspace);
        (tmp, job)
    }

    #[test]
    fn publications_run_one_at_a_time_in_the_order_they_were_asked() {
        let mut queue = PublishQueue::default();
        assert!(queue.is_idle());
        let ((_ta, a), (_tb, b)) = (job_for("a"), job_for("b"));
        queue.request(a.clone());
        queue.request(b.clone());
        assert!(!queue.is_idle());
        assert_eq!(queue.next().unwrap().workspace.id, a.workspace.id);
        // One is running: the next waits.
        assert!(queue.next().is_none());
        assert!(!queue.is_idle());
        queue.finished(true);
        assert_eq!(queue.next().unwrap().workspace.id, b.workspace.id);
        assert!(queue.next().is_none());
        queue.finished(true);
        assert!(queue.is_idle());
    }

    #[test]
    fn a_request_while_one_runs_gives_one_more_and_repeats_collapse() {
        let mut queue = PublishQueue::default();
        let (_tmp, a) = job_for("a");
        queue.request(a.clone());
        assert!(queue.next().is_some());
        // Changes during the publication: one more, however many.
        queue.request(a.clone());
        queue.request(a.clone());
        assert!(queue.next().is_none());
        queue.finished(true);
        assert!(queue.next().is_some());
        queue.finished(true);
        assert!(queue.next().is_none());
        assert!(queue.is_idle());
    }

    #[test]
    fn a_failed_publication_is_tried_once_more_and_only_once() {
        let mut queue = PublishQueue::default();
        let (_tmp, a) = job_for("a");
        queue.retry_failed();
        assert!(queue.is_idle(), "nothing failed, nothing to try");

        queue.request(a.clone());
        assert!(queue.next().is_some());
        queue.finished(false);
        assert!(queue.is_idle());
        queue.retry_failed();
        assert!(!queue.is_idle());
        assert_eq!(queue.next().unwrap().workspace.id, a.workspace.id);
        // The second attempt fails too: it is not kept for a third.
        queue.finished(false);
        queue.retry_failed();
        assert!(queue.is_idle());
    }

    #[test]
    fn a_success_or_a_newer_request_makes_the_failure_no_longer_pending() {
        let mut queue = PublishQueue::default();
        let (_tmp, a) = job_for("a");
        queue.request(a.clone());
        queue.next().unwrap();
        queue.finished(false);
        // A newer request for the workspace takes its place, and succeeds.
        queue.request(a.clone());
        queue.next().unwrap();
        queue.finished(true);
        queue.retry_failed();
        assert!(queue.is_idle());

        // A request that is waiting already is the retry: one publication, not two.
        queue.request(a.clone());
        queue.next().unwrap();
        queue.finished(false);
        queue.retry_failed();
        queue.request(a.clone());
        assert!(queue.next().is_some());
        queue.finished(true);
        assert!(queue.next().is_none());
    }
}
