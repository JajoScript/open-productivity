// SPDX-License-Identifier: GPL-3.0-or-later

//! A cell of Home that says one thing: a title with an optional icon, a big number with its
//! text, a chart and a link. It takes what to say, not tasks, so the modules to come can
//! add theirs.

use gpui_kit::base::Button as Pressable;
use gpui_kit::component::{Icon, IconName, StyledExt as _};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, FontWeight, SharedString, TestSupportExt as _, Window, div, px, relative,
};

use super::controls::{Line, OnPress, focus_handle, focus_line, focus_visible, wire_press};
use crate::design::fonts;
use crate::design::scale::*;
use crate::design::theme::{self, color};

/// Which edge of the widget has the line that separates it from its neighbour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    None,
    Right,
    Bottom,
}

#[derive(IntoElement)]
pub struct Widget {
    id: &'static str,
    title: SharedString,
    icon: Option<IconName>,
    /// Red, always with its icon and its text.
    alert: bool,
    number: Option<(SharedString, f32)>,
    lines: Vec<SharedString>,
    /// Says something in place of the number and the chart: they could not be known.
    message: Option<SharedString>,
    chart: Option<AnyElement>,
    link: Option<(SharedString, OnPress)>,
    /// The text under the number, for where there is no room beside it.
    text_below: bool,
    edge: Edge,
    pad: f32,
}

impl Widget {
    pub fn new(id: &'static str, title: impl Into<SharedString>) -> Self {
        Self {
            id,
            title: title.into(),
            icon: None,
            alert: false,
            number: None,
            lines: Vec::new(),
            message: None,
            chart: None,
            link: None,
            text_below: false,
            edge: Edge::None,
            pad: MARGIN,
        }
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn alert(mut self, alert: bool) -> Self {
        self.alert = alert;
        self
    }

    /// The big number, with the size of its text.
    pub fn number(mut self, number: impl Into<SharedString>, size: f32) -> Self {
        self.number = Some((number.into(), size));
        self
    }

    /// A line of text beside the number.
    pub fn line(mut self, line: impl Into<SharedString>) -> Self {
        self.lines.push(line.into());
        self
    }

    pub fn message(mut self, message: impl Into<SharedString>) -> Self {
        self.message = Some(message.into());
        self
    }

    pub fn chart(mut self, chart: impl IntoElement) -> Self {
        self.chart = Some(chart.into_any_element());
        self
    }

    pub fn link(
        mut self,
        label: impl Into<SharedString>,
        on_press: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.link = Some((label.into(), std::rc::Rc::new(on_press)));
        self
    }

    pub fn text_below(mut self, below: bool) -> Self {
        self.text_below = below;
        self
    }

    pub fn edge(mut self, edge: Edge) -> Self {
        self.edge = edge;
        self
    }

    /// Space at the sides.
    pub fn pad(mut self, pad: f32) -> Self {
        self.pad = pad;
        self
    }
}

impl RenderOnce for Widget {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let ink = color(p.ink);
        let tone = if self.alert { color(p.error) } else { ink };
        let id = self.id;
        let link = self.link.map(|(label, on_press)| {
            let link_id = SharedString::from(format!("{id}-link"));
            let handle = focus_handle(&link_id.clone().into(), window, cx);
            let focused = focus_visible(&handle, window);
            let control = Pressable::new(link_id)
                .accessibility_label(label.clone())
                .track_focus(&handle);
            wire_press(control, on_press)
                .relative()
                .flex_none()
                .h(px(ICON_BUTTON))
                .gap(px(CONTROL_GAP))
                .cursor_pointer()
                .text_size(px(TEXT))
                .font_weight(FontWeight::BOLD)
                .text_color(tone)
                .child(label)
                .child(Icon::new(IconName::ChevronRight).size(px(ICON_SMALL)))
                .when(focused, |this| {
                    this.child(focus_line(Line::Outside(ink, 0.)))
                })
        });
        let head = div()
            .h_flex()
            .items_center()
            .gap(px(CONTROL_GAP))
            .text_size(px(TEXT))
            .font_weight(FontWeight::BOLD)
            .text_color(tone)
            .when_some(self.icon, |this, icon| {
                this.child(Icon::new(icon).size(px(ICON)).flex_none())
            })
            .child(
                div()
                    .id(SharedString::from(format!("{id}-title")))
                    .test_support()
                    .aria_label(self.title.clone())
                    .child(self.title),
            );
        let below = self.text_below;
        let text = (!self.lines.is_empty()).then(|| {
            div()
                .id(SharedString::from(format!("{id}-text")))
                .test_support()
                .aria_label(self.lines.join(". "))
                .min_w_0()
                .v_flex()
                .text_size(px(TEXT))
                .text_color(color(p.ink_soft))
                .map(|this| {
                    if below {
                        this.w_full()
                    } else {
                        this.flex_1().pb(px(HAIR_GAP))
                    }
                })
                .children(self.lines.iter().cloned().map(|line| div().child(line)))
        });
        let (beside, text_below) = if below { (None, text) } else { (text, None) };
        let number = self.number.map(|(number, size)| {
            let digits = div()
                .id(SharedString::from(format!("{id}-number")))
                .test_support()
                .flex_none()
                .font_family(fonts::DISPLAY)
                .font_weight(FontWeight::EXTRA_BOLD)
                .text_size(px(size))
                .line_height(relative(1.))
                .text_color(tone)
                .aria_label(number.clone())
                .child(number);
            div()
                .v_flex()
                .gap(px(LABEL_GAP))
                .child(
                    div()
                        .h_flex()
                        .items_end()
                        .gap(px(ROW_PAD))
                        .child(digits)
                        .children(beside),
                )
                .children(text_below)
        });
        let message = self.message.map(|message| {
            div()
                .id(SharedString::from(format!("{id}-message")))
                .test_support()
                .aria_label(message.clone())
                .h_flex()
                .items_start()
                .gap(px(CONTROL_GAP))
                .text_size(px(TEXT))
                .child(
                    Icon::new(IconName::TriangleAlert)
                        .size(px(ICON))
                        .flex_none(),
                )
                .child(div().flex_1().min_w_0().child(message))
        });
        div()
            .id(id)
            .test_support()
            .size_full()
            .v_flex()
            .bg(color(p.sheet))
            .px(px(self.pad))
            .py(px(PANEL_PAD))
            .gap(px(ITEM_GAP))
            .border_color(color(p.rule))
            .map(|this| match self.edge {
                Edge::None => this,
                Edge::Right => this.border_r_1(),
                Edge::Bottom => this.border_b_1(),
            })
            .child(head)
            .children(number)
            .children(message)
            // The chart sits at the bottom, over the link.
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .v_flex()
                    .justify_end()
                    .children(self.chart),
            )
            .children(link)
    }
}
