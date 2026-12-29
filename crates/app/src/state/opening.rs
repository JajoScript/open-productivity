// SPDX-License-Identifier: GPL-3.0-or-later

//! Opening a workspace in the background, choosing among conflicting versions, leaving and
//! publishing.

use std::path::{Path, PathBuf};

use open_productivity_core::{ArrivalStatus, Device, Preferences, Version, this_device};

use super::cause::Cause;
use super::notices::{Notice, Slot};
use super::{Dirs, Screen, Section, Session, TaskList};
use crate::app::work::{
    Conflict, OpenRequest, Opened, PublishJob, Ready, ResolveRequest, Resolved,
};
use crate::state::clock::{Moment, Stamp};

/// How a workspace came to be opened. Decides what is kept and how a failure is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenKind {
    Create,
    Open,
    /// The last one, when the application starts.
    Last,
}

/// A workspace being opened in the background.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening {
    token: u64,
    kind: OpenKind,
    root: PathBuf,
    /// Whether the wait has gone on long enough to say so.
    pub visible: bool,
}

impl Opening {
    /// The name of the folder, which is what the person knows it by.
    pub fn folder_name(&self) -> String {
        self.root.file_name().map_or_else(
            || self.root.display().to_string(),
            |n| n.to_string_lossy().into(),
        )
    }
}

/// The work to start for an opening, and the token its result comes back with.
pub struct Started {
    pub token: u64,
    pub request: OpenRequest,
}

/// The versions of a workspace that changed on more than one computer, waiting for a choice.
pub struct ConflictScreen {
    pub versions: Vec<Version>,
    /// The chosen version is being loaded; nothing can be pressed.
    pub resolving: bool,
    /// Away while resolving, in the background.
    data: Option<Conflict>,
    origin: Opening,
}

impl Session {
    pub fn opening(&self) -> Option<&Opening> {
        self.opening.as_ref()
    }
}

impl Session {
    /// Loads the preferences and this computer's identity. Nothing else is read: opening a
    /// workspace is slow and is started apart, with `begin_last_workspace`.
    /// `system_locale` is the system's locale (e.g. `es-CL`), used while no language is saved.
    pub fn new(dirs: Dirs, system_locale: Option<String>) -> Session {
        let device = this_device(&dirs.data).map_err(|e| e.to_string());
        Session::with_device(dirs, system_locale, device)
    }

    pub(crate) fn with_device(
        dirs: Dirs,
        system_locale: Option<String>,
        device: Result<Device, String>,
    ) -> Session {
        let prefs = Preferences::load(&dirs.config);
        let mut session = Session {
            dirs,
            prefs,
            system_locale,
            device,
            screen: Screen::Welcome,
            notices: Vec::new(),
            toast: None,
            toast_count: 0,
            undo_stack: Vec::new(),
            section: Section::Home,
            last_list: TaskList::Today,
            database: None,
            tasks: Vec::new(),
            groups: Vec::new(),
            tasks_unread: false,
            tasks_revision: 0,
            opening: None,
            next_token: 0,
            last_tried: false,
            dirty: false,
        };
        if let Err(detail) = &session.device {
            let cause = Cause::DeviceUnavailable(detail.clone());
            session.show(Notice::error(cause));
        }
        session
    }

    /// Starts reopening the last workspace, once. The preference is kept if it fails: the
    /// folder may be on a disconnected drive.
    pub fn begin_last_workspace(&mut self) -> Option<Started> {
        if self.last_tried {
            return None;
        }
        self.last_tried = true;
        let path = self.prefs.last_workspace.clone()?;
        self.begin(OpenKind::Last, &path)
    }

    pub fn begin_create(&mut self, root: &Path) -> Option<Started> {
        self.begin(OpenKind::Create, root)
    }

    pub fn begin_open(&mut self, root: &Path) -> Option<Started> {
        self.begin(OpenKind::Open, root)
    }

