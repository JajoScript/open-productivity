// SPDX-License-Identifier: GPL-3.0-or-later

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _,
    input::{InputEvent, InputState},
    live_region::LiveRegion,
    window_corner_radii, window_paddings,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    Action, App, Bounds, Context, ElementId, Entity, FocusHandle, KeyBinding, KeyDownEvent,
    PathPromptOptions, Pixels, Point, ScrollHandle, SharedString, StyleRefinement, Subscription,
    Task, Window, WindowAppearance, actions, div, point, px, size,
};

use open_productivity_core::{Language, MotionPreference, TaskId, ThemePreference, Weekday};

use crate::app::background::Work;
use crate::app::panel::{Panel, show};
use crate::app::title_bar;
use crate::app::work::{Opened, PublishQueue, Resolved};
use crate::components::cell_field::{CellField, DEFAULT_FPS, Tones};
use crate::components::{date_picker, parts};
use crate::design::cells::Field;
use crate::design::motion;
use crate::design::theme::{self, color};
use crate::design::{scale, ticks, transitions};
use crate::screens::tasks::{
    controls, drag, list, motions, move_picker, reschedule, task_detail, task_panel,
};
use crate::screens::{home, layout, notices, quick_add, settings, sidebar, welcome};
use crate::state::cause::parse_typed_path;
use crate::state::clock::Moment;
use crate::state::notices::Notice;
use crate::state::opening::Started;
use crate::state::{Screen, Section, Session, TaskList};
use crate::text;

/// How long an opening takes before the window says what it is waiting for.
const OPENING_WAIT: Duration = Duration::from_millis(400);
/// How long after the last change the copy in the folder is updated.
const PUBLISH_DELAY: Duration = Duration::from_secs(3);
/// The most the window waits for a publication when it is closed.
const CLOSE_WAIT: Duration = Duration::from_secs(5);
/// How often that wait looks at whether the publication has ended.
const CLOSE_POLL: Duration = Duration::from_millis(50);

actions!(open_productivity, [ToggleSidebar, OpenSettings, NewTask]);

/// Ctrl and a number: on the welcome it opens the recent workspace at that row, and with one
/// open, one of the lists of the tasks.
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = open_productivity, no_json)]
struct Numbered(usize);

/// As many shortcuts as recent workspaces are kept.
const NUMBERED_SHORTCUTS: [&str; 5] = ["ctrl-1", "ctrl-2", "ctrl-3", "ctrl-4", "ctrl-5"];

/// Key bindings that work wherever the focus is. Call once per application.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-b", ToggleSidebar, None),
        KeyBinding::new("ctrl-,", OpenSettings, None),
        KeyBinding::new("ctrl-n", NewTask, None),
    ]);
    cx.bind_keys(
        NUMBERED_SHORTCUTS
            .iter()
            .enumerate()
            .map(|(index, key)| KeyBinding::new(key, Numbered(index), None)),
    );
}

/// Where the time comes from. The application reads the machine's clock; tests give their own.
type TimeSource = Rc<dyn Fn() -> Moment>;

pub struct AppView {
    pub session: Session,
    /// Set once the picker failed: the typed-path field is shown and this is its action
    /// (`true` = create, `false` = open).
    pub(crate) manual: Option<bool>,
    pub(crate) path_input: Entity<InputState>,
    focus_pending: bool,
    /// Where the focus goes the next time the welcome is drawn, after a workspace was taken
    /// off the list of recent ones: it had the focus and it is gone.
    pub(crate) focus_after_forget: Cell<Option<ElementId>>,
    /// The recent workspaces whose folder was found to be gone.
    pub(crate) recent_missing: HashSet<PathBuf>,
    /// The list that was last looked for on disk, while the welcome stays.
    recent_checked: Option<Vec<PathBuf>>,
    recent_checks: Vec<Task<()>>,
    /// The system dialog for choosing a folder is open: a second one must not open.
    pub(crate) picking: bool,
    /// The typed path was used and the workspace it named is open: the field is emptied
    /// on the next frame, which has the window.
    clear_path: bool,
    /// The field where a task is written.
    pub(crate) task_input: Entity<InputState>,
    /// The box to write a task in one line, and the line while it is closed.
    pub(crate) quick: quick_add::QuickState,
    /// Another workspace is open: what was typed for the one before is dropped.
    clear_task: bool,
    clear_quick: bool,
    pub(crate) task_scroll: ScrollHandle,
    /// The focus handle of each task's row, kept while the task is there.
    pub(crate) task_focus: HashMap<TaskId, controls::RowFocus>,
    /// The place of a row just added, to be scrolled into view when it is drawn.
    pub(crate) task_reveal: Option<usize>,
    /// Whether the completed tasks are shown, and the overdue ones of today. Not saved.
    pub(crate) completed_open: bool,
    pub(crate) overdue_open: bool,
    /// The rows of the list as they were last drawn, to move the focus off one that left.
    pub(crate) rows: Vec<(list::Part, TaskId)>,
    /// What the field for a new task was last set up to ask.
    pub(crate) field_for: SharedString,
    pub(crate) reschedule: Entity<reschedule::Reschedule>,
    pub(crate) panel: task_panel::PanelState,
    pub(crate) picker: move_picker::PickerState,
    /// What is being dragged, and what was measured of the screen to drop it.
    pub(crate) drag: Option<drag::DragState>,
    pub(crate) marks: drag::Marks,
    /// What a screen reader is told of the last thing that was moved.
    pub(crate) announcement: SharedString,
    /// What is arriving, leaving or unfolding on the screens of the tasks.
    pub(crate) motions: motions::Motions,
    /// The notices last drawn, to show them leaving.
    said: Vec<Notice>,
    /// The task whose detail is shown.
    pub(crate) detail: Option<task_detail::TaskDetail>,
    work: Work,
    /// Where the list of versions of a conflict is scrolled to.
    pub(crate) versions_scroll: ScrollHandle,
    /// Where the welcome is scrolled to: its list of recent workspaces may reach below the
    /// window.
    pub(crate) welcome_scroll: ScrollHandle,
    /// Where the list of recent workspaces is scrolled to, on its own.
    pub(crate) recent_scroll: ScrollHandle,
    /// The opening in the background. Dropping it throws its result away.
    open_task: Option<Task<()>>,
    reveal_task: Option<Task<()>>,
    /// The publications waiting, and the timer that starts one after a quiet moment.
    publishing: PublishQueue,
    debounce: Option<Task<()>>,
    /// The window is waiting for a publication before it closes.
    closing: Option<Task<()>>,
    toggle_focus: FocusHandle,
    /// The time the clock shows. It changes when the minute does, and only then.
    pub(crate) moment: Moment,
    pub(crate) time: TimeSource,
    /// The one field in motion of the window: Python on the welcome, the day on Home.
    pub(crate) field: Entity<CellField>,
    sidebar: Entity<Panel<sidebar::SidebarProps>>,
    pub(crate) clock: Entity<Panel<home::ClockProps>>,
    pub(crate) axis: Entity<Panel<home::AxisProps>>,
    pub(crate) logo: Entity<Panel<welcome::LogoProps>>,
    _subscription: Subscription,
    _task_entry: Subscription,
    _appearance: Subscription,
    _activation: Subscription,
    _clock: Task<()>,
}

