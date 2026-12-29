// SPDX-License-Identifier: GPL-3.0-or-later

//! A box that is ticked or not.

use std::rc::Rc;

use gpui_kit::accesskit::Toggled;
use gpui_kit::base::Button as Pressable;
use gpui_kit::prelude::*;
use gpui_kit::{App, ElementId, FocusHandle, Role, SharedString, Window, px};

use super::{Line, OnPress, focus_handle, focus_line, focus_visible, wire_press};
use crate::design::scale::*;
use crate::design::theme::{self, color};
use crate::design::ticks::{check_square, ticking};

/// The box that says whether a task is completed, in its detail.
#[derive(IntoElement)]
pub struct CheckBox {
    id: ElementId,
    name: SharedString,
    checked: bool,
    small: bool,
    focus: Option<FocusHandle>,
    on_press: Option<OnPress>,
    /// What it is the box of, where its id does not say it.
    of: SharedString,
}

impl CheckBox {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, checked: bool) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            checked,
            small: false,
            focus: None,
            on_press: None,
            of: SharedString::default(),
        }
    }

    pub fn of(mut self, of: impl ToString) -> Self {
        self.of = of.to_string().into();
        self
    }

    /// The size of the one in a row, with the same room around it to be pressed.
    pub fn small(mut self) -> Self {
        self.small = true;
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

impl RenderOnce for CheckBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let handle = match self.focus {
            Some(handle) => handle,
            None => focus_handle(&self.id, window, cx),
        };
        let focused = focus_visible(&handle, window);
        let ink = color(p.ink);
        let on_press = self.on_press;
        let border = if self.checked { 0. } else { 2. };
        let (side, target) = if self.small {
            (CHECK_ROW, CHECK_TARGET)
        } else {
            (CHECK_DETAIL, CHECK_DETAIL)
        };
        let key: SharedString = format!("{}{}", self.id, self.of).into();
        let ticking = ticking(key, self.checked, window, cx);
        let mark = check_square(side, self.checked, ticking, ink, ink, color(p.paper))
            .when(focused, |this| {
                this.child(focus_line(Line::Outside(ink, border)))
            });

        Pressable::new(self.id)
            .accessibility_label(self.name)
            .role(Role::CheckBox)
            .aria_toggled(if self.checked {
                Toggled::True
            } else {
                Toggled::False
            })
            .track_focus(&handle)
            .when_some(on_press, |this, on_press| wire_press(this, on_press))
            .flex_none()
            .size(px(target))
            .cursor_pointer()
            .child(mark)
    }
}