    /// `None` if it cannot even start; the notice says why.
    fn begin(&mut self, kind: OpenKind, root: &Path) -> Option<Started> {
        let device = match &self.device {
            Ok(device) => device.clone(),
            Err(detail) => {
                let cause = Cause::DeviceUnavailable(detail.clone());
                self.fail(kind, root, cause);
                return None;
            }
        };
        self.next_token += 1;
        let token = self.next_token;
        self.opening = Some(Opening {
            token,
            kind,
            root: root.to_path_buf(),
            visible: false,
        });
        Some(Started {
            token,
            request: OpenRequest {
                data: self.dirs.data.clone(),
                device,
                root: root.to_path_buf(),
                create: kind == OpenKind::Create,
            },
        })
    }

    /// The wait has been long: the window says what it is waiting for. Late news of an
    /// opening that is no longer the current one is ignored.
    pub fn reveal_opening(&mut self, token: u64) {
        if let Some(opening) = self.opening.as_mut().filter(|o| o.token == token) {
            opening.visible = true;
        }
    }

    /// Gives up waiting: whatever comes of it is dropped.
    pub fn cancel_opening(&mut self) {
        self.opening = None;
    }

    /// The result of an opening. `false` if it was not the current one (it was cancelled or
    /// another was started), in which case nothing changes.
    pub fn finish_open(&mut self, token: u64, opened: Opened, now: &Moment) -> bool {
        let Some(opening) = self.opening.take_if(|o| o.token == token) else {
            return false;
        };
        self.settle(opening, opened, now);
        true
    }

    fn settle(&mut self, opening: Opening, opened: Opened, now: &Moment) {
        match opened {
            Opened::Failed(cause) => {
                self.screen_after_failed_resolution();
                self.fail(opening.kind, &opening.root, cause);
            }
            Opened::Ready(ready) => self.enter(ready, &opening, now),
            Opened::Conflict(conflict) => self.ask(conflict, opening),
        }
    }

    /// A failure after the conflict screen was up goes back to the start; a failure of a
    /// plain opening keeps what was shown.
    fn screen_after_failed_resolution(&mut self) {
        if matches!(self.screen, Screen::Conflict(_)) {
            self.screen = Screen::Welcome;
            self.section = Section::Home;
        }
    }

    fn fail(&mut self, kind: OpenKind, root: &Path, cause: Cause) {
        self.opening = None;
        let notice = match kind {
            OpenKind::Last => Notice::warning(Cause::LastWorkspaceFailed {
                path: root.to_path_buf(),
                reason: Box::new(cause),
            }),
            OpenKind::Create | OpenKind::Open => Notice::error(cause),
        };
        self.show(notice);
    }

    fn enter(&mut self, ready: Ready, opening: &Opening, now: &Moment) {
        let Ready {
            workspace,
            database,
            loaded,
            problems,
            publish,
        } = ready;
        let remembered = self.prefs.remember_recent(&workspace.name, &opening.root);
        self.database = Some(database);
        self.forget_undo();
        // Those of the workspace before are not to be kept if these cannot be read.
        self.tasks.clear();
        self.groups.clear();
        self.tasks_unread = false;
        self.screen = Screen::Workspace(workspace);
        self.section = Section::Home;
        self.last_list = TaskList::Today;
        // The sidebar counts them from any section.
        self.read_tasks();
        self.dirty = publish;
        self.clear(Slot::General);
        let loaded = loaded.map(|version| {
            Notice::info(Cause::Loaded {
                device: version.device.name,
                when: Stamp::new(version.changed_at, now),
            })
        });
        self.show_arrival(loaded, &problems);
        if opening.kind != OpenKind::Last {
            self.prefs.last_workspace = Some(opening.root.clone());
            if let Err(e) = self.prefs.save(&self.dirs.config) {
                self.show(Notice::warning(Cause::LastWorkspaceNotSaved(e.to_string())));
            }
        } else if remembered {
            // Reopening the last one only writes when the list had to change.
            self.save_prefs();
        }
    }

