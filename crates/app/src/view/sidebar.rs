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
use crate::state::Section;
use crate::theme::{self, color};
use crate::{fonts, text};

/// A box with a check. Written here: the icons the application carries do not have it.
const TASKS_ICON: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="3" y="3" width="18" height="18"/><path d="m7 12 3.5 3.5L17 8.5"/></svg>"#;

#[derive(Clone, PartialEq)]
pub struct SidebarProps {
    pub language: Language,
    pub name: String,
    pub collapsed: bool,
    pub section: Section,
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
                .child(
                    NavItem::new(
                        "nav-tasks",
                        text::nav_tasks(l),
                        Icon::default().data(TASKS_ICON),
                        props.section == Section::Tasks,
                        collapsed,
                    )
                    .on_press(go(Section::Tasks)),
                ),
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
