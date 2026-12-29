// SPDX-License-Identifier: GPL-3.0-or-later

//! A button that is only an icon.

use std::rc::Rc;

use gpui_kit::base::Button as Pressable;
use gpui_kit::component::{Icon, IconName, tooltip::Tooltip};
use gpui_kit::prelude::*;
use gpui_kit::{App, ElementId, FocusHandle, SharedString, Window, px};

use super::glyph::Glyph;
use super::{Line, OnPress, focus_handle, focus_line, focus_visible, wire_press};
use crate::design::scale::*;
use crate::design::theme::{self, color};

/// A square button with only an icon. Its name is for screen readers.
#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    name: SharedString,
    icon: IconName,
    glyph: Option<Glyph>,
    focus: Option<FocusHandle>,
    /// Side of the square.
    size: f32,
    framed: bool,
    disabled: bool,
    expanded: Option<bool>,
    on_press: Option<OnPress>,
}

impl IconButton {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, icon: IconName) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            icon,
            glyph: None,
            focus: None,
            size: ICON_BUTTON,
            framed: false,
            disabled: false,
            expanded: None,
            on_press: None,
        }
    }

    /// One of the design's own icons, in the place of the library's.
    pub fn glyph(mut self, glyph: Glyph) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// A handle that outlives the button, for one that moves in the tree and must not lose
    /// the focus when it does.
    pub fn focus(mut self, handle: FocusHandle) -> Self {
        self.focus = Some(handle);
        self
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    /// With a border of ink, for a button joined to a field.
    pub fn framed(mut self) -> Self {
        self.framed = true;
        self
    }

    /// Not pressable and not a stop of Tab, and drawn quiet.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// For a button that opens and closes something.
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    pub fn on_press(mut self, on_press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(on_press));
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let handle = match self.focus {
            Some(handle) => handle,
            None => focus_handle(&self.id, window, cx),
        };
        let focused = focus_visible(&handle, window);
        let ink = color(p.ink);
        let (hover, pressed) = (color(p.rule_faint), color(p.rule));
        let disabled = self.disabled;
        let on_press = self.on_press.filter(|_| !disabled);
        let name = self.name.clone();
        let border = if self.framed { 1. } else { 0. };

        Pressable::new(self.id)
            .accessibility_label(self.name)
            .track_focus(&handle)
            .disabled(disabled)
            .when_some(self.expanded, |this, expanded| this.aria_expanded(expanded))
            .when_some(on_press, |this, on_press| wire_press(this, on_press))
            .relative()
            .flex_none()
            .size(px(self.size))
            .when(self.framed, |this| {
                this.bg(color(p.sheet))
                    .border_1()
                    .border_color(if disabled { color(p.rule) } else { ink })
            })
            .text_color(if disabled { color(p.rule) } else { ink })
            .when(!disabled, |this| {
                this.cursor_pointer()
                    .hover(|style| style.bg(hover))
                    .active(|style| style.bg(pressed))
            })
            .map(|this| match self.glyph {
                Some(glyph) => this.child(glyph.draw(ink)),
                None => this.child(Icon::new(self.icon).size(px(ICON))),
            })
            .tooltip(move |window, cx| Tooltip::new(name.clone()).build(window, cx))
            .when(focused, |this| {
                this.child(focus_line(Line::Outside(ink, border)))
            })
    }
}
