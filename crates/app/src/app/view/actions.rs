// SPDX-License-Identifier: GPL-3.0-or-later

//! What the person can do in the window: shortcuts, opening and leaving workspaces, choosing
//! among conflicting versions and changing the settings.

use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::path::{Path, PathBuf};

use gpui_kit::prelude::*;
use gpui_kit::{
    Action, App, Context, ElementId, KeyBinding, PathPromptOptions, Point, Window, actions,
};

use open_productivity_core::{Language, MotionPreference, ThemePreference, Weekday};

use super::draw::locale;
use super::{AppView, OPENING_WAIT};
use crate::app::work::{Opened, Resolved};
use crate::design::motion;
use crate::design::theme::{self};
use crate::design::ticks;
use crate::state::cause::parse_typed_path;
use crate::state::opening::Started;
use crate::state::{Screen, Section, TaskList};
use crate::text;

actions!(
    open_productivity,
    [
        ToggleSidebar,
        OpenSettings,
        NewTask,
        UndoLast,
        OpenCommands,
        OpenSearch
    ]
);

/// Ctrl and a number: on the welcome it opens the recent workspace at that row, and with one
/// open, one of the lists of the tasks.
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = open_productivity, no_json)]
pub(super) struct Numbered(pub(super) usize);

/// As many shortcuts as recent workspaces are kept.
const NUMBERED_SHORTCUTS: [&str; 5] = ["ctrl-1", "ctrl-2", "ctrl-3", "ctrl-4", "ctrl-5"];

/// Key bindings that work wherever the focus is. Call once per application.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-b", ToggleSidebar, None),
        KeyBinding::new("ctrl-,", OpenSettings, None),
        KeyBinding::new("ctrl-n", NewTask, None),
        KeyBinding::new("ctrl-shift-p", OpenCommands, None),
        KeyBinding::new("ctrl-f", OpenSearch, None),
        // Wherever the focus is, even nowhere. In a field with text the action goes on to the
        // field's own Ctrl+Z.
        KeyBinding::new("ctrl-z", UndoLast, None),
    ]);
    cx.bind_keys(
        NUMBERED_SHORTCUTS
            .iter()
            .enumerate()
            .map(|(index, key)| KeyBinding::new(key, Numbered(index), None)),
    );
}

impl AppView {
    pub(crate) fn workspace_open(&self) -> bool {
        matches!(self.session.screen, Screen::Workspace(_))
    }

    /// Only with a workspace open: the welcome screen has no sidebar.
    pub(crate) fn go_to(&mut self, section: Section, cx: &mut Context<Self>) {
        if self.workspace_open() {
            // Another list starts at its top, with its groups closed.
            if section != self.session.section {
                self.reset_list(cx);
            }
            self.session.go_to(section);
            cx.notify();
        }
    }

    /// The module of the tasks, on what was seen last of it.
    pub(crate) fn open_tasks(&mut self, cx: &mut Context<Self>) {
        self.go_to(Section::Tasks(self.session.last_list), cx);
    }