    /// Shows the versions to choose from. Nothing of the workspace is entered or saved.
    fn ask(&mut self, conflict: Conflict, origin: Opening) {
        let ArrivalStatus::Conflict(versions) = &conflict.arrival.status else {
            return;
        };
        let versions = versions.clone();
        let problems = conflict.arrival.problems.clone();
        self.database = None;
        self.forget_undo();
        self.dirty = false;
        self.clear(Slot::General);
        self.show_arrival(None, &problems);
        self.screen = Screen::Conflict(Box::new(ConflictScreen {
            versions,
            resolving: false,
            data: Some(conflict),
            origin,
        }));
        self.section = Section::Home;
    }

    /// Starts loading the version at `index` of the conflict on screen. `None` if there is
    /// none, it is already being resolved, or the index is not one of its versions.
    pub fn choose_version(&mut self, index: usize) -> Option<ResolveRequest> {
        let Screen::Conflict(screen) = &mut self.screen else {
            return None;
        };
        if screen.resolving || index >= screen.versions.len() {
            return None;
        }
        let conflict = screen.data.take()?;
        screen.resolving = true;
        Some(ResolveRequest { conflict, index })
    }

    /// The result of `choose_version`.
    pub fn finish_resolve(&mut self, resolved: Resolved, now: &Moment) {
        let Screen::Conflict(screen) = &mut self.screen else {
            return;
        };
        if !screen.resolving {
            return;
        }
        match resolved {
            Resolved::Failed { conflict, cause } => {
                screen.data = Some(conflict);
                screen.resolving = false;
                self.show(Notice::error(cause));
            }
            Resolved::Opened(opened) => {
                let origin = screen.origin.clone();
                self.settle(origin, opened, now);
            }
        }
    }

    /// Leaves the conflict without choosing: nothing was changed.
    pub fn cancel_conflict(&mut self) {
        let Screen::Conflict(screen) = &self.screen else {
            return;
        };
        if screen.resolving {
            return;
        }
        self.leave();
    }

    /// Goes back to the welcome screen. `last_workspace` is kept.
    pub fn leave(&mut self) {
        self.screen = Screen::Welcome;
        self.section = Section::Home;
        self.database = None;
        self.forget_undo();
        self.dirty = false;
        self.clear(Slot::General);
        self.clear(Slot::Arrival);
    }

    /// The publication of what changed, if something did, and only once: whoever takes it
    /// is the one to publish.
    pub fn take_publish_job(&mut self) -> Option<PublishJob> {
        if !self.dirty {
            return None;
        }
        let (Screen::Workspace(workspace), Ok(device)) = (&self.screen, &self.device) else {
            return None;
        };
        let job = PublishJob {
            data: self.dirs.data.clone(),
            workspace: workspace.clone(),
            device: device.clone(),
        };
        self.dirty = false;
        Some(job)
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn publish_succeeded(&mut self) {
        self.clear(Slot::Publish);
    }

    pub fn publish_failed(&mut self) {
        self.show(Notice::warning(Cause::PublishFailed));
    }
}

/// The same steps as the application takes, but waiting for each: what the tests of the state
/// use, so they need no window.
#[cfg(test)]
impl Session {
    pub fn start(dirs: Dirs, system_locale: Option<String>) -> Session {
        let mut session = Session::new(dirs, system_locale);
        let started = session.begin_last_workspace();
        session.run(started);
        session
    }

    fn run(&mut self, started: Option<Started>) {
        if let Some(Started { token, request }) = started {
            let opened = crate::app::work::open_job(request);
            self.finish_open(token, opened, &Moment::now());
        }
    }

    pub fn create(&mut self, root: &Path) {
        let started = self.begin_create(root);
        self.run(started);
    }

    pub fn open(&mut self, root: &Path) {
        let started = self.begin_open(root);
        self.run(started);
    }

    pub fn choose(&mut self, index: usize) {
        if let Some(request) = self.choose_version(index) {
            let resolved = crate::app::work::resolve_job(request);
            self.finish_resolve(resolved, &Moment::now());
        }
    }
}
