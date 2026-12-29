// SPDX-License-Identifier: GPL-3.0-or-later

//! An entry of the sidebar.

use std::rc::Rc;

use gpui_kit::base::Button as Pressable;
use gpui_kit::component::{Icon, StyledExt as _, tooltip::Tooltip};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, ElementId, FocusHandle, FontWeight, Role, SharedString, Window, div, px, relative,
};

use super::{Line, OnPress, focus_handle, focus_line, focus_visible, wire_press};
use crate::design::scale::*;
use crate::design::theme::{self, color};
use crate::design::ticks::Ticker;

/// An item of the sidebar: icon and name, inverted when it is the current section.
#[derive(IntoElement)]
pub struct NavItem {
    id: ElementId,
    label: SharedString,
    icon: Icon,
    active: bool,
    collapsed: bool,
    /// How many pending tasks the list has, and what is said of it.
    count: Option<usize>,
    name: Option<SharedString>,
    focus: Option<FocusHandle>,
    on_press: Option<OnPress>,
    /// A drop now would go into it.
    target: bool,
    /// The key that does the same, at the right.
    hint: Option<SharedString>,
    /// An action, not a place of the tree.
    action: bool,
}

impl NavItem {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        icon: impl Into<Icon>,
        active: bool,
        collapsed: bool,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: icon.into(),
            active,
            collapsed,
            count: None,
            name: None,
            focus: None,
            on_press: None,
            target: false,
            hint: None,
            action: false,
        }
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// It does something instead of going somewhere: it is a button, not a place of the tree.
    pub fn action(mut self) -> Self {
        self.action = true;
        self
    }

    pub fn target(mut self, target: bool) -> Self {
        self.target = target;
        self
    }

    /// A handle of the caller's, to put the focus on it.
    pub fn focus(mut self, handle: FocusHandle) -> Self {
        self.focus = Some(handle);
        self
    }

    pub fn count(mut self, count: Option<usize>) -> Self {
        self.count = count;
        self
    }

    /// What is said of it when it is more than its label.
    pub fn named(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn on_press(mut self, on_press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(on_press));
        self
    }
}

impl RenderOnce for NavItem {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let counted = format!("{}", self.id);
        let p = theme::palette(cx);
        let handle = self
            .focus
            .unwrap_or_else(|| focus_handle(&self.id, window, cx));
        let focused = focus_visible(&handle, window);
        let (ink, paper) = (color(p.ink), color(p.paper));
        let hover = color(p.rule_faint);
        // As the destination of a drop it is inverted, and the one on screen, which already
        // is, takes a line inside.
        let active = self.active || self.target;
        let marked = self.active && self.target;
        let collapsed = self.collapsed;
        let on_press = self.on_press;
        let name = self.name.unwrap_or_else(|| self.label.clone());
        let tip = name.clone();
        // The quiet tone on ink, as in the rows.
        let quiet = if !active {
            p.ink_soft
        } else if theme::is_dark(cx) {
            p.rule
        } else {
            p.rule_faint
        };
        let count = self.count.filter(|_| !collapsed);
        let action = self.action;
        let hint = self.hint.filter(|_| !collapsed);

        Pressable::new(self.id)
            .accessibility_label(name)
            .when(!action, |this| {
                this.role(Role::TreeItem).aria_selected(self.active)
            })
            .track_focus(&handle)
            .when_some(on_press, |this, on_press| wire_press(this, on_press))
            .relative()
            .w_full()
            .h(px(NAV_ITEM_HEIGHT))
            .flex_none()
            .gap(px(ROW_PAD))
            .when(collapsed, |this| this.justify_center())
            .when(!collapsed, |this| this.px(px(ITEM_GAP)).justify_start())
            .cursor_pointer()
            .text_size(px(TEXT))
            .map(|this| {
                if active {
                    this.bg(ink)
                        .text_color(paper)
                        .font_weight(FontWeight::SEMIBOLD)
                } else {
                    this.text_color(ink)
                        .font_weight(FontWeight::MEDIUM)
                        .hover(|style| style.bg(hover))
                }
            })
            .child(self.icon.size(px(ICON)).flex_none())
            .when(!collapsed, |this| {
                // Room for what hangs under the line, which the box would cut.
                this.child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .line_height(relative(1.4))
                        .child(self.label),
                )
            })
            .when_some(count, |this, count| {
                this.child(
                    div()
                        .flex_1()
                        .h_flex()
                        .justify_end()
                        .text_size(px(TEXT_SECONDARY))
                        .text_color(color(quiet))
                        .child(Ticker::new(counted, count, count.to_string())),
                )
            })
            .when_some(hint, |this, hint| {
                this.child(
                    div()
                        .flex_1()
                        .h_flex()
                        .justify_end()
                        .text_size(px(TEXT_SECONDARY))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(color(quiet))
                        .child(hint),
                )
            })
            // Collapsed, the name appears next to the icon under the cursor.
            .when(collapsed, |this| {
                this.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            })
            .when(focused || marked, |this| {
                this.child(focus_line(Line::Inside(if active { paper } else { ink })))
            })
    }
}