impl AppView {
    pub fn new(session: Session, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with_time(session, Rc::new(Moment::now), window, cx)
    }

    pub fn with_time(
        session: Session,
        time: TimeSource,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::with_work(session, time, Work::real(), window, cx)
    }

    pub fn with_work(
        mut session: Session,
        time: TimeSource,
        work: Work,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Reopening the last workspace is slow, so it does not hold the window up.
        let last = session.begin_last_workspace();
        let language = session.language();
        gpui_kit::component::set_locale(locale(language));
        theme::apply_theme(session.theme(), window.appearance(), cx);
        motion::apply_motion(session.motion(), cx);
        let path_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(text::path_placeholder(language)));
        let subscription = cx.subscribe_in(&path_input, window, |this, _, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.submit_typed(window, cx);
            }
        });
        let task_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(text::add_task(language)));
        let task_entry = cx.subscribe_in(&task_input, window, |this, _, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.add_task(window, cx);
            }
        });
        let quick = quick_add::QuickState::new(window, cx, text::quick_placeholder(language));
        let appearance = cx.observe_window_appearance(window, |this, window, cx| {
            this.system_appearance_changed(window.appearance(), cx);
        });
        // Back on the window after the computer slept: the clock may be minutes behind.
        let activation = cx.observe_window_activation(window, |this, _, cx| this.refresh_clock(cx));
        // App-level handlers, so they run whichever control has the focus (or none).
        let view = cx.weak_entity();
        App::on_action(cx, {
            let view = view.clone();
            move |_: &ToggleSidebar, cx| {
                view.update(cx, |this, cx| {
                    if !this.quick.open {
                        this.toggle_sidebar(cx)
                    }
                })
                .ok();
            }
        });
        App::on_action(cx, {
            let view = view.clone();
            move |_: &NewTask, cx| {
                // It opens on the next frame, which has the window.
                view.update(cx, |this, cx| {
                    this.quick.want_open = true;
                    cx.notify();
                })
                .ok();
            }
        });
        App::on_action(cx, {
            let view = view.clone();
            move |action: &Numbered, cx| {
                view.update(cx, |this, cx| {
                    if !this.quick.open {
                        this.numbered_shortcut(action.0, cx)
                    }
                })
                .ok();
            }
        });
        App::on_action(cx, {
            let view = view.clone();
            move |_: &OpenSettings, cx| {
                view.update(cx, |this, cx| {
                    if !this.quick.open {
                        this.go_to(Section::Settings, cx)
                    }
                })
                .ok();
            }
        });

        let moment = time();
        let panel = task_panel::PanelState::new(window, cx);
        let picker = move_picker::PickerState::new(window, cx);
        let toggle_focus = cx.focus_handle();
        let reschedule = cx.new(|cx| {
            let app = view.clone();
            let settings = date_picker::DateSettings {
                today: moment.minute().0,
                first_weekday: session.first_weekday(),
                language,
            };
            reschedule::Reschedule::new(
                settings,
                move |date, window, cx| {
                    app.update(cx, |this, cx| this.reschedule_overdue(date, window, cx))
                        .ok();
                },
                window,
                cx,
            )
        });
        let tones = tones(cx);
        let dark = theme::is_dark(cx);
        let still = false;
        let field = cx.new(|cx| {
            CellField::new(
                Field::Python { dark },
                tones,
                still,
                DEFAULT_FPS,
                window,
                cx,
            )
        });
        let sidebar = cx.new(|_| {
            Panel::new(
                sidebar_props(&session, "", &toggle_focus, &quick.new_task),
                view.clone(),
                sidebar::build,
            )
        });
        let clock = cx.new(|_| {
            Panel::new(
                clock_props(language, &moment, layout::home(0., 0.)),
                view.clone(),
                home::build_clock,
            )
        });
        let axis = cx.new(|_| {
            Panel::new(
                home::AxisProps { field_w: 0. },
                view.clone(),
                home::build_axis,
            )
        });
        let logo = cx.new(|_| {
            Panel::new(
                welcome::LogoProps {
                    language,
                    logo_h: 0.,
                    wordmark_h: 0.,
                    body_px: 0.,
                    pad_top: 0.,
                    pad_bottom: 0.,
                    pad_left: 0.,
                    pad_right: 0.,
                    small: false,
                },
                view.clone(),
                welcome::build_logo,
            )
        });
        let ticker = cx.spawn(async move |this, cx| {
            loop {
                let Ok(wait) = this.read_with(cx, |this, _| (this.time)().until_next_minute())
                else {
                    break;
                };
                cx.background_executor().timer(wait).await;
                if this.update(cx, |this, cx| this.refresh_clock(cx)).is_err() {
                    break;
                }
            }
        });

        // Closing the window by any way but the title bar's button comes here.
        window.on_window_should_close(cx, {
            let view = view.clone();
            move |window, cx| {
                view.update(cx, |this, cx| this.request_close(window, cx))
                    .unwrap_or(true)
            }
        });

        let mut this = Self {
            session,
            manual: None,
            path_input,
            focus_pending: false,
            focus_after_forget: Cell::new(None),
            recent_missing: HashSet::new(),
            recent_checked: None,
            recent_checks: Vec::new(),
            picking: false,
            clear_path: false,
            task_input,
            quick,
            clear_task: false,
            clear_quick: false,
            task_scroll: ScrollHandle::default(),
            task_focus: HashMap::new(),
            task_reveal: None,
            completed_open: false,
            overdue_open: false,
            rows: Vec::new(),
            field_for: text::add_task(language).into(),
            reschedule,
            panel,
            picker,
            drag: None,
            marks: drag::Marks::default(),
            announcement: SharedString::default(),
            motions: motions::Motions::default(),
            said: Vec::new(),
            detail: None,
            work,
            versions_scroll: ScrollHandle::default(),
            welcome_scroll: ScrollHandle::default(),
            recent_scroll: ScrollHandle::default(),
            open_task: None,
            reveal_task: None,
            publishing: PublishQueue::default(),
            debounce: None,
            closing: None,
            toggle_focus,
            moment,
            time,
            field,
            sidebar,
            clock,
            axis,
            logo,
            _subscription: subscription,
            _task_entry: task_entry,
            _appearance: appearance,
            _activation: activation,
            _clock: ticker,
        };
        this.start_opening(last, cx);
        this
    }

    /// The system theme only matters while the preference is `System`.
    fn system_appearance_changed(&mut self, appearance: WindowAppearance, cx: &mut Context<Self>) {
        if self.session.theme() == ThemePreference::System {
            theme::apply_theme(ThemePreference::System, appearance, cx);
        }
    }

    /// Reads the time again. Only a change of minute (or day) redraws anything.
    fn refresh_clock(&mut self, cx: &mut Context<Self>) {
        let now = (self.time)();
        if now.minute() != self.moment.minute() {
            self.moment = now;
            cx.notify();
        }
    }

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
    fn numbered_shortcut(&mut self, index: usize, cx: &mut Context<Self>) {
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
    fn check_recent(&mut self, cx: &mut Context<Self>) {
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
    fn forget_recent_checks(&mut self) {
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
    fn start_opening(&mut self, started: Option<Started>, cx: &mut Context<Self>) {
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
    fn entered(&mut self, cx: &mut Context<Self>) {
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

    /// Something of the workspace changed: the copy in the folder is updated once things
    /// are quiet for a moment.
    pub(crate) fn changed(&mut self, cx: &mut Context<Self>) {
        if !self.session.is_dirty() {
            return;
        }
        self.debounce = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PUBLISH_DELAY).await;
            this.update(cx, |this, cx| this.publish_now(cx)).ok();
        }));
    }

    /// Asks for the publication of whatever is pending and starts it if it is its turn.
    fn publish_now(&mut self, cx: &mut Context<Self>) {
        self.debounce = None;
        if let Some(job) = self.session.take_publish_job() {
            self.publishing.request(job);
        }
        self.pump_publish(cx);
    }

    /// One publication at a time, in the whole application.
    fn pump_publish(&mut self, cx: &mut Context<Self>) {
        let Some(job) = self.publishing.next() else {
            return;
        };
        let work = (self.work.publish)(cx, job);
        cx.spawn(async move |this, cx| {
            let result = work.await;
            this.update(cx, |this, cx| this.publish_finished(result, cx))
                .ok();
        })
        .detach();
    }

    fn publish_finished(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        self.publishing.finished(result.is_ok());
        match result {
            Ok(()) => self.session.publish_succeeded(),
            Err(detail) => {
                eprintln!("{}: could not publish the copy: {detail}", text::APP_TITLE);
                self.session.publish_failed();
            }
        }
        cx.notify();
        self.pump_publish(cx);
    }

    /// The window was asked to close. `true` if it can, now. With something to publish (or
    /// that failed earlier: one more attempt) it waits for it, at most `CLOSE_WAIT`, and
    /// closes by itself: what is left is found the next time the workspace is opened.
    pub fn request_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.closing.is_some() {
            return false;
        }
        // What is written in the detail and not saved yet.
        self.flush_detail(window, cx);
        self.publishing.retry_failed();
        self.publish_now(cx);
        if self.publishing.is_idle() {
            return true;
        }
        self.closing = Some(cx.spawn_in(window, async move |this, cx| {
            let polls = CLOSE_WAIT.as_millis() / CLOSE_POLL.as_millis();
            for _ in 0..polls {
                let idle = this
                    .read_with(cx, |this, _| this.publishing.is_idle())
                    .unwrap_or(true);
                if idle {
                    break;
                }
                cx.background_executor().timer(CLOSE_POLL).await;
            }
            this.update_in(cx, |_, window, _| window.remove_window())
                .ok();
        }));
        false
    }

    /// The field takes what the screen shows (or stops when it shows none) and the colors of
    /// the theme. Cheap when nothing changed: it runs on every frame.
    fn drive_field(&mut self, shown: Option<Field>, window: &mut Window, cx: &mut Context<Self>) {
        let tones = tones(cx);
        self.field.update(cx, |field, cx| {
            field.set_tones(tones, cx);
            if let Some(shown) = shown {
                field.set_field(shown, cx);
            }
            field.set_still(shown.is_none(), window, cx);
        });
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

fn locale(language: Language) -> &'static str {
    match language {
        Language::Es => "es",
        Language::En => "en",
    }
}

