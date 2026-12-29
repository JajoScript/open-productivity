// SPDX-License-Identifier: GPL-3.0-or-later

use gpui_kit::component::{Icon, IconName, StyledExt as _};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, FocusHandle, FontWeight, Role, TestSupportExt as _, WeakEntity, Window, div,
    px,
};

use open_productivity_core::Language;

use crate::app::view::AppView;
use crate::app::view::commands::PROMPT_ICON;
use crate::components::controls::icon_button::IconButton;
use crate::components::controls::nav::NavItem;
use crate::design::fonts;
use crate::design::scale::*;
use crate::design::theme::{self, color};
use crate::screens::tasks::task_panel::LINES_ICON;
use crate::state::Section;
use crate::text;

#[derive(Clone, PartialEq)]
pub struct SidebarProps {
    pub language: Language,
    pub name: String,
    pub collapsed: bool,
    pub section: Section,
    /// The toggle moves in the tree when the sidebar resizes; this handle is what keeps the
    /// keyboard focus on it.
    pub toggle: FocusHandle,
    /// The button of the commands: where the focus goes back to when nothing else can take it.
    pub commands: FocusHandle,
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
                .child({
                    let app = app.clone();
                    NavItem::new(
                        "nav-tasks",
                        text::nav_tasks(l),
                        Icon::default().data(LINES_ICON),
                        matches!(props.section, Section::Tasks(_)),
                        collapsed,
                    )
                    .on_press(move |_, cx| {
                        app.update(cx, |this, cx| this.open_tasks(cx)).ok();
                    })
                }),
        )
        .child(div().flex_1())
        .child({
            let app = app.clone();
            div().border_t_1().border_color(rule).child(
                NavItem::new(
                    "nav-commands",
                    text::commands(l),
                    Icon::default().data(PROMPT_ICON),
                    false,
                    collapsed,
                )
                .action()
                .focus(props.commands.clone())
                .on_press(move |window, cx| {
                    app.update(cx, |this, cx| this.open_palette(window, cx))
                        .ok();
                }),
            )
        })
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
