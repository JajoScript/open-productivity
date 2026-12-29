// SPDX-License-Identifier: GPL-3.0-or-later

//! A switch.

use std::rc::Rc;

use gpui_kit::accesskit::Toggled;
use gpui_kit::base::Button as Pressable;
use gpui_kit::prelude::*;
use gpui_kit::{App, ElementId, SharedString, Window, px};

use super::glyph::Glyph;
use super::{Line, OnPress, focus_handle, focus_line, focus_visible, wire_press};
use crate::design::scale::*;
use crate::design::theme::{self, color};

/// An option that is on or off, inverted while on. Joined to the one before it by a border.
#[derive(IntoElement)]
pub struct Toggle {
    id: ElementId,
    name: SharedString,
    glyph: Glyph,
    on: bool,
    on_press: Option<OnPress>,
}

impl Toggle {
    pub fn new(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        glyph: Glyph,
        on: bool,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            glyph,
            on,
            on_press: None,
        }
    }

    pub fn on_press(mut self, on_press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(on_press));
        self
    }
}

impl RenderOnce for Toggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let handle = focus_handle(&self.id, window, cx);
        let focused = focus_visible(&handle, window);
        let (ink, paper) = (color(p.ink), color(p.paper));
        let tint = if self.on { paper } else { ink };
        let hover = color(p.rule_faint);
        let on_press = self.on_press;

        Pressable::new(self.id)
            .accessibility_label(self.name.clone())
            .aria_toggled(if self.on {
                Toggled::True
            } else {
                Toggled::False
            })
            .track_focus(&handle)
            .when_some(on_press, |this, on_press| wire_press(this, on_press))
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(FIELD_HEIGHT))
            .gap(px(CONTROL_GAP))
            .border_1()
            .border_color(ink)
            .cursor_pointer()
            .text_size(px(TEXT))
            .text_color(tint)
            .map(|this| {
                if self.on {
                    this.bg(ink)
                } else {
                    this.hover(|style| style.bg(hover))
                }
            })
            .child(self.glyph.draw(tint))
            .child(self.name)
            .when(focused, |this| this.child(focus_line(Line::Inside(tint))))
    }
}