/// Past is grey, now is the one orange, what comes is ink.
fn tones(cx: &App) -> Tones {
    let p = theme::palette(cx);
    Tones {
        past: color(p.past),
        now: color(p.signal),
        next: color(p.ink),
    }
}

fn sidebar_props(
    session: &Session,
    name: &str,
    toggle: &FocusHandle,
    new_task: &FocusHandle,
) -> sidebar::SidebarProps {
    sidebar::SidebarProps {
        language: session.language(),
        name: name.to_string(),
        collapsed: session.sidebar_collapsed(),
        section: session.section,
        toggle: toggle.clone(),
        new_task: new_task.clone(),
    }
}

fn clock_props(language: Language, moment: &Moment, lay: layout::Home) -> home::ClockProps {
    let (weekday, date) = moment.date_parts(language);
    home::ClockProps {
        language,
        time: moment.time_text(),
        weekday,
        date,
        date_label: moment.date_text(language),
        clock_h: lay.clock_h,
        stacked: lay.stacked,
    }
}

fn settings_props(
    session: &Session,
    moment: &Moment,
    lay: layout::Settings,
) -> settings::SettingsProps {
    settings::SettingsProps {
        language: session.language(),
        saved_language: session.saved_language(),
        theme: session.theme(),
        motion: session.motion(),
        first: session.first_weekday(),
        week: moment.week(session.first_weekday()),
        layout: lay,
    }
}

