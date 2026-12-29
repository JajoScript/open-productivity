// SPDX-License-Identifier: GPL-3.0-or-later

//! A row of exclusive options.

use std::rc::Rc;

use gpui_kit::accesskit::Toggled;
use gpui_kit::assets::IconName;
use gpui_kit::base::Button as Pressable;
use gpui_kit::component::Icon;
use gpui_kit::component::StyledExt as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Div, ElementId, FocusHandle, FontWeight, Role, SharedString, Stateful, Window, div, px,
};

use super::{Line, OnPress, focus_handle, focus_line, focus_visible, wire_press};
use crate::design::scale::*;
use crate::design::theme::{self, color};

/// One option of a segmented control. Joined to its neighbours by a border of ink; the
/// chosen one is inverted.
#[derive(IntoElement)]
pub struct Segment {
    id: ElementId,
    /// What a screen reader says.
    name: SharedString,
    /// What is drawn.
    shown: SharedString,
    chosen: bool,
    first: bool,
    icon: Option<IconName>,
    /// One of several that can be on at once, not one of which only one is.
    several: bool,
    /// The options of the group in order, with this one's place, when the arrow keys move
    /// the focus between them and only the chosen one is a tab stop.
    arrows: Option<(Rc<[ElementId]>, usize)>,
    on_press: Option<OnPress>,
}

impl Segment {
    pub fn new(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        shown: impl Into<SharedString>,
        chosen: bool,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            shown: shown.into(),
            chosen,
            first: false,
            icon: None,
            several: false,
            arrows: None,
            on_press: None,
        }
    }

    pub fn first(mut self, first: bool) -> Self {
        self.first = first;
        self
    }

    /// An icon before the text, in the same colour.
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn several(mut self) -> Self {
        self.several = true;
        self
    }

    pub fn arrows(mut self, group: Rc<[ElementId]>, index: usize) -> Self {
        self.arrows = Some((group, index));
        self
    }

    pub fn on_press(mut self, on_press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(on_press));
        self
    }
}

impl RenderOnce for Segment {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let handle = focus_handle(&self.id, window, cx);
        let focused = focus_visible(&handle, window);
        let (ink, paper) = (color(p.ink), color(p.paper));
        let hover = color(p.rule_faint);
        let chosen = self.chosen;
        let on_press = self.on_press;
        // Moving with the arrows needs the handle of the neighbour.
        let neighbours: Option<(FocusHandle, FocusHandle)> =
            self.arrows.as_ref().map(|(group, index)| {
                let mut at = |i: usize| focus_handle(&group[i], window, cx);
                let count = group.len();
                (at((index + count - 1) % count), at((index + 1) % count))
            });
        let roving = neighbours.is_some();

        Pressable::new(self.id)
            .accessibility_label(self.name)
            .role(if self.several {
                Role::CheckBox
            } else {
                Role::RadioButton
            })
            .aria_toggled(if chosen {
                Toggled::True
            } else {
                Toggled::False
            })
            .track_focus(&handle)
            .tab_stop(!roving || chosen)
            .when_some(on_press, |this, on_press| wire_press(this, on_press))
            .when_some(neighbours, |this, (previous, next)| {
                this.on_key_down(move |event, window, cx| {
                    let target = match event.keystroke.key.as_str() {
                        "left" | "up" => &previous,
                        "right" | "down" => &next,
                        _ => return,
                    };
                    target.focus(window, cx);
                    cx.stop_propagation();
                })
            })
            .relative()
            .h(px(FIELD_HEIGHT))
            .flex_1()
            .min_w_0()
            .px(px(CONTROL_GAP))
            .cursor_pointer()
            .text_size(px(TEXT))
            .when(!self.first, |this| this.border_l_1().border_color(ink))
            .map(|this| {
                if chosen {
                    this.bg(ink)
                        .text_color(paper)
                        .font_weight(FontWeight::SEMIBOLD)
                } else {
                    this.text_color(ink)
                        .font_weight(FontWeight::MEDIUM)
                        .hover(|style| style.bg(hover))
                }
            })
            .child(
                div()
                    .min_w_0()
                    .h_flex()
                    .items_center()
                    .gap(px(LABEL_GAP))
                    .children(
                        self.icon
                            .map(|icon| Icon::new(icon).size(px(ICON)).flex_none()),
                    )
                    .child(div().min_w_0().child(self.shown)),
            )
            .when(focused, |this| {
                this.child(focus_line(Line::Inside(if chosen { paper } else { ink })))
            })
    }
}

/// The frame of a row of segments: a border of ink around them.
pub fn segmented(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::RadioGroup)
        .aria_label(name)
        .h_flex()
        .border_1()
        .border_color(color(theme::palette(cx).ink))
}
