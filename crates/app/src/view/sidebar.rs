// SPDX-License-Identifier: GPL-3.0-or-later

use gpui_kit::component::{Icon, IconName, StyledExt as _};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, FocusHandle, FontWeight, Role, TestSupportExt as _, WeakEntity, Window, div,
    px,
};

use open_productivity_core::Language;

use super::AppView;
use super::controls::{IconButton, NavItem};
use super::scale::*;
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
const LINES_ICON: &[u8] =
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

fn list_item(list: TaskList) -> (&'static str, &'static [u8]) {
    match list {
        TaskList::Today => ("nav-today", TODAY_ICON),
        TaskList::Inbox => ("nav-inbox", INBOX_ICON),
        TaskList::Scheduled => ("nav-scheduled", SCHEDULED_ICON),
        TaskList::All => ("nav-all", LINES_ICON),
    }
}

#[derive(Clone, PartialEq)]
pub struct SidebarProps {
    pub language: Language,
    pub name: String,
    pub collapsed: bool,
    pub section: Section,
    /// The pending tasks of each list, in the order of `TaskList::ALL`; `None` if unknown.
    pub pending: Option<[usize; 4]>,
    /// The toggle moves in the tree when the sidebar resizes; this handle is what keeps the
    /// keyboard focus on it.
    pub toggle: FocusHandle,
}

pub fn build(
    props: &SidebarProps,
    app: &WeakEntity<AppView>,
    _: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let p = theme::palette(cx);
    let l = props.language;
    let collapsed = props.collapsed;
    let rule = color(p.rule);

    let go = |section: Section| {
        let app = app.clone();
        move |_: &mut Window, cx: &mut App| {
            app.update(cx, |this, cx| this.go_to(section, cx)).ok();
        }
    };
    // Where it sits depends on the state, so it is made where it is used.
    let toggle = || {
        let app = app.clone();
        let (icon, name) = if collapsed {
            (IconName::PanelLeftOpen, text::sidebar_expand(l))
        } else {
            (IconName::PanelLeftClose, text::sidebar_collapse(l))
        };
        IconButton::new("collapse", name, icon)
            .focus(props.toggle.clone())
            .on_press(move |_, cx| {
                app.update(cx, |this, cx| this.toggle_sidebar(cx)).ok();
            })
    };

    // Collapsed, the name shows only its initial; the full name stays as the label.
    let shown = if collapsed {
        props
            .name
            .chars()
            .next()
            .map(String::from)
            .unwrap_or_default()
    } else {
        props.name.clone()
    };
    let name = div()
        .id("workspace-name")
        .test_support()
        .role(Role::Heading)
        .aria_label(props.name.clone())
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .font_family(fonts::DISPLAY)
        .font_weight(FontWeight::EXTRA_BOLD)
        .text_size(px(TEXT))
        .child(shown);

    let header = div()
        .h_flex()
        .flex_none()
        .h(px(HEADER_HEIGHT))
        .items_center()
        .border_b_1()
        .border_color(rule)
        .map(|this| {
            if collapsed {
                this.justify_center().child(name.w_full().text_center())
            } else {
                this.px(px(ITEM_GAP))
                    .gap(px(CONTROL_GAP))
                    .child(name.flex_1())
                    .child(toggle())
            }
        });

    div()
        .size_full()
        .v_flex()
        .bg(color(p.paper))
        .text_color(color(p.ink))
        .border_r_1()
        .border_color(rule)
        .child(header)
        .when(collapsed, |this| {
            this.child(
                div()
                    .h_flex()
                    .flex_none()
                    .h(px(NAV_ITEM_HEIGHT))
                    .justify_center()
                    .items_center()
                    .border_b_1()
                    .border_color(rule)
                    .child(toggle()),
            )
        })
        .child(
            div()
                .id("nav")
                .role(Role::Tree)
                .aria_label(text::nav_label(l))
                .v_flex()
                .when(!collapsed, |this| this.pt(px(CONTROL_GAP)))
                .child(
                    NavItem::new(
                        "nav-home",
                        text::nav_home(l),
                        gpui_kit::assets::IconName::House,
                        props.section == Section::Home,
                        collapsed,
                    )
                    .on_press(go(Section::Home)),
                )
                // Only a title: the lists under it are what is opened.
                .when(!collapsed, |this| {
                    this.child(
                        div()
                            .id("nav-tasks")
                            .test_support()
                            .role(Role::Heading)
                            .aria_label(text::nav_tasks(l))
                            .h_flex()
                            .flex_none()
                            .items_center()
                            .h(px(NAV_ITEM_HEIGHT))
                            .px(px(ITEM_GAP))
                            .gap(px(ROW_PAD))
                            .text_size(px(TEXT))
                            .font_weight(FontWeight::BOLD)
                            .child(Icon::default().data(LINES_ICON).size(px(ICON)).flex_none())
                            .child(text::nav_tasks(l)),
                    )
                })
                .children(TaskList::ALL.map(|list| {
                    let (id, icon) = list_item(list);
                    let pending = props.pending.map(|counts| counts[list as usize]);
                    let section = Section::Tasks(list);
                    NavItem::new(
                        id,
                        text::list_title(l, list),
                        Icon::default().data(icon),
                        props.section == section,
                        collapsed,
                    )
                    .named(text::list_name(l, list, pending))
                    .count(pending)
                    .indented()
                    .on_press(go(section))
                })),
        )
        .child(div().flex_1())
        .child(
            div().border_t_1().border_color(rule).child(
                NavItem::new(
                    "nav-settings",
                    text::nav_settings(l),
                    IconName::Settings,
                    props.section == Section::Settings,
                    collapsed,
                )
                .on_press(go(Section::Settings)),
            ),
        )
        .into_any_element()
}