impl AppView {
    /// What rows and numbers on screen are of: another workspace, list, day or language.
    fn sync_epoch(&mut self, cx: &mut Context<Self>) {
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

/// The size the screens get. Where the application draws its own frame (Linux), the window
/// also holds the shadow and a line around it.
fn inner_size(window: &Window) -> (f32, f32) {
    let size = inner_bounds(window).size;
    (f32::from(size.width), f32::from(size.height))
}

/// Where the screens are in the window.
pub(crate) fn inner_bounds(window: &Window) -> Bounds<Pixels> {
    let viewport = window.viewport_size();
    let frame = window_paddings(window);
    let side = |padding: Pixels| {
        let padding = f32::from(padding);
        if padding > 0. { padding + 1. } else { 0. }
    };
    Bounds::new(
        point(px(side(frame.left)), px(side(frame.top))),
        size(
            viewport.width - px(side(frame.left) + side(frame.right)),
            viewport.height - px(side(frame.top) + side(frame.bottom)),
        ),
    )
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.focus_pending && self.manual.is_some() {
            self.focus_pending = false;
            self.path_input
                .update(cx, |input, cx| input.focus(window, cx));
        }
        if self.clear_path {
            self.clear_path = false;
            self.path_input
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
        if self.clear_task {
            self.clear_task = false;
            self.task_input
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
        if self.clear_quick {
            self.clear_quick = false;
            self.quick_clear(window, cx);
        }
        self.sync_quick(window, cx);
        if !matches!(self.session.section, Section::Tasks(_)) {
            self.reset_panel();
        }
        // What the workspace had on the way does not wait for another one.
        if !matches!(self.session.screen, Screen::Workspace(_)) || self.session.opening().is_some()
        {
            self.motions.reset();
            self.said.clear();
        }
        // A drag that ended without a drop, as one let go outside the window.
        if !cx.has_active_drag() {
            self.drag = None;
        }
        self.marks.clear();
        self.sync_epoch(cx);
        if self.detail.is_none() {
            self.motions.steps = Default::default();
        }
        self.sync_detail(window, cx);
        self.sync_step_rows(cx);
        self.sync_menu_motion(window, cx);
        self.follow_rows(window, cx);
        let l = self.session.language();
        let p = theme::palette(cx);
        let (window_w, window_h) = inner_size(window);
        // The welcome starts at its top each time it comes back.
        if !matches!(self.session.screen, Screen::Welcome) {
            self.forget_recent_checks();
            for scroll in [&self.welcome_scroll, &self.recent_scroll] {
                if scroll.offset() != Point::default() {
                    scroll.set_offset(Point::default());
                }
            }
        }

        let body = if self.session.opening().is_some() {
            self.drive_field(None, window, cx);
            parts::fill_space(self.opening_screen(cx)).into_any_element()
        } else {
            match &self.session.screen {
                Screen::Conflict(_) => {
                    self.drive_field(None, window, cx);
                    let (w, h) = (window_w, (window_h - layout::TITLE_BAR).max(0.));
                    parts::fill_space(self.conflict_screen(w, h, window, cx)).into_any_element()
                }
                Screen::Welcome => {
                    self.check_recent(cx);
                    let h = (window_h - layout::TITLE_BAR).max(0.);
                    let props = welcome::logo_props(
                        l,
                        window_w,
                        h,
                        !self.session.recent_workspaces().is_empty(),
                    );
                    self.logo.update(cx, |logo, cx| logo.set(props, cx));
                    let dark = theme::is_dark(cx);
                    self.drive_field(Some(Field::Python { dark }), window, cx);
                    parts::fill_space(self.welcome_screen(window_w, h, window, cx))
                        .into_any_element()
                }
                Screen::Workspace(ws) => {
                    let (name, root) = (ws.name.clone(), ws.root.clone());
                    let collapsed = self.session.sidebar_collapsed();
                    let section = self.session.section;
                    let (w, h) = layout::content(window_w, window_h, collapsed);
                    let moment = self.moment;

                    let props = sidebar_props(
                        &self.session,
                        &name,
                        &self.toggle_focus,
                        &self.quick.new_task,
                    );
                    self.sidebar
                        .update(cx, |sidebar, cx| sidebar.set(props, cx));

                    let content = match section {
                        Section::Home => {
                            let lay = layout::home(w, h);
                            self.drive_field(
                                Some(Field::Day {
                                    now: moment.decimal_hour(),
                                }),
                                window,
                                cx,
                            );
                            self.clock.update(cx, |clock, cx| {
                                clock.set(clock_props(l, &moment, lay), cx)
                            });
                            self.axis.update(cx, |axis, cx| {
                                axis.set(
                                    home::AxisProps {
                                        field_w: lay.field_w,
                                    },
                                    cx,
                                )
                            });
                            self.home_screen(w, h, &name, &root, window, cx)
                        }
                        Section::Tasks(list) => {
                            self.drive_field(None, window, cx);
                            self.tasks_screen(list, w, window, cx)
                        }
                        Section::Settings => {
                            self.drive_field(None, window, cx);
                            // Nothing moves here, so the screen needs no cache.
                            let props = settings_props(&self.session, &moment, layout::settings(w));
                            settings::build(&props, &cx.weak_entity(), window, cx)
                        }
                    };
                    let shown = !self.session.notices().is_empty();
                    let t = self
                        .motions
                        .notices
                        .toward(shown, transitions::CLOSE, window, cx);
                    if shown {
                        self.said = self.session.notices().to_vec();
                    }
                    // The ones that are leaving are only painted.
                    let said = if shown {
                        self.session.notices()
                    } else if t > 0. {
                        self.said.as_slice()
                    } else {
                        &[]
                    };
                    let notice = notices::notices(said, l, p, shown).map(|list| {
                        let list = transitions::arrive(list, t, 0., transitions::SHIFT_PANEL);
                        div()
                            .flex_none()
                            .px(px(scale::MARGIN))
                            .py(px(scale::ROW_PAD))
                            .border_b_1()
                            .border_color(color(p.rule))
                            .child(list)
                    });
                    div()
                        .flex_1()
                        .min_h_0()
                        .h_flex()
                        .child(show(
                            &self.sidebar,
                            StyleRefinement::default()
                                .w(px(layout::nav_width(collapsed)))
                                .h_full()
                                .flex_none(),
                            window,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .min_h_0()
                                .h_full()
                                .v_flex()
                                .children(notice)
                                .child(parts::fill_space(content)),
                        )
                        .into_any_element()
                }
            }
        };

        let quick = self.quick_box((window_w, window_h), window, cx);
        // The library clips with a rectangle, so what touches a window corner rounds it itself.
        let radii = window_corner_radii(window, cx);
        div()
            .size_full()
            .relative()
            .v_flex()
            // Before anything else takes the key: Esc only cancels the drag.
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && this.drag.is_some() {
                    cx.stop_propagation();
                    this.cancel_drag(window, cx);
                }
            }))
            .overflow_hidden()
            .rounded_tl(radii.top_left)
            .rounded_tr(radii.top_right)
            .rounded_bl(radii.bottom_left)
            .rounded_br(radii.bottom_right)
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(title_bar::title_bar(cx, cx.weak_entity()))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .v_flex()
                    .child(body)
                    .children(quick),
            )
            // Said, not shown.
            .child(
                LiveRegion::new("announcement", self.announcement.clone())
                    .absolute()
                    .size_0()
                    .overflow_hidden(),
            )
            .children(self.drag_line(cx))
            .child(self.drag_layer(cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Dirs;
    use crate::state::cause::Cause;
    use gpui_kit::base::Root;
    use gpui_kit::component::{Theme, ThemeMode};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{TestAppContext, px, size};
    use open_productivity_core::Preferences;

    fn dirs(tmp: &tempfile::TempDir) -> Dirs {
        Dirs {
            data: tmp.path().join("data"),
            config: tmp.path().join("config"),
        }
    }

    fn open_view(
        cx: &mut TestAppContext,
        dirs: Dirs,
    ) -> (gpui_kit::WindowHandle<Root>, gpui_kit::Entity<AppView>) {
        open_view_in(cx, dirs, "es")
    }

    /// The system locale is always given, so tests do not depend on the machine's.
    fn open_view_in(
        cx: &mut TestAppContext,
        dirs: Dirs,
        system_locale: &str,
    ) -> (gpui_kit::WindowHandle<Root>, gpui_kit::Entity<AppView>) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            bind_keys(cx);
        });
        let mut view = None;
        let handle = cx.open_window(size(px(1100.), px(720.)), |window, cx| {
            let v = cx.new(|cx| {
                AppView::new(Session::start(dirs, Some(system_locale.into())), window, cx)
            });
            view = Some(v.clone());
            Root::new(v, window, cx)
        });
        (handle, view.unwrap())
    }

