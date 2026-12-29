// SPDX-License-Identifier: GPL-3.0-or-later

//! A small control that says one value.

use std::rc::Rc;

use gpui_kit::base::Button as Pressable;
use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::*;
use gpui_kit::{App, ElementId, FocusHandle, FontWeight, SharedString, Window, div, px};

use super::glyph::Glyph;
use super::{Line, OnPress, focus_handle, focus_line, focus_visible, wire_press};
use crate::design::scale::*;
use crate::design::theme::{self, color};

/// How a chip is drawn: in a border of ink, inverted, or with nothing around its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChipLook {
    Framed,
    Filled,
    Plain,
}

/// A small action with its text: the shortcuts of the calendar, and the actions at the foot
/// of the detail of a task.
#[derive(IntoElement)]
pub struct Chip {
    id: ElementId,
    label: SharedString,
    look: ChipLook,
    glyph: Option<Glyph>,
    icon: Option<Icon>,
    focus: Option<FocusHandle>,
    expanded: Option<bool>,
    /// The key that does the same, after the text.
    hint: Option<SharedString>,
    bold: bool,
    on_press: Option<OnPress>,
}

impl Chip {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            look: ChipLook::Framed,
            glyph: None,
            icon: None,
            focus: None,
            expanded: None,
            hint: None,
            bold: false,
            on_press: None,
        }
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    pub fn look(mut self, look: ChipLook) -> Self {
        self.look = look;
        self
    }

    pub fn glyph(mut self, glyph: Glyph) -> Self {
        self.glyph = Some(glyph);
        self
    }

    pub fn icon(mut self, icon: impl Into<Icon>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// For one that opens and closes something: an arrow after the text says so.
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    /// A handle of whoever needs to move the focus here.
    pub fn focus(mut self, handle: FocusHandle) -> Self {
        self.focus = Some(handle);
        self
    }

    pub fn on_press(mut self, on_press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(on_press));
        self
    }
}

impl RenderOnce for Chip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let handle = match self.focus {
            Some(handle) => handle,
            None => focus_handle(&self.id, window, cx),
        };
        let focused = focus_visible(&handle, window);
        let ink = color(p.ink);
        let (hover, pressed) = (color(p.rule_faint), color(p.rule));
        let on_press = self.on_press;
        let border = if self.look == ChipLook::Framed {
            1.
        } else {
            0.
        };

        Pressable::new(self.id)
            .accessibility_label(self.label.clone())
            .when_some(self.expanded, |this, expanded| this.aria_expanded(expanded))
            .track_focus(&handle)
            .when_some(on_press, |this, on_press| wire_press(this, on_press))
            .relative()
            .flex_none()
            .h(px(CHIP_HEIGHT))
            .px(px(CONTROL_GAP))
            .gap(px(CONTROL_GAP))
            .cursor_pointer()
            .text_size(px(TEXT_SECONDARY))
            .text_color(ink)
            .map(|this| match self.look {
                ChipLook::Framed => this.border_1().border_color(ink),
                ChipLook::Filled => this
                    .bg(ink)
                    .text_color(color(p.paper))
                    .font_weight(FontWeight::BOLD),
                ChipLook::Plain => this.text_size(px(TEXT)),
            })
            .when(self.look != ChipLook::Filled, |this| {
                this.hover(|style| style.bg(hover))
                    .active(|style| style.bg(pressed))
            })
            .when_some(self.icon, |this, icon| {
                this.child(icon.size(px(ICON_SMALL)))
            })
            .when_some(self.glyph, |this, glyph| this.child(glyph.draw(ink)))
            .child(
                div()
                    .when(self.bold, |this| this.font_weight(FontWeight::BOLD))
                    .child(self.label),
            )
            .when_some(self.hint, |this, hint| {
                this.child(
                    div()
                        .text_size(px(TEXT_SECONDARY))
                        .text_color(color(p.ink_soft))
                        .child(hint),
                )
            })
            .when(self.expanded.is_some(), |this| {
                this.child(Icon::new(IconName::ChevronDown).size(px(ICON_SMALL)))
            })
            .when(focused, |this| {
                this.child(focus_line(Line::Outside(ink, border)))
            })
    }
}
