// SPDX-License-Identifier: GPL-3.0-or-later

//! The commands of the application: each is declared once, here, with its name, group, icon,
//! shortcut and action. The palette lists whatever `AppView::commands` gives; a new command
//! is a new entry in that function and nothing else.

use std::rc::Rc;

use gpui_kit::component::{Icon, IconName};
use gpui_kit::{Context, Window};
use open_productivity_core::ThemePreference;

use super::AppView;
use super::actions::{NewTask, Numbered, OpenSearch, OpenSettings, ToggleSidebar, UndoLast};
use crate::design::theme;
use crate::screens::tasks::task_panel::{
    GROUP_ICON, INBOX_ICON, LINES_ICON, SCHEDULED_ICON, SUBGROUP_ICON, TODAY_ICON,
};
use crate::screens::tasks::view_switch::view_icon;
use crate::state::{Section, TaskList};
use crate::text;

macro_rules! icon {
    ($shapes:literal) => {
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3">"#,
            $shapes,
            "</svg>"
        )
        .as_bytes()
    };
}

/// A prompt: the mark of the commands.
pub(crate) const PROMPT_ICON: &[u8] = icon!(r#"<path d="M2 4l4 4-4 4M8 13h6"/>"#);
const UNDO_ICON: &[u8] = icon!(r#"<path d="M5.5 2.5 2 6l3.5 3.5M2 6h7a4.5 4.5 0 0 1 0 9H6"/>"#);
const THEME_ICON: &[u8] = icon!(r#"<circle cx="8" cy="8" r="6"/><path d="M8 2a6 6 0 0 1 0 12z"/>"#);
const EXPORT_ICON: &[u8] = icon!(r#"<path d="M8 10V1.5M4.5 5 8 1.5 11.5 5M2 10v4.5h12V10"/>"#);
const WORKSPACE_ICON: &[u8] =
    icon!(r#"<path d="M2 5.5h11M10.5 3 13 5.5 10.5 8M14 10.5H3M5.5 8 3 10.5 5.5 13"/>"#);

/// Where a command is listed, in the order of the palette.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Category {
    Tasks,
    GoTo,
    View,
    App,
}

pub(crate) type Run = Rc<dyn Fn(&mut AppView, &mut Window, &mut Context<AppView>)>;

pub(crate) struct Command {
    pub name: String,
    pub group: Category,
    pub icon: Icon,
    /// The action whose key is shown: the key is read from the keymap, not written here.
    pub shortcut: Option<Box<dyn gpui_kit::Action>>,
    /// Whether it can be used now. What cannot is not listed.
    pub available: bool,
    pub run: Run,
}

impl Command {
    fn new(
        name: impl Into<String>,
        group: Category,
        icon: impl Into<Icon>,
        run: impl Fn(&mut AppView, &mut Window, &mut Context<AppView>) + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            group,
            icon: icon.into(),
            shortcut: None,
            available: true,
            run: Rc::new(run),
        }
    }

    fn key(mut self, action: impl gpui_kit::Action) -> Self {
        self.shortcut = Some(action.boxed_clone());
        self
    }

    fn when(mut self, available: bool) -> Self {
        self.available = available;
        self
    }
}

impl AppView {
    /// Every command, in the order the palette shows them.
    pub(crate) fn commands(&self) -> Vec<Command> {
        use Category::{App, GoTo, Tasks, View};
        let l = self.session.language();
        let mut all = vec![
            Command::new(
                text::new_task(l),
                Tasks,
                IconName::Plus,
                |this, window, cx| this.open_quick(window, cx),
            )
            .key(NewTask),
            Command::new(
                text::command_search(l),
                Tasks,
                IconName::Search,
                |this, window, cx| this.open_search(window, cx),
            )
            .key(OpenSearch),
            Command::new(
                text::command_undo(l),
                Tasks,
                Icon::default().data(UNDO_ICON),
                |this, window, cx| this.undo_last(false, window, cx),
            )
            .key(UndoLast)
            .when(self.session.can_undo()),
            Command::new(
                text::new_group(l),
                Tasks,
                Icon::default().data(GROUP_ICON),
                |this, window, cx| this.start_new_group(window, cx),
            ),
            Command::new(
                text::command_go_home(l),
                GoTo,
                gpui_kit::assets::IconName::House,
                |this, window, cx| this.go_from_palette(Section::Home, window, cx),
            ),
        ];
        for (at, list) in TaskList::ALL.into_iter().enumerate() {
            let icon = match list {
                TaskList::Today => TODAY_ICON,
                TaskList::Inbox => INBOX_ICON,
                TaskList::Scheduled => SCHEDULED_ICON,
                _ => LINES_ICON,
            };
            all.push(
                Command::new(
                    text::list_title(l, list),
                    GoTo,
                    Icon::default().data(icon),
                    move |this, window, cx| this.go_from_palette(Section::Tasks(list), window, cx),
                )
                .key(Numbered(at)),
            );
        }
        // The groups in the order of the tree, each followed by its subgroups.
        let groups = self.session.groups();
        for top in groups.iter().filter(|group| group.parent.is_none()) {
            let under = groups.iter().filter(|group| group.parent == Some(top.id));
            for group in std::iter::once(top).chain(under) {
                let id = group.id;
                let icon = if group.parent.is_some() {
                    SUBGROUP_ICON
                } else {
                    GROUP_ICON
                };
                all.push(Command::new(
                    self.group_path(id),
                    GoTo,
                    Icon::default().data(icon),
                    move |this, window, cx| {
                        this.go_from_palette(Section::Tasks(TaskList::Group(id)), window, cx)
                    },
                ));
            }
        }
        let collapsed = self.session.sidebar_collapsed();
        all.extend([Command::new(
            text::command_go_settings(l),
            GoTo,
            IconName::Settings,
            |this, window, cx| this.go_from_palette(Section::Settings, window, cx),
        )
        .key(OpenSettings)]);
        if let Section::Tasks(list) = self.session.section {
            let now = self.session.task_view(list);
            for view in self.session.task_views(list) {
                all.push(
                    Command::new(
                        text::command_view_as(l, view),
                        View,
                        view_icon(view),
                        move |this, window, cx| {
                            this.choose_view(list, view, cx);
                            // The row that had the focus is not drawn any more.
                            this.focus_somewhere_alive(window, cx)
                        },
                    )
                    .when(view != now),
                );
            }
        }
        all.extend([
            Command::new(
                if collapsed {
                    text::command_show_sidebar(l)
                } else {
                    text::command_collapse_sidebar(l)
                },
                App,
                if collapsed {
                    IconName::PanelLeftOpen
                } else {
                    IconName::PanelLeftClose
                },
                |this, _, cx| this.toggle_sidebar(cx),
            )
            .key(ToggleSidebar),
            Command::new(
                text::command_switch_theme(l),
                App,
                Icon::default().data(THEME_ICON),
                |this, window, cx| {
                    let next = if theme::is_dark(cx) {
                        ThemePreference::Light
                    } else {
                        ThemePreference::Dark
                    };
                    this.set_theme(next, window, cx)
                },
            ),
            Command::new(
                text::command_export(l),
                App,
                Icon::default().data(EXPORT_ICON),
                |this, window, cx| {
                    // The settings are where the export says how it went, and where its typed
                    // path is if the system dialog cannot open.
                    this.go_to(Section::Settings, cx);
                    this.start_export(window, cx)
                },
            )
            .when(!self.export.busy() && !self.export.field),
            Command::new(
                text::command_open_workspace(l),
                App,
                Icon::default().data(WORKSPACE_ICON),
                |this, _, cx| this.leave_workspace(cx),
            ),
        ]);
        all
    }
}