    #[gpui_kit::test]
    fn welcome_shows_both_buttons(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, _view) = open_view(cx, dirs(&tmp));
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.find("create").visible());
            assert!(window.find("open").visible());
            assert!(window.try_find("change").is_none());
            assert!(window.try_find("notice").is_none());
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn workspace_view_replaces_welcome_and_can_go_back(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, view) = open_view(cx, dirs(&tmp));
        let root = tmp.path().join("ws").join("Mine");
        cx.update(|cx| {
            view.update(cx, |v, cx| {
                v.apply_choice(true, root.clone(), cx);
                cx.notify();
            })
        });
        cx.run_until_parked();
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.find("change").visible());
            assert!(window.try_find("create").is_none());
            window.click("change", cx);
            assert!(window.find("create").visible());
        })
        .unwrap();
        cx.update(|cx| assert!(matches!(view.read(cx).session.screen, Screen::Welcome)));
    }

    #[gpui_kit::test]
    fn errors_are_drawn_on_the_welcome_screen(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, view) = open_view(cx, dirs(&tmp));
        cx.update(|cx| {
            view.update(cx, |v, cx| {
                v.apply_choice(false, tmp.path().to_path_buf(), cx);
                cx.notify();
            })
        });
        cx.run_until_parked();
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let notice = window.find("notice");
            assert!(notice.visible());
            assert!(notice.label().unwrap().contains("no es un workspace"));
            assert!(window.find("create").visible());
        })
        .unwrap();
    }

    fn fail_picker(cx: &mut TestAppContext, view: &gpui_kit::Entity<AppView>, create: bool) {
        cx.update(|cx| {
            view.update(cx, |v, cx| {
                v.picker_failed(create, "portal missing");
                cx.notify();
            })
        });
    }

    #[gpui_kit::test]
    fn path_field_is_hidden_until_the_picker_fails(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, view) = open_view(cx, dirs(&tmp));
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("path").is_none());
        })
        .unwrap();
        fail_picker(cx, &view, true);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.find("path").visible());
            assert!(window.find("path-submit").visible());
            assert_eq!(
                window.find("notice").label().unwrap(),
                text::cause(Language::Es, &Cause::PickerFailed)
            );
            // The field has the focus as soon as it appears.
            assert_eq!(window.find("path").focused(), Some(true));
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn typing_a_path_and_pressing_enter_creates_the_workspace(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, view) = open_view(cx, dirs(&tmp));
        let root = tmp.path().join("ws").join("Typed");
        fail_picker(cx, &view, true);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.input(&format!("  {}  ", root.display()), cx);
            window.press("enter", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update(|cx| match &view.read(cx).session.screen {
            Screen::Workspace(ws) => assert_eq!(ws.name, "Typed"),
            Screen::Welcome | Screen::Conflict(_) => panic!("expected the workspace"),
        });
        assert!(root.join("workspace.json").exists());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("path").is_none());
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn the_button_acts_like_enter_and_follows_the_last_action(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, view) = open_view(cx, dirs(&tmp));
        let root = tmp.path().join("ws").join("Button");
        fail_picker(cx, &view, true);
        // A second failure from the other button switches the action to "open".
        fail_picker(cx, &view, false);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.input(&root.display().to_string(), cx);
            window.click("path-submit", cx);
        })
        .unwrap();
        cx.run_until_parked();
        // Opening a folder that does not exist is an error, and nothing is created.
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(!root.exists());
            assert!(
                window
                    .find("notice")
                    .label()
                    .unwrap()
                    .contains("No se encontró")
            );
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn a_failed_action_keeps_the_typed_text_and_the_field(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, view) = open_view(cx, dirs(&tmp));
        fail_picker(cx, &view, false);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.input("relative/dir", cx);
            window.press("enter", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let notice = window.find("notice");
            let notice = notice.label().unwrap();
            assert!(notice.contains("no es absoluta"), "{notice}");
            assert_eq!(window.find("path").value(), Some("relative/dir"));
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn the_welcome_is_drawn_in_english(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, _view) = open_view_in(cx, dirs(&tmp), "en-US");
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find("create").label().unwrap(), "Create workspace");
            assert_eq!(window.find("open").label().unwrap(), "Open workspace");
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn a_visible_notice_changes_with_the_language(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, view) = open_view_in(cx, dirs(&tmp), "es");
        cx.update(|cx| {
            view.update(cx, |v, cx| {
                v.apply_choice(false, tmp.path().to_path_buf(), cx);
                cx.notify();
            })
        });
        cx.run_until_parked();
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window
                    .find("notice")
                    .label()
                    .unwrap()
                    .contains("no es un workspace")
            );
            view.update(cx, |v, cx| v.set_language(Some(Language::En), window, cx));
            window.render_frame(cx);
            assert!(
                window
                    .find("notice")
                    .label()
                    .unwrap()
                    .contains("is not a workspace")
            );
            assert_eq!(window.find("create").label().unwrap(), "Create workspace");
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn a_save_warning_is_visible_with_the_workspace_open(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, view) = open_view(cx, dirs(&tmp));
        let root = tmp.path().join("ws").join("Mine");
        cx.update(|cx| view.update(cx, |v, cx| v.apply_choice(true, root.clone(), cx)));
        cx.run_until_parked();
        // The preferences folder becomes unwritable after the workspace is open.
        std::fs::remove_dir_all(tmp.path().join("config")).unwrap();
        std::fs::write(tmp.path().join("config"), "in the way").unwrap();
        cx.update_window(handle.into(), |_, window, cx| {
            view.update(cx, |v, cx| v.set_sidebar_collapsed(true, cx));
            window.render_frame(cx);
            assert!(window.find("change").visible());
            assert!(window.find("notice").visible());
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn the_theme_applies_at_start_and_on_change(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let mut prefs = Preferences::default();
        prefs.theme = ThemePreference::Dark;
        std::fs::create_dir_all(tmp.path().join("config")).unwrap();
        prefs.save(&tmp.path().join("config")).unwrap();
        let (handle, view) = open_view(cx, dirs(&tmp));
        // Already dark before the first draw.
        cx.update(|cx| assert_eq!(Theme::global(cx).mode, ThemeMode::Dark));
        cx.update_window(handle.into(), |_, window, cx| {
            view.update(cx, |v, cx| v.set_theme(ThemePreference::Light, window, cx));
        })
        .unwrap();
        cx.update(|cx| assert_eq!(Theme::global(cx).mode, ThemeMode::Light));
    }

    #[gpui_kit::test]
    fn the_motion_preference_applies_at_start_on_change_and_is_kept(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let mut prefs = Preferences::default();
        prefs.motion = MotionPreference::Still;
        std::fs::create_dir_all(tmp.path().join("config")).unwrap();
        prefs.save(&tmp.path().join("config")).unwrap();
        let (_handle, view) = open_view(cx, dirs(&tmp));
        // Already reduced before the first draw.
        cx.update(|cx| assert!(cx.reduce_motion()));
        cx.update(|cx| {
            view.update(cx, |v, cx| v.set_motion(MotionPreference::System, cx));
            assert_eq!(
                Preferences::load(&tmp.path().join("config")).motion,
                MotionPreference::System
            );
            view.update(cx, |v, cx| v.set_motion(MotionPreference::Still, cx));
            assert!(cx.reduce_motion());
            assert_eq!(view.read(cx).session.motion(), MotionPreference::Still);
            assert_eq!(
                Preferences::load(&tmp.path().join("config")).motion,
                MotionPreference::Still
            );
        });
    }

    #[gpui_kit::test]
    fn the_system_theme_is_followed_only_when_chosen(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, view) = open_view(cx, dirs(&tmp));
        fn change(
            cx: &mut TestAppContext,
            handle: gpui_kit::WindowHandle<Root>,
            view: &gpui_kit::Entity<AppView>,
            preference: ThemePreference,
            appearance: WindowAppearance,
        ) {
            cx.update_window(handle.into(), |_, window, cx| {
                view.update(cx, |v, cx| {
                    v.set_theme(preference, window, cx);
                    v.system_appearance_changed(appearance, cx);
                });
            })
            .unwrap();
        }
        change(
            cx,
            handle,
            &view,
            ThemePreference::System,
            WindowAppearance::Dark,
        );
        cx.update(|cx| assert_eq!(Theme::global(cx).mode, ThemeMode::Dark));
        change(
            cx,
            handle,
            &view,
            ThemePreference::Light,
            WindowAppearance::Dark,
        );
        cx.update(|cx| assert_eq!(Theme::global(cx).mode, ThemeMode::Light));
        change(
            cx,
            handle,
            &view,
            ThemePreference::Dark,
            WindowAppearance::Light,
        );
        cx.update(|cx| assert_eq!(Theme::global(cx).mode, ThemeMode::Dark));
    }
}

