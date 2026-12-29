// SPDX-License-Identifier: GPL-3.0-or-later

//! `AppView`: the window, which holds the session and decides which screen is on. Its code
//! is in the files of this folder: how it starts (here), what the person can do, drawing, and
//! publishing.

pub(crate) mod actions;
pub(crate) mod commands;
pub(crate) mod draw;
mod export;
#[cfg(test)]
mod nav_tests;
mod publish;
#[cfg(test)]
mod screen_tests;
#[cfg(test)]
mod tests;
pub(crate) mod toast;

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, ElementId, Entity, FocusHandle, ScrollHandle, SharedString, Subscription, Task,
    Window, WindowAppearance,
};

use open_productivity_core::task_lists::Summary;
use open_productivity_core::{TaskId, ThemePreference};

use self::actions::{
    NewTask, Numbered, OpenCommands, OpenSearch, OpenSettings, ToggleSidebar, UndoLast,
};
use self::draw::{clock_props, locale, sidebar_props, tones};
use crate::app::background::Work;
use crate::app::panel::Panel;
use crate::app::work::PublishQueue;
use crate::components::cell_field::{CellField, DEFAULT_FPS};
use crate::components::date_picker;
use crate::design::cells::Field;
use crate::design::motion;
use crate::design::theme::{self};
use crate::screens::tasks::controls::row::RowFocus;
use crate::screens::tasks::{
    board, drag, list, motions, move_picker, reschedule, task_detail, task_panel, view_switch,
};
use crate::screens::{home, layout, palette, quick_add, search, sidebar, welcome};
use crate::state::clock::Moment;
use crate::state::export::Exporting;
use crate::state::notices::Notice;
use crate::state::{Section, Session};
use crate::text;