    pub(crate) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        if self.workspace_open() {
            let collapsed = !self.session.sidebar_collapsed();
            self.set_sidebar_collapsed(collapsed, cx);
        }
    }

    /// What changed is published first: the next workspace may be opened at once.
    pub(crate) fn leave_workspace(&mut self, cx: &mut Context<Self>) {
        self.publishing.retry_failed();
        self.publish_now(cx);
        self.session.leave();
        cx.notify();
    }

    pub(crate) fn set_first_weekday(&mut self, day: Weekday, cx: &mut Context<Self>) {
        self.session.set_first_weekday(day);
        self.changed(cx);
        cx.notify();
    }

    fn show_field(&mut self, create: bool) {
        self.manual = Some(create);
        self.focus_pending = true;
    }

    /// Runs the field's action on the typed path. The text stays if it fails.
    pub fn submit_typed(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(create) = self.manual else { return };
        let typed = self.path_input.read(cx).value();
        match parse_typed_path(&typed, dirs::home_dir().as_deref()) {
            Ok(path) => self.apply_choice(create, path, cx),
            Err(message) => self.session.path_error(message),
        }
        cx.notify();
    }

    pub(crate) fn choose_folder(
        &mut self,
        create: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.picking {
            return;
        }
        self.picking = true;
        cx.notify();
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(text::picker_prompt(self.session.language()).into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = picked.await;
            this.update(cx, |this, cx| {
                this.picking = false;
                cx.notify();
                match result {
                    // Cancelled: nothing changes.
                    Ok(Ok(None)) => return,
                    Ok(Ok(Some(paths))) => match paths.into_iter().next() {
                        Some(path) => this.apply_choice(create, path, cx),
                        None => return,
                    },
                    Ok(Err(e)) => this.picker_failed(create, &e.to_string()),
                    Err(e) => this.picker_failed(create, &e.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Opens the workspace at row `index` of the list of recent ones, as if it had been chosen.
    pub fn open_recent(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.picking {
            return;
        }
        if let Some(entry) = self.session.recent_workspaces().get(index) {
            self.apply_choice(false, entry.path.clone(), cx);
        }
    }

    /// The shortcuts of the recent ones work only while their list is on screen.
    pub(super) fn numbered_shortcut(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.session.opening().is_some() {
            return;
        }
        if matches!(self.session.screen, Screen::Welcome) {
            self.open_recent(index, cx);
        } else if let Some(&list) = TaskList::ALL.get(index) {
            self.go_to(Section::Tasks(list), cx);
        }
    }

    /// Looks for the folders of the list, once for each list the welcome shows. Away from the
    /// interface thread: one of them may be on a slow network drive.
    pub(super) fn check_recent(&mut self, cx: &mut Context<Self>) {
        let paths: Vec<PathBuf> = self
            .session
            .recent_workspaces()
            .iter()
            .map(|entry| entry.path.clone())
            .collect();
        if self.recent_checked.as_ref() == Some(&paths) {
            return;
        }
        // One task each, so a slow folder does not hold back what is known of the others.
        self.recent_checks = paths
            .iter()
            .map(|path| {
                let path = path.clone();
                cx.spawn(async move |this, cx| {
                    let looked = path.clone();
                    let gone = cx
                        .background_executor()
                        .spawn(async move { folder_is_gone(&looked) })
                        .await;
                    this.update(cx, |this, cx| {
                        let changed = if gone {
                            this.recent_missing.insert(path)
                        } else {
                            this.recent_missing.remove(&path)
                        };
                        if changed {
                            cx.notify();
                        }
                    })
                    .ok();
                })
            })
            .collect();
        self.recent_checked = Some(paths);
    }

    /// Away from the welcome nothing is kept: it looks again when it comes back.
    pub(super) fn forget_recent_checks(&mut self) {
        self.recent_checked = None;
        self.recent_checks.clear();
        self.recent_missing.clear();
    }

    /// Takes row `index` off the list of recent ones; the folder is not touched. The focus
    /// goes to the row that takes its place, or the one before, or "Create workspace".
    pub fn forget_recent(&mut self, index: usize, cx: &mut Context<Self>) {
        let recent = self.session.recent_workspaces().to_vec();
        let Some(entry) = recent.get(index) else {
            return;
        };
        self.session.forget_recent(&entry.path);
        let next: ElementId = if index + 1 < recent.len() {
            ("recent", index).into()
        } else if index > 0 {
            ("recent", index - 1).into()
        } else {
            "create".into()
        };
        self.focus_after_forget.set(Some(next));
        cx.notify();
    }

    /// The detail goes to stderr; the screen asks for a typed path instead.
    pub fn picker_failed(&mut self, create: bool, detail: &str) {
        eprintln!("{}: folder picker failed: {detail}", text::APP_TITLE);
        self.session.picker_failed();
        self.show_field(create);
    }

    /// Starts opening (or creating) the workspace at `path`; the window goes on meanwhile.
    pub fn apply_choice(&mut self, create: bool, path: PathBuf, cx: &mut Context<Self>) {
        let started = if create {
            self.session.begin_create(&path)
        } else {
            self.session.begin_open(&path)
        };
        self.start_opening(started, cx);
    }

    /// Runs the opening in the background and, if it takes long, says so.
    pub(super) fn start_opening(&mut self, started: Option<Started>, cx: &mut Context<Self>) {
        cx.notify();
        let Some(Started { token, request }) = started else {
            return;
        };
        let work = (self.work.open)(cx, request);
        self.open_task = Some(cx.spawn(async move |this, cx| {
            let opened = work.await;
            this.update(cx, |this, cx| this.opened(token, opened, cx))
                .ok();
        }));
        self.reveal_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(OPENING_WAIT).await;
            this.update(cx, |this, cx| {
                this.session.reveal_opening(token);
                cx.notify();
            })
            .ok();
        }));
    }

    fn opened(&mut self, token: u64, opened: Opened, cx: &mut Context<Self>) {
        let now = (self.time)();
        if self.session.finish_open(token, opened, &now) {
            self.entered(cx);
        }
        // An opening that failed may be how a folder turns out to be gone.
        self.recent_checked = None;
        cx.notify();
    }

    /// After a workspace was opened, or a conflict was resolved.
    pub(super) fn entered(&mut self, cx: &mut Context<Self>) {
        if matches!(self.session.screen, Screen::Conflict(_)) {
            // A conflict that is asked again starts at its first version.
            self.versions_scroll.set_offset(Point::default());
        }
        if matches!(self.session.screen, Screen::Workspace(_)) {
            if self.manual.take().is_some() {
                self.clear_path = true;
            }
            self.clear_task = true;
            self.clear_quick = true;
            self.search.forget();
            self.detail = None;
            self.reset_list(cx);
            // Data that is in no copy yet goes out at once.
            self.publish_now(cx);
        }
    }

    /// Gives up on the opening: whatever it brings is thrown away.
    pub fn cancel_opening(&mut self, cx: &mut Context<Self>) {
        self.session.cancel_opening();
        self.open_task = None;
        self.reveal_task = None;
        cx.notify();
    }

    pub fn choose_version(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(request) = self.session.choose_version(index) else {
            return;
        };
        let work = (self.work.resolve)(cx, request);
        cx.spawn(async move |this, cx| {
            let resolved = work.await;
            this.update(cx, |this, cx| this.resolved(resolved, cx)).ok();
        })
        .detach();
        cx.notify();
    }

    fn resolved(&mut self, resolved: Resolved, cx: &mut Context<Self>) {
        let now = (self.time)();
        self.session.finish_resolve(resolved, &now);
        self.entered(cx);
        cx.notify();
    }

    pub fn cancel_conflict(&mut self, cx: &mut Context<Self>) {
        self.session.cancel_conflict();
        cx.notify();
    }
}

/// Only what is certainly not a folder: an error of another kind, as a drive that does not
/// answer, says nothing about it.
fn folder_is_gone(path: &Path) -> bool {
    match std::fs::metadata(path) {
        Ok(found) => !found.is_dir(),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

impl AppView {
    /// What rows and numbers on screen are of: another workspace, list, day or language.
    pub(super) fn sync_epoch(&mut self, cx: &mut Context<Self>) {
        let mut what = DefaultHasher::new();
        if let Screen::Workspace(ws) = &self.session.screen {
            ws.root.hash(&mut what);
        }
        std::mem::discriminant(&self.session.section).hash(&mut what);
        if let Section::Tasks(list) = self.session.section {
            format!("{list:?}").hash(&mut what);
        }
        std::mem::discriminant(&self.session.language()).hash(&mut what);
        self.today().hash(&mut what);
        cx.set_global(ticks::Epoch(what.finish()));
    }

    pub fn set_language(
        &mut self,
        language: Option<Language>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.session.set_language(language);
        let language = self.session.language();
        gpui_kit::component::set_locale(locale(language));
        self.path_input.update(cx, |input, cx| {
            input.set_placeholder(text::path_placeholder(language), window, cx)
        });
        cx.notify();
    }

    pub fn set_theme(
        &mut self,
        preference: ThemePreference,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.session.set_theme(preference);
        theme::apply_theme(preference, window.appearance(), cx);
        cx.notify();
    }

    /// The field notices on the next frame: `notify` draws one, and `drive_field` starts or
    /// stops the timer from what GPUI says about reduced motion.
    pub fn set_motion(&mut self, preference: MotionPreference, cx: &mut Context<Self>) {
        self.session.set_motion(preference);
        motion::apply_motion(preference, cx);
        cx.notify();
    }

    pub fn set_sidebar_collapsed(&mut self, collapsed: bool, cx: &mut Context<Self>) {
        self.session.set_sidebar_collapsed(collapsed);
        cx.notify();
    }
}