#[cfg(test)]
mod nav_tests {
    use super::*;
    use crate::state::Dirs;
    use gpui_kit::base::Root;
    use gpui_kit::component::{Theme, ThemeMode};
    use gpui_kit::test::TestEventExt as _;
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{ElementId, MouseButton, Role, ScrollDelta, TestAppContext, point, px, size};
    use open_productivity_core::Preferences;

    fn dirs(tmp: &tempfile::TempDir) -> Dirs {
        Dirs {
            data: tmp.path().join("data"),
            config: tmp.path().join("config"),
        }
    }

    fn open(
        cx: &mut TestAppContext,
        dirs: Dirs,
    ) -> (gpui_kit::WindowHandle<Root>, Entity<AppView>) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            bind_keys(cx);
        });
        let mut view = None;
        let handle = cx.open_window(size(px(1100.), px(720.)), |window, cx| {
            let v = cx.new(|cx| AppView::new(Session::start(dirs, Some("es".into())), window, cx));
            view = Some(v.clone());
            Root::new(v, window, cx)
        });
        (handle, view.unwrap())
    }

    /// A workspace named "Mine" is the last one, so the app starts inside it.
    fn open_in_workspace(
        cx: &mut TestAppContext,
        tmp: &tempfile::TempDir,
    ) -> (gpui_kit::WindowHandle<Root>, Entity<AppView>) {
        let d = dirs(tmp);
        Session::start(d.clone(), None).create(&tmp.path().join("ws").join("Mine"));
        open(cx, d)
    }

    fn click_label(window: &mut Window, label: &str, cx: &mut App) {
        let at = window.find_by_label(label).bounds().center();
        window.pointer_down(at, MouseButton::Left, cx);
        window.pointer_up(at, MouseButton::Left, cx);
    }

    fn settings_open(window: &Window) -> bool {
        window.try_find("settings").is_some()
    }

    /// Scrolls Settings until `id` is on screen: with three rows in the first group the last
    /// group starts below the fold of a 720 px window.
    fn reveal(window: &mut Window, id: impl Into<ElementId> + Clone, cx: &mut App) {
        for _ in 0..12 {
            if window.find(id.clone()).visible() {
                return;
            }
            window.scroll(
                "settings",
                ScrollDelta::Pixels(point(px(0.), px(-200.))),
                cx,
            );
        }
        panic!("could not bring the control into view");
    }

    /// The abbreviation of each day of the sample ("lun", without the number that follows).
    fn week_labels(window: &Window) -> Vec<String> {
        (0..7_usize)
            .map(|i| {
                let label = window.find(("week-day", i)).label().unwrap().to_string();
                label
                    .rsplit_once(' ')
                    .map_or(label.clone(), |(name, _)| name.into())
            })
            .collect()
    }

    #[gpui_kit::test]
    fn the_sidebar_has_only_the_modules(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, _view) = open_in_workspace(cx, &tmp);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find("workspace-name").label().unwrap(), "Mine");
            assert_eq!(
                window.find_all_by_role(Role::TreeItem).len(),
                3,
                "no modules that do not exist yet"
            );
            assert_eq!(window.find_by_label("Inicio").selected(), Some(true));
            assert_eq!(window.find_by_label("Tareas").selected(), Some(false));
            for list in ["nav-today", "nav-inbox", "nav-scheduled", "nav-all"] {
                assert!(window.try_find(list).is_none(), "{list} is in the panel");
            }
            assert_eq!(
                window.find_by_label("Configuración").selected(),
                Some(false)
            );
            // Home shows what the workspace view always showed.
            assert!(window.find("change").visible());
            assert!(!settings_open(window));
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn clicks_move_between_home_and_settings(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, _view) = open_in_workspace(cx, &tmp);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            click_label(window, "Configuración", cx);
            assert!(settings_open(window));
            assert!(window.try_find("change").is_none());
            assert_eq!(window.find_by_label("Configuración").selected(), Some(true));
            assert_eq!(window.find_by_label("Inicio").selected(), Some(false));
            click_label(window, "Inicio", cx);
            assert!(!settings_open(window));
            assert!(window.find("change").visible());
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn the_sidebar_collapses_with_the_button_and_with_ctrl_b(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, view) = open_in_workspace(cx, &tmp);
        let collapsed =
            |cx: &mut TestAppContext| cx.update(|cx| view.read(cx).session.sidebar_collapsed());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.find("workspace-name").bounds().size.width > px(100.));
            click_label(window, "Contraer barra lateral", cx);
        })
        .unwrap();
        assert!(collapsed(cx));
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            // The name shrinks to its initial; its full name stays as the label.
            assert_eq!(window.find("workspace-name").label().unwrap(), "Mine");
            assert!(window.find("workspace-name").bounds().size.width < px(60.));
            assert!(window.try_find_by_label("Expandir barra lateral").is_some());
            // Collapsed, the items are still there, by name for assistive technology.
            assert!(window.try_find_by_label("Inicio").is_some());
            window.press("ctrl-b", cx);
        })
        .unwrap();
        assert!(!collapsed(cx));
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find_by_label("Contraer barra lateral").is_some());
            window.press("ctrl-b", cx);
        })
        .unwrap();
        assert!(collapsed(cx));
        // Kept for the next start.
        assert!(Preferences::load(&tmp.path().join("config")).sidebar_collapsed);
    }

    #[gpui_kit::test]
    fn ctrl_comma_opens_settings_without_a_previous_click(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, view) = open_in_workspace(cx, &tmp);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.focused(cx).is_none());
            window.press("ctrl-,", cx);
            assert!(settings_open(window));
        })
        .unwrap();
        cx.update(|cx| assert_eq!(view.read(cx).session.section, Section::Settings));
    }

    #[gpui_kit::test]
    fn the_shortcuts_do_nothing_on_the_welcome_screen(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, view) = open(cx, dirs(&tmp));
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.press("ctrl-b", cx);
            window.press("ctrl-,", cx);
            assert!(window.find("create").visible());
        })
        .unwrap();
        cx.update(|cx| {
            let session = &view.read(cx).session;
            assert!(!session.sidebar_collapsed());
            assert_eq!(session.section, Section::Home);
        });
        assert!(!tmp.path().join("config").exists());
    }

    #[gpui_kit::test]
    fn the_shortcuts_work_while_a_control_has_the_focus(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, view) = open_in_workspace(cx, &tmp);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.press("ctrl-,", cx);
            window.press("tab", cx);
            assert!(window.focused(cx).is_some());
            window.press("ctrl-b", cx);
        })
        .unwrap();
        cx.update(|cx| assert!(view.read(cx).session.sidebar_collapsed()));
    }

    #[gpui_kit::test]
    fn the_settings_are_in_two_groups_and_change_the_language_at_once(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, view) = open_in_workspace(cx, &tmp);
        cx.update_window(handle.into(), |_, window, cx| {
            window.press("ctrl-,", cx);
            assert!(window.find("group-device").visible());
            assert!(window.find("group-workspace").visible());
            assert!(
                window
                    .within("group-device")
                    .try_find("language-en")
                    .is_some()
            );
            assert!(
                window
                    .within("group-device")
                    .try_find("theme-dark")
                    .is_some()
            );
            assert!(
                window
                    .within("group-workspace")
                    .try_find(("first-day", 0_usize))
                    .is_some()
            );
            click_label(window, "English", cx);
            window.render_frame(cx);
            assert!(window.try_find_by_label("Home").is_some());
            assert!(window.try_find_by_label("Settings").is_some());
            assert!(window.try_find_by_label("Inicio").is_none());
            assert_eq!(window.find("language-en").checked(), Some(true));
            click_label(window, "Español", cx);
            window.render_frame(cx);
            assert!(window.try_find_by_label("Inicio").is_some());
        })
        .unwrap();
        cx.update(|cx| assert_eq!(view.read(cx).session.saved_language(), Some(Language::Es)));
    }

    #[gpui_kit::test]
    fn theme_and_first_day_apply_at_once_and_are_kept(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, _view) = open_in_workspace(cx, &tmp);
        cx.update_window(handle.into(), |_, window, cx| {
            window.press("ctrl-,", cx);
            assert_eq!(window.find("theme-system").checked(), Some(true));
            window.click("theme-dark", cx);
            assert_eq!(window.find("theme-dark").checked(), Some(true));
            assert_eq!(window.find("theme-system").checked(), Some(false));
            assert_eq!(
                week_labels(window),
                ["lun", "mar", "mié", "jue", "vie", "sáb", "dom"]
            );
            reveal(window, ("first-day", 6_usize), cx);
            window.click(("first-day", 6_usize), cx);
            assert_eq!(
                week_labels(window),
                ["dom", "lun", "mar", "mié", "jue", "vie", "sáb"]
            );
            reveal(window, ("first-day", 2_usize), cx);
            window.click(("first-day", 2_usize), cx);
            assert_eq!(
                week_labels(window),
                ["mié", "jue", "vie", "sáb", "dom", "lun", "mar"]
            );
            assert_eq!(window.find(("first-day", 2_usize)).checked(), Some(true));
        })
        .unwrap();
        cx.update(|cx| assert_eq!(Theme::global(cx).mode, ThemeMode::Dark));

        // A new session over the same folders finds all of it.
        let session = Session::start(dirs(&tmp), Some("es".into()));
        assert_eq!(session.theme(), ThemePreference::Dark);
        assert_eq!(session.first_weekday(), Weekday::Wednesday);
    }

    #[gpui_kit::test]
    fn language_is_kept_for_the_next_session(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, _view) = open_in_workspace(cx, &tmp);
        cx.update_window(handle.into(), |_, window, cx| {
            window.press("ctrl-,", cx);
            window.click("language-en", cx);
            assert_eq!(window.find("language-system").checked(), Some(false));
        })
        .unwrap();
        let session = Session::start(dirs(&tmp), Some("es".into()));
        assert_eq!(session.language(), Language::En);
    }

    #[gpui_kit::test]
    fn the_first_day_follows_the_workspace_that_is_opened(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, view) = open_in_workspace(cx, &tmp);
        let other = tmp.path().join("ws").join("Other");
        cx.update_window(handle.into(), |_, window, cx| {
            window.press("ctrl-,", cx);
            reveal(window, ("first-day", 6_usize), cx);
            window.click(("first-day", 6_usize), cx);
            click_label(window, "Inicio", cx);
            window.click("change", cx);
        })
        .unwrap();
        cx.update(|cx| {
            view.update(cx, |v, cx| {
                v.apply_choice(true, other.clone(), cx);
                cx.notify();
            })
        });
        cx.run_until_parked();
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            // Back on Home of the new workspace, which still starts on Monday.
            assert!(!settings_open(window));
            window.press("ctrl-,", cx);
            assert_eq!(window.find(("first-day", 0_usize)).checked(), Some(true));
            assert_eq!(week_labels(window)[0], "lun");
            window.press("ctrl-,", cx);
            click_label(window, "Inicio", cx);
            window.click("change", cx);
        })
        .unwrap();
        cx.update(|cx| {
            view.update(cx, |v, cx| {
                v.apply_choice(false, tmp.path().join("ws").join("Mine"), cx);
                cx.notify();
            })
        });
        cx.run_until_parked();
        cx.update_window(handle.into(), |_, window, cx| {
            window.press("ctrl-,", cx);
            assert_eq!(week_labels(window)[0], "dom");
        })
        .unwrap();
    }

    fn tab_to(window: &mut Window, id: impl Into<ElementId> + Clone, cx: &mut App) {
        for _ in 0..40 {
            if window.find(id.clone()).focused() == Some(true) {
                return;
            }
            window.press("tab", cx);
        }
        panic!("Tab never reached the control");
    }

    #[gpui_kit::test]
    fn the_sidebar_works_with_the_keyboard(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, view) = open_in_workspace(cx, &tmp);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            // The toggle comes first, then the sections in order.
            tab_to(window, "nav-settings", cx);
            window.press("enter", cx);
            assert!(settings_open(window));
            assert_eq!(window.find_by_label("Configuración").selected(), Some(true));
            // The button of the new task is between the sections and the settings.
            window.press("shift-tab", cx);
            assert_eq!(window.find("nav-new-task").focused(), Some(true));
            window.press("shift-tab", cx);
            window.press("enter", cx);
            assert!(window.try_find("tasks").is_some());
            assert_eq!(window.find("nav-tasks").selected(), Some(true));
            assert_eq!(
                window.find("nav-today").selected(),
                Some(true),
                "Today the first time"
            );
            window.press("shift-tab", cx);
            window.press("enter", cx);
            assert!(window.try_find("tasks").is_none());
            assert!(!settings_open(window));
            // The toggle button, with Enter and with Space.
            tab_to(window, "collapse", cx);
            window.press("enter", cx);
            assert!(window.try_find_by_label("Expandir barra lateral").is_some());
            window.press("space", cx);
            assert!(window.try_find_by_label("Contraer barra lateral").is_some());
        })
        .unwrap();
        cx.update(|cx| assert!(!view.read(cx).session.sidebar_collapsed()));
    }

    #[gpui_kit::test]
    fn every_option_works_with_the_keyboard(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, view) = open_in_workspace(cx, &tmp);
        cx.update_window(handle.into(), |_, window, cx| {
            window.press("ctrl-,", cx);
            tab_to(window, "language-en", cx);
            window.press("enter", cx);
            assert_eq!(window.find("language-en").checked(), Some(true));
            tab_to(window, "theme-dark", cx);
            window.press("space", cx);
            assert_eq!(window.find("theme-dark").checked(), Some(true));
            // Only the chosen option is a tab stop; the arrows move within the group.
            tab_to(window, ("first-day", 0_usize), cx);
            window.press("right", cx);
            window.press("right", cx);
            window.press("right", cx);
            window.press("space", cx);
            assert_eq!(window.find(("first-day", 3_usize)).checked(), Some(true));
            assert_eq!(week_labels(window)[0], "Thu");
            window.press("right", cx);
            window.press("right", cx);
            window.press("enter", cx);
            assert_eq!(week_labels(window)[0], "Sat");
        })
        .unwrap();
        cx.update(|cx| {
            let session = &view.read(cx).session;
            assert_eq!(session.saved_language(), Some(Language::En));
            assert_eq!(session.theme(), ThemePreference::Dark);
            assert_eq!(session.first_weekday(), Weekday::Saturday);
        });
    }

    #[gpui_kit::test]
    fn notices_are_shown_in_both_sections_above_the_content(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, view) = open_in_workspace(cx, &tmp);
        // The preferences folder becomes unwritable after the workspace is open.
        std::fs::remove_dir_all(tmp.path().join("config")).unwrap();
        std::fs::write(tmp.path().join("config"), "in the way").unwrap();
        cx.update(|cx| view.update(cx, |v, cx| v.set_sidebar_collapsed(true, cx)));
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let home = window.find("notice");
            assert!(home.visible());
            assert!(home.bounds().origin.y < window.find("change").bounds().origin.y);
            window.press("ctrl-,", cx);
            let settings = window.find("notice");
            assert!(settings.visible());
            assert!(settings.bounds().origin.y < window.find("group-device").bounds().origin.y);
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn settings_scroll_when_the_window_is_low(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, _view) = open_in_workspace(cx, &tmp);
        cx.update_window(handle.into(), |_, window, cx| {
            window.press("ctrl-,", cx);
        })
        .unwrap();
        cx.simulate_window_resize(handle.into(), size(px(900.), px(360.)));
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let before = window.find(("week-day", 6_usize)).bounds().origin.y;
            assert!(before > px(360.), "the last row starts below the window");
            window.scroll(
                "settings",
                ScrollDelta::Pixels(point(px(0.), px(-600.))),
                cx,
            );
            let after = window.find(("week-day", 6_usize)).bounds().origin.y;
            assert!(after < before, "{after:?} < {before:?}");
        })
        .unwrap();
    }
}

#[cfg(test)]
mod screen_tests;
