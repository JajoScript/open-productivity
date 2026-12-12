// SPDX-License-Identifier: GPL-3.0-or-later

use gpui_kit::component::{
    Collapsible as _, Icon, IconName, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    sidebar::{Sidebar, SidebarItem as _, SidebarMenu, SidebarMenuItem},
};
use gpui_kit::prelude::*;
use gpui_kit::{Context, TestSupportExt as _, Window, div};

use super::AppView;
use crate::state::Section;
use crate::text;

impl AppView {
    pub(super) fn sidebar(
        &self,
        workspace_name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let l = self.session.language();
        let collapsed = self.session.sidebar_collapsed();
        let section = self.session.section;

        // Collapsed, the name shows only its initial; the full name stays as the label.
        let shown = if collapsed {
            workspace_name
                .chars()
                .next()
                .map(String::from)
                .unwrap_or_default()
        } else {
            workspace_name.to_string()
        };
        let header = div()
            .id("workspace-name")
            .test_support()
            .aria_label(workspace_name.to_string())
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .font_semibold()
            .when(collapsed, |this| this.text_center())
            .child(shown);

        let home = SidebarMenu::new().child(
            SidebarMenuItem::new(text::nav_home(l))
                .id("nav-home")
                .icon(IconName::LayoutDashboard)
                .active(section == Section::Home)
                .on_click(cx.listener(|this, _, _, cx| this.go_to(Section::Home, cx))),
        );
        let settings = SidebarMenu::new()
            .collapsed(collapsed)
            .child(
                SidebarMenuItem::new(text::nav_settings(l))
                    .id("nav-settings")
                    .icon(IconName::Settings)
                    .active(section == Section::Settings)
                    .on_click(cx.listener(|this, _, _, cx| this.go_to(Section::Settings, cx))),
            )
            .render("nav-footer", window, cx);
        let toggle_icon = if collapsed {
            IconName::PanelLeftOpen
        } else {
            IconName::PanelLeftClose
        };
        let toggle_label = if collapsed {
            text::sidebar_expand(l)
        } else {
            text::sidebar_collapse(l)
        };
        let footer = div().v_flex().w_full().gap_2().child(settings).child(
            div()
                .h_flex()
                .w_full()
                .when(collapsed, |this| this.justify_center())
                .when(!collapsed, |this| this.justify_end())
                .child(
                    // Not the library's toggle: the sidebar changes the identity of what it
                    // holds when it resizes, which would drop the keyboard focus. This
                    // button's focus handle belongs to the view, so it survives.
                    Button::new("collapse")
                        .ghost()
                        .small()
                        .icon(Icon::new(toggle_icon).size_4())
                        .accessibility_label(toggle_label)
                        .track_focus(&self.toggle_focus)
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
                ),
        );

        Sidebar::<SidebarMenu>::new("sidebar")
            .collapsed(collapsed)
            .header(header)
            .child(home)
            .footer(footer)
    }
}
