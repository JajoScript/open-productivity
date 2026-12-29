// SPDX-License-Identifier: GPL-3.0-or-later

//! The action: a wide block with its text at the left, primary with a cut corner or secondary.

use std::rc::Rc;

use gpui_kit::base::Button as Pressable;
use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, ElementId, FontWeight, Hsla, PathBuilder, Pixels, SharedString, Window, canvas, div,
    point, px,
};

use super::{Line, OnPress, focus_handle, focus_line, focus_visible, wire_press};
use crate::design::scale::*;
use crate::design::theme::{self, Palette, color};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Signal fill and a cut corner. One per screen.
    Primary,
    /// A border of ink and nothing else.
    Secondary,
}

/// A wide block with its text at the left and, if it has one, an icon at the right.
#[derive(IntoElement)]
pub struct Action {
    id: ElementId,
    kind: Kind,
    label: SharedString,
    /// What a screen reader says when it is not what is drawn.
    name: Option<SharedString>,
    icon: Option<IconName>,
    /// What key does the same, at the right.
    hint: Option<SharedString>,
    width: Option<Pixels>,
    /// The color of what it sits on, which the cut corner is painted with; the sheet if not said.
    over: Option<Hsla>,
    disabled: bool,
    /// Takes the focus when it is drawn, once: where it goes after something that had it
    /// is gone.
    autofocus: bool,
    on_press: Option<OnPress>,
}

impl Action {
    pub fn new(id: impl Into<ElementId>, kind: Kind, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            kind,
            label: label.into(),
            name: None,
            icon: None,
            hint: None,
            width: None,
            over: None,
            disabled: false,
            autofocus: false,
            on_press: None,
        }
    }

    pub fn autofocus(mut self, autofocus: bool) -> Self {
        self.autofocus = autofocus;
        self
    }

    /// A name for screen readers that says more than the label, as when several actions
    /// have the same one.
    pub fn named(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn width(mut self, width: Pixels) -> Self {
        self.width = Some(width);
        self
    }

    /// It sits on something other than a sheet: the cut corner takes that color.
    pub fn over(mut self, over: Hsla) -> Self {
        self.over = Some(over);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_press(mut self, on_press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(on_press));
        self
    }
}

/// Colors of an action in each of its states.
struct ActionColors {
    fill: Hsla,
    hover: Hsla,
    pressed: Hsla,
    text: Hsla,
    border: Hsla,
}

fn action_colors(kind: Kind, disabled: bool, p: Palette) -> ActionColors {
    let transparent = Hsla::transparent_black();
    match (kind, disabled) {
        // No signal fill when it cannot be pressed.
        (_, true) => ActionColors {
            fill: transparent,
            hover: transparent,
            pressed: transparent,
            text: color(p.ink_soft),
            border: color(p.rule),
        },
        (Kind::Primary, false) => ActionColors {
            fill: color(p.signal),
            hover: color(p.signal_hover),
            pressed: color(p.signal_active),
            text: color(p.on_signal),
            border: transparent,
        },
        (Kind::Secondary, false) => ActionColors {
            fill: transparent,
            hover: color(p.rule_faint),
            pressed: color(p.rule),
            text: color(p.ink),
            border: color(p.ink),
        },
    }
}

impl RenderOnce for Action {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let colors = action_colors(self.kind, self.disabled, p);
        let handle = focus_handle(&self.id, window, cx);
        if self.autofocus {
            handle.focus(window, cx);
        }
        let focused = focus_visible(&handle, window);
        let cut = self.kind == Kind::Primary && !self.disabled;
        // The corner is hidden with the color of the cell the action sits in.
        let cover = self.over.unwrap_or_else(|| color(p.sheet));
        // The primary action has no border: one in the color of the fill would outline
        // the corner that is cut away.
        let border = if self.kind != Kind::Primary || self.disabled {
            1.
        } else {
            0.
        };
        let (hover, pressed) = (colors.hover, colors.pressed);
        let on_press = self.on_press.filter(|_| !self.disabled);
        let weight = if self.kind == Kind::Primary {
            FontWeight::BOLD
        } else {
            FontWeight::SEMIBOLD
        };

        Pressable::new(self.id)
            .accessibility_label(self.name.unwrap_or_else(|| self.label.clone()))
            .track_focus(&handle)
            .disabled(self.disabled)
            .when_some(on_press, |this, on_press| wire_press(this, on_press))
            .relative()
            .flex_none()
            .h(px(BUTTON_HEIGHT))
            .when_some(self.width, |this, width| this.w(width))
            .px(px(BLOCK_GAP))
            .gap(px(CONTROL_GAP))
            .justify_between()
            .when(border > 0., |this| {
                this.border_1().border_color(colors.border)
            })
            .bg(colors.fill)
            .text_color(colors.text)
            .text_size(px(TEXT))
            .font_weight(weight)
            .when(!self.disabled, |this| {
                this.cursor_pointer()
                    .hover(|style| style.bg(hover))
                    .active(|style| style.bg(pressed))
            })
            .child(div().min_w_0().child(self.label))
            .when_some(self.hint, |this, hint| {
                this.child(
                    div()
                        .flex_none()
                        .text_size(px(TEXT_SECONDARY))
                        .font_weight(FontWeight::NORMAL)
                        .child(hint),
                )
            })
            .when_some(self.icon, |this, icon| {
                this.child(Icon::new(icon).size(px(ICON)).flex_none())
            })
            .when(cut, |this| this.child(corner(cover)))
            .when(focused, |this| {
                this.child(focus_line(Line::Outside(color(p.ink), border)))
            })
    }
}

/// A triangle in the color of the cell, over the bottom-right corner: the cut.
fn corner(cover: Hsla) -> impl IntoElement {
    div().absolute().right_0().bottom_0().size(px(CUT)).child(
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let mut path = PathBuilder::fill();
                path.move_to(point(bounds.origin.x, bounds.bottom()));
                path.line_to(point(bounds.right(), bounds.origin.y));
                path.line_to(point(bounds.right(), bounds.bottom()));
                path.close();
                if let Ok(path) = path.build() {
                    window.paint_path(path, cover);
                }
            },
        )
        .size_full(),
    )
}
