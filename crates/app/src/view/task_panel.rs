// SPDX-License-Identifier: GPL-3.0-or-later

//! The panel of the tasks: the fixed lists. It stays beside them where there is room, and
//! opens over them where there is not.

use gpui_kit::component::{
    Icon, IconName, StyledExt as _,
    scroll::{Scrollbar, ScrollbarAxis},
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, FocusHandle, FontWeight, Role, ScrollHandle, Subscription,
    TestSupportExt as _, Window, div, px,
};

use super::AppView;
use super::controls::{Chip, IconButton, NavItem};
use super::scale::*;
use super::tasks::pending_in;
use crate::state::{Section, TaskList};
use crate::theme::{self, color};
use crate::{fonts, text};

/// The icons of the lists, written here: the ones the application carries do not have them.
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

/// Lines with their marks: the tasks, and all of them.
pub(super) const LINES_ICON: &[u8] =
    icon!(r#"<path d="M5.5 3.5h9M5.5 8h9M5.5 12.5h9M1.5 3.5h1.5M1.5 8h1.5M1.5 12.5h1.5"/>"#);
/// A calendar with a day.
const TODAY_ICON: &[u8] = icon!(
    r#"<rect x="1.5" y="3" width="13" height="11.5"/><path d="M1.5 6.5h13M5 1.5v3M11 1.5v3"/><rect x="6" y="9" width="4" height="3"/>"#
);
const INBOX_ICON: &[u8] =
    icon!(r#"<path d="M1.5 9.5 3.5 2.5h9l2 7V14h-13z"/><path d="M1.5 9.5h4l1 2h3l1-2h4"/>"#);
const SCHEDULED_ICON: &[u8] = icon!(
    r#"<rect x="1.5" y="3" width="13" height="11.5"/><path d="M1.5 6.5h13M5 1.5v3M11 1.5v3M4.5 9.5h2M9.5 9.5h2M4.5 12h2"/>"#
);

pub(super) struct PanelState {
    /// The panel is open over the list, where it does not fit beside it.
    pub overlay: bool,
    /// On the panel itself, to know whether the focus is in it.
    pub focus: FocusHandle,
    /// The button that opens it.
    pub button: FocusHandle,
    /// The fixed lists, in the order of `TaskList::ALL`.
    lists: [FocusHandle; 4],
    scroll: ScrollHandle,
    _left: Subscription,
}

impl PanelState {
    pub fn new(window: &mut Window, cx: &mut Context<AppView>) -> Self {
        let focus = cx.focus_handle();
        // Tab or a click took the focus somewhere else: nothing is left covering it.
        let left = cx.on_focus_out(&focus, window, |this, _, _, cx| {
            if std::mem::take(&mut this.panel.overlay) {
                cx.notify();
            }
        });
        Self {
            overlay: false,
            focus,
            button: cx.focus_handle().tab_stop(true),
            lists: std::array::from_fn(|_| cx.focus_handle()),
            scroll: ScrollHandle::default(),
            _left: left,
        }
    }
}

fn list_item(list: TaskList) -> (&'static str, &'static [u8]) {
    match list {
        TaskList::Today => ("nav-today", TODAY_ICON),
        TaskList::Inbox => ("nav-inbox", INBOX_ICON),
        TaskList::Scheduled => ("nav-scheduled", SCHEDULED_ICON),
        TaskList::All => ("nav-all", LINES_ICON),
    }
}

impl AppView {
    fn open_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panel.overlay = true;
        let current = TaskList::ALL.iter().position(|&list| list == self.list());
        self.panel.lists[current.unwrap_or(0)].focus(window, cx);
        cx.notify();
    }

    /// The focus goes back to the button that opened it, when the screen is drawn.
    pub(super) fn close_panel(&mut self, cx: &mut Context<Self>) {
        self.panel.overlay = false;
        cx.notify();
    }

    fn choose_list(&mut self, list: TaskList, cx: &mut Context<Self>) {
        self.close_panel(cx);
        self.go_to(Section::Tasks(list), cx);
    }

    /// The button in the header of a list, where the panel is not beside it.
    pub(super) fn lists_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let l = self.session.language();
        let app = cx.weak_entity();
        div()
            .flex_none()
            .child(
                Chip::new("lists", text::lists_button(l))
                    .icon(IconName::ChevronDown)
                    .expanded(self.panel.overlay)
                    .focus(self.panel.button.clone())
                    .on_press(move |window, cx| {
                        app.update(cx, |this, cx| this.open_panel(window, cx)).ok();
                    }),
            )
            .into_any_element()
    }

    /// `over` the list, instead of beside it.
    pub(super) fn task_panel(&mut self, over: bool, cx: &mut Context<Self>) -> AnyElement {
        let l = self.session.language();
        let p = theme::palette(cx);
        let today = self.today();
        let unknown = self.session.tasks_unknown();
        let rule = color(p.rule);

        let close = over.then(|| {
            let app = cx.weak_entity();
            IconButton::new("panel-close", text::close_lists(l), IconName::Close).on_press(
                move |_, cx| {
                    app.update(cx, |this, cx| this.close_panel(cx)).ok();
                },
            )
        });
        let header = div()
            .flex_none()
            .h(px(HEADER_HEIGHT))
            .h_flex()
            .items_center()
            .justify_between()
            .pl(px(ITEM_GAP))
            .pr(px(INLINE_GAP))
            .border_b_1()
            .border_color(rule)
            .child(
                div()
                    .id("panel-title")
                    .test_support()
                    .role(Role::Heading)
                    .aria_label(text::nav_tasks(l))
                    .font_family(fonts::DISPLAY)
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_size(px(TEXT))
                    .child(text::nav_tasks(l)),
            )
            .children(close);

        let lists = TaskList::ALL
            .into_iter()
            .zip(self.panel.lists.clone())
            .map(|(list, focus)| {
                let (id, icon) = list_item(list);
                let pending = (!unknown).then(|| pending_in(self.session.tasks(), list, today));
                let app = cx.weak_entity();
                NavItem::new(
                    id,
                    text::list_title(l, list),
                    Icon::default().data(icon),
                    self.session.section == Section::Tasks(list),
                    false,
                )
                .named(text::list_name(l, list, pending))
                .count(pending)
                .focus(focus)
                .on_press(move |_, cx| {
                    app.update(cx, |this, cx| this.choose_list(list, cx)).ok();
                })
            })
            .collect::<Vec<_>>();

        let body = div().v_flex().py(px(CONTROL_GAP)).child(
            div()
                .id("panel-lists")
                .role(Role::Tree)
                .aria_label(text::lists_button(l))
                .v_flex()
                .children(lists),
        );

        let scroll = self.panel.scroll.clone();
        div()
            .id("task-panel")
            .test_support()
            .role(Role::Navigation)
            .aria_label(text::lists_and_groups(l))
            .track_focus(&self.panel.focus)
            .v_flex()
            .flex_none()
            .h_full()
            .min_h_0()
            .bg(color(p.paper))
            .text_color(color(p.ink))
            .map(|this| {
                if over {
                    this.absolute()
                        .top_0()
                        .left_0()
                        .w(px(PANEL_OVERLAY_WIDTH))
                        .border_1()
                        .border_color(color(p.ink))
                        // What is under it is not pressed through it.
                        .occlude()
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_panel(cx)))
                } else {
                    this.w(px(PANEL_WIDTH)).border_r_1().border_color(rule)
                }
            })
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(
                        div()
                            .id("panel-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&scroll)
                            .child(body),
                    )
                    .child(
                        div().absolute().inset_0().child(
                            Scrollbar::new(&scroll)
                                .id("panel-bar")
                                .axis(ScrollbarAxis::Vertical)
                                .viewport_from_layout(),
                        ),
                    ),
            )
            .into_any_element()
    }
}
