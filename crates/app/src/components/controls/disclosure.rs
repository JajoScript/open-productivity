// SPDX-License-Identifier: GPL-3.0-or-later

//! The heading of a part of a list that opens and closes, and the arrow that says it.

use std::rc::Rc;

use gpui_kit::base::Button as Pressable;
use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::*;
use gpui_kit::{App, ElementId, SharedString, Window, px, radians};

use super::{Line, OnPress, focus_handle, focus_line, focus_visible, wire_press};
use crate::components::parts::{label_text, title};
use crate::design::scale::*;
use crate::design::theme::{self, color};
use crate::design::ticks::Ticker;

/// The arrow of what opens and closes: to the right closed, down open, turning in between.
pub(crate) fn chevron(open: f32) -> Icon {
    let icon = if open >= 1. {
        Icon::new(IconName::ChevronDown)
    } else if open <= 0. {
        Icon::new(IconName::ChevronRight)
    } else {
        Icon::new(IconName::ChevronRight).rotate(radians(open * std::f32::consts::FRAC_PI_2))
    };
    icon.size(px(ICON_SMALL)).flex_none()
}

/// The heading of a part of a list that can be opened and closed, with how much is in it.
#[derive(IntoElement)]
pub struct Disclosure {
    id: ElementId,
    name: SharedString,
    label: SharedString,
    count: usize,
    open: bool,
    ruled_above: bool,
    ruled: bool,
    alarm: bool,
    /// How far open the part is.
    turned: f32,
    on_press: Option<OnPress>,
}

impl Disclosure {
    pub fn new(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        label: impl Into<SharedString>,
        count: usize,
        open: bool,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            label: label.into(),
            count,
            open,
            ruled_above: true,
            ruled: true,
            alarm: false,
            turned: if open { 1. } else { 0. },
            on_press: None,
        }
    }

    pub fn ruled_above(mut self, ruled_above: bool) -> Self {
        self.ruled_above = ruled_above;
        self
    }

    pub fn turned(mut self, turned: f32) -> Self {
        self.turned = turned;
        self
    }

    /// Without rules of its own, when its row holds something else besides.
    pub fn unruled(mut self) -> Self {
        self.ruled = false;
        self.ruled_above = false;
        self
    }

    /// Its title in the color of what is wrong.
    pub fn alarm(mut self) -> Self {
        self.alarm = true;
        self
    }

    pub fn on_press(mut self, on_press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(on_press));
        self
    }
}

impl RenderOnce for Disclosure {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let handle = focus_handle(&self.id, window, cx);
        let focused = focus_visible(&handle, window);
        let ink = color(p.ink);
        let hover = color(p.rule_faint);
        let on_press = self.on_press;
        let chevron = chevron(self.turned);

        let counted = format!("{}", self.id);
        Pressable::new(self.id)
            .accessibility_label(self.name)
            .aria_expanded(self.open)
            .track_focus(&handle)
            .when_some(on_press, |this, on_press| wire_press(this, on_press))
            .relative()
            .flex_none()
            .w_full()
            .h(px(FIELD_HEIGHT))
            .justify_start()
            .gap(px(CONTROL_GAP))
            .px(px(ROW_PAD))
            .when(self.ruled_above, |this| this.border_t_1())
            .when(self.ruled, |this| this.border_b_1())
            .border_color(color(p.rule))
            .cursor_pointer()
            .text_color(if self.alarm { color(p.error) } else { ink })
            .hover(|style| style.bg(hover))
            .child(chevron)
            .child(title(TEXT).child(self.label))
            .child(label_text(p).child(Ticker::new(counted, self.count, self.count.to_string())))
            .when(focused, |this| this.child(focus_line(Line::Inside(ink))))
    }
}
