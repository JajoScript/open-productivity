// SPDX-License-Identifier: GPL-3.0-or-later

//! The field of the detail that says where a task is.

use gpui_kit::base::Button as Pressable;
use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::*;
use gpui_kit::{App, FocusHandle, SharedString, Window, div, px, relative};

use crate::components::controls::glyph::Glyph;
use crate::components::controls::{Line, OnPress, focus_line, focus_visible, wire_press};
use crate::design::scale::*;
use crate::design::theme::{self, color};

/// The field of the detail that says where a task is and opens the list to move it.
#[derive(IntoElement)]
pub struct PlaceField {
    pub id: &'static str,
    /// Shown and not changeable: it is no tab stop and does not answer.
    pub disabled: bool,
    pub name: SharedString,
    /// What a screen reader says: what the field is and what it has.
    pub said: SharedString,
    pub icon: Option<Icon>,
    pub glyph: Option<Glyph>,
    pub open: bool,
    pub focus: FocusHandle,
    pub on_press: OnPress,
}

impl RenderOnce for PlaceField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let focused = focus_visible(&self.focus, window);
        let ink = color(p.ink);
        let on_press = self.on_press;
        let disabled = self.disabled;
        let ink = if disabled { color(p.ink_soft) } else { ink };
        Pressable::new(self.id)
            .accessibility_label(self.said)
            .aria_expanded(self.open)
            .track_focus(&self.focus)
            .disabled(disabled)
            .tab_stop(!disabled)
            .when(!disabled, |this| wire_press(this, on_press))
            .relative()
            .w_full()
            .h(px(FIELD_HEIGHT))
            .flex_none()
            .justify_start()
            .gap(px(CONTROL_GAP))
            .px(px(ROW_PAD))
            .border_1()
            .border_color(if disabled { color(p.rule) } else { ink })
            .text_color(ink)
            .text_size(px(TEXT))
            .when(!disabled, |this| this.cursor_pointer())
            .children(self.icon.map(|icon| icon.size(px(ICON)).flex_none()))
            .children(self.glyph.map(|glyph| glyph.draw(ink)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_left()
                    .line_height(relative(1.4))
                    .child(self.name),
            )
            .child(
                Icon::new(IconName::ChevronDown)
                    .size(px(ICON_SMALL))
                    .flex_none(),
            )
            .when(focused && !disabled, |this| {
                this.child(focus_line(Line::Outside(ink, 1.)))
            })
    }
}