/// How long an opening takes before the window says what it is waiting for.
const OPENING_WAIT: Duration = Duration::from_millis(400);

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
    /// The export of the settings: what it is waiting for and the row's typed path.
    pub(crate) export: Exporting,
    pub(crate) export_input: Entity<InputState>,
    focus_export_field: bool,
    /// The button "Export…" takes the focus when it is next drawn, after what had it is gone.
    pub(crate) export_button_focus: Cell<bool>,
    /// The typed path was used and the workspace it named is open: the field is emptied
    /// on the next frame, which has the window.
    clear_path: bool,
    /// The field where a task is written.
    pub(crate) task_input: Entity<InputState>,
    /// The box to write a task in one line, and the line while it is closed.
    pub(crate) quick: quick_add::QuickState,
    /// The palette of commands.
    pub(crate) palette: palette::PaletteState,
    /// The box to search the tasks.
    pub(crate) search: search::SearchState,
    /// Another workspace is open: what was typed for the one before is dropped.
    clear_task: bool,
    clear_quick: bool,
    pub(crate) task_scroll: ScrollHandle,
    /// The focus handle of each task's row, kept while the task is there.
    pub(crate) task_focus: HashMap<TaskId, RowFocus>,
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
    /// What the zones of the board of a view keep between frames.
    pub(crate) board: board::BoardState,
    /// Days the range of the week view starts after today, and how many it showed last.
    pub(crate) week_offset: i64,
    pub(crate) week_days: usize,
    /// The menu of views of the list, where there is no room for them in a row.
    pub(crate) view_menu: view_switch::ViewMenu,
    /// What a screen reader is told of the last thing that was moved.
    pub(crate) announcement: SharedString,
    /// The illustration of a list with nothing pending, and what it keeps between frames.
    pub(crate) empty: list::EmptyState,
    /// What is arriving, leaving or unfolding on the screens of the tasks.
    pub(crate) motions: motions::Motions,
    /// The notices last drawn, to show them leaving.
    said: Vec<Notice>,
    /// The notice at the bottom: its time, its buttons and what it was.
    pub(crate) toasts: toast::ToastState,
    /// Ctrl+Z was pressed and is not a field's.
    want_undo: bool,
    /// What the field with the focus held when the window was last drawn.
    field_text: toast::FieldText,
    /// A frame was drawn: the keys of the one before can be asked about.
    drawn: bool,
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
    pub(crate) pending: Entity<Panel<home::PendingProps>>,
    pub(crate) overdue: Entity<Panel<home::OverdueProps>>,
    /// The counts of Home, with the reading of the tasks and the day they were made for.
    pub(crate) summary: Option<((u64, open_productivity_core::dates::Date), Summary)>,
    pub(crate) logo: Entity<Panel<welcome::LogoProps>>,
    _subscription: Subscription,
    _export_subscription: Subscription,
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
        let export_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(text::export_path_placeholder(language))
        });
        let export_subscription = cx.subscribe_in(
            &export_input,
            window,
            |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => this.submit_export(window, cx),
                InputEvent::Change => this.export_field_changed(cx),
                _ => {}
            },
        );
        let task_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(text::add_task(language)));
        let task_entry = cx.subscribe_in(&task_input, window, |this, _, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.add_task(window, cx);
            }
        });
        let quick = quick_add::QuickState::new(window, cx, text::quick_placeholder(language));
        let palette = palette::PaletteState::new(window, cx, text::commands_placeholder(language));
        let search = search::SearchState::new(window, cx, text::search_placeholder(language));
        let appearance = cx.observe_window_appearance(window, |this, window, cx| {
            this.system_appearance_changed(window.appearance(), cx);
        });
        // Back on the window after the computer slept: the clock may be minutes behind.
        let activation = cx.observe_window_activation(window, |this, _, cx| {
            this.refresh_clock(cx);
            this.window_activity_changed(cx);
        });
        // App-level handlers, so they run whichever control has the focus (or none).
        let view = cx.weak_entity();
        App::on_action(cx, {
            let view = view.clone();
            move |_: &ToggleSidebar, cx| {
                view.update(cx, |this, cx| {
                    if !this.quick.open && !this.palette.open && !this.search.open {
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
            move |_: &OpenCommands, cx| {
                // It opens on the next frame, which has the window.
                view.update(cx, |this, cx| {
                    this.palette.want_open = true;
                    cx.notify();
                })
                .ok();
            }
        });
        App::on_action(cx, {
            let view = view.clone();
            move |_: &OpenSearch, cx| {
                // It opens on the next frame, which has the window.
                view.update(cx, |this, cx| {
                    this.search.want_open = true;
                    cx.notify();
                })
                .ok();
            }
        });
        App::on_action(cx, {
            let view = view.clone();
            move |action: &Numbered, cx| {
                view.update(cx, |this, cx| {
                    if !this.quick.open && !this.palette.open && !this.search.open {
                        this.numbered_shortcut(action.0, cx)
                    }
                })
                .ok();
            }
        });
        App::on_action(cx, {
            let view = view.clone();
            move |_: &UndoLast, cx| {
                view.update(cx, |this, cx| {
                    // In a field with text it is the field's: the action goes on to it.
                    if this.field_text == toast::FieldText::Text {
                        // An action that is handled stops here, unless it is let go.
                        cx.propagate();
                        return;
                    }
                    // Done on the next frame, which has the window. The field, if there is
                    // one, does not go back over what it had written.
                    this.want_undo = true;
                    cx.notify();
                })
                .ok();
            }
        });
        App::on_action(cx, {
            let view = view.clone();
            move |_: &OpenSettings, cx| {
                view.update(cx, |this, cx| {
                    if !this.quick.open && !this.palette.open && !this.search.open {
                        this.go_to(Section::Settings, cx)
                    }
                })
                .ok();
            }
        });

        let moment = time();
        let panel = task_panel::PanelState::new(window, cx);
        let picker = move_picker::PickerState::new(window, cx);
        let view_menu = view_switch::ViewMenu::new(window, cx);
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
                sidebar_props(&session, "", &toggle_focus, &palette.button),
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
        let widgets = layout::widgets(0., 0., 0.);
        let pending = cx.new(|_| {
            Panel::new(
                home::PendingProps {
                    language,
                    today: moment.minute().0,
                    summary: None,
                    lay: widgets,
                },
                view.clone(),
                home::build_pending,
            )
        });
        let overdue = cx.new(|_| {
            Panel::new(
                home::OverdueProps {
                    language,
                    summary: None,
                    lay: widgets,
                },
                view.clone(),
                home::build_overdue,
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
            export: Exporting::default(),
            export_input,
            focus_export_field: false,
            export_button_focus: Cell::new(false),
            clear_path: false,
            task_input,
            quick,
            palette,
            search,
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
            board: board::BoardState::default(),
            week_offset: 0,
            week_days: 1,
            view_menu,
            announcement: SharedString::default(),
            empty: list::EmptyState::default(),
            motions: motions::Motions::default(),
            said: Vec::new(),
            toasts: toast::ToastState::new(cx),
            want_undo: false,
            field_text: toast::FieldText::None,
            drawn: false,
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
            pending,
            overdue,
            summary: None,
            logo,
            _subscription: subscription,
            _export_subscription: export_subscription,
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
}
