// SPDX-License-Identifier: GPL-3.0-or-later

//! A day of the calendar.

use std::rc::Rc;

use gpui_kit::base::Button as Pressable;
use gpui_kit::prelude::*;
use gpui_kit::{App, ElementId, FocusHandle, FontWeight, Role, SharedString, Window, px};

use super::{Line, OnPress, focus_line, focus_visible, wire_press};
use crate::design::scale::*;
use crate::design::theme::{self, color};

/// A day of the calendar. Today is filled with signal, as it is now; the chosen day is
/// inverted, and if it is today too it keeps the signal inside a frame of ink.
#[derive(IntoElement)]
pub struct DayCell {
    id: ElementId,
    /// What a screen reader says: the whole date and what the day is.
    name: SharedString,
    number: SharedString,
    today: bool,
    chosen: bool,
    other_month: bool,
    /// Only the day the keyboard is on has one, and is a tab stop.
    focus: Option<FocusHandle>,
    on_press: Option<OnPress>,
}

impl DayCell {
    pub fn new(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        number: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            number: number.into(),
            today: false,
            chosen: false,
            other_month: false,
            focus: None,
            on_press: None,
        }
    }

    pub fn today(mut self, today: bool) -> Self {
        self.today = today;
        self
    }

    pub fn chosen(mut self, chosen: bool) -> Self {
        self.chosen = chosen;
        self
    }

    pub fn other_month(mut self, other_month: bool) -> Self {
        self.other_month = other_month;
        self
    }

    pub fn focus(mut self, handle: Option<FocusHandle>) -> Self {
        self.focus = handle;
        self
    }

    pub fn on_press(mut self, on_press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(on_press));
        self
    }
}

impl RenderOnce for DayCell {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let focused = self
            .focus
            .as_ref()
            .is_some_and(|handle| focus_visible(handle, window));
        let (ink, paper) = (color(p.ink), color(p.paper));
        let hover = color(p.rule_faint);
        let on_press = self.on_press;
        let (today, chosen) = (self.today, self.chosen);
        // The focus line must be seen on whatever is under it.
        let line = if chosen {
            paper
        } else if today {
            color(p.on_signal)
        } else {
            ink
        };

        Pressable::new(self.id)
            .accessibility_label(self.name)
            .role(Role::GridCell)
            .aria_selected(chosen)
            .tab_stop(self.focus.is_some())
            .when_some(self.focus, |this, handle| this.track_focus(&handle))
            .when_some(on_press, |this, on_press| wire_press(this, on_press))
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(DAY_HEIGHT))
            .cursor_pointer()
            .text_size(px(TEXT))
            .when(today || chosen, |this| this.font_weight(FontWeight::BOLD))
            .map(|this| match (today, chosen) {
                (true, true) => this
                    .bg(color(p.signal))
                    .text_color(color(p.on_signal))
                    .border_4()
                    .border_color(ink),
                (true, false) => this.bg(color(p.signal)).text_color(color(p.on_signal)),
                (false, true) => this.bg(ink).text_color(paper),
                (false, false) => this
                    .text_color(if self.other_month {
                        color(p.ink_soft)
                    } else {
                        ink
                    })
                    .hover(|style| style.bg(hover)),
            })
            .child(self.number)
            .when(focused, |this| this.child(focus_line(Line::Inside(line))))
    }
}
