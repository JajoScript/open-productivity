// SPDX-License-Identifier: GPL-3.0-or-later

//! A numbered row of a list of places.

use std::rc::Rc;

use gpui_kit::base::Button as Pressable;
use gpui_kit::component::{Icon, IconName, StyledExt as _, tooltip::Tooltip};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, ElementId, FontWeight, SharedString, TestSupportExt as _, Window, div, px, relative,
};

use super::{Line, OnPress, focus_handle, focus_line, focus_visible, wire_press};
use crate::design::fonts;
use crate::design::scale::*;
use crate::design::theme::{self, color};

/// A numbered row of a list of places: a large number, the name and, under it, the path,
/// which is cut at its start when the line is short so that the last folder is seen whole,
/// and the shortcut at the right. The whole row is the control, inverted under the cursor
/// or with the keyboard focus.
#[derive(IntoElement)]
pub struct RecentRow {
    index: usize,
    /// What a screen reader says: the name, the whole path and the shortcut.
    name: SharedString,
    /// What is drawn as the name, with the places where it may be broken.
    shown: SharedString,
    /// The path in two pieces: the first gives way, the second is kept whole.
    path: (SharedString, SharedString),
    /// The whole path, for the cursor.
    tip: SharedString,
    shortcut: SharedString,
    /// What is said instead of the path when the folder is not there.
    missing: Option<SharedString>,
    autofocus: bool,
    on_press: Option<OnPress>,
}

impl RecentRow {
    pub fn new(
        index: usize,
        name: impl Into<SharedString>,
        shown: impl Into<SharedString>,
        path: (String, String),
        tip: impl Into<SharedString>,
        shortcut: impl Into<SharedString>,
    ) -> Self {
        Self {
            index,
            name: name.into(),
            shown: shown.into(),
            path: (path.0.into(), path.1.into()),
            tip: tip.into(),
            shortcut: shortcut.into(),
            missing: None,
            autofocus: false,
            on_press: None,
        }
    }

    pub fn missing(mut self, missing: Option<&'static str>) -> Self {
        self.missing = missing.map(Into::into);
        self
    }

    pub fn autofocus(mut self, autofocus: bool) -> Self {
        self.autofocus = autofocus;
        self
    }

    pub fn on_press(mut self, on_press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(on_press));
        self
    }
}

impl RenderOnce for RecentRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let index = self.index;
        let id: ElementId = ("recent", index).into();
        let handle = focus_handle(&id, window, cx);
        if self.autofocus {
            handle.focus(window, cx);
        }
        let focused = focus_visible(&handle, window);
        // Kept here and not left to a hover style: the texts change color with the fill.
        let hovered = window.use_keyed_state(("recent-hover", index), cx, |_, _| false);
        let inverted = focused || *hovered.read(cx);
        let paper = color(p.paper);
        // The quiet tone on ink is the line color that reads on it in each theme.
        let quiet = if theme::is_dark(cx) {
            p.rule
        } else {
            p.rule_faint
        };
        let (ink, soft, error) = if inverted {
            (paper, color(quiet), color(quiet))
        } else {
            (color(p.ink), color(p.ink_soft), color(p.error))
        };
        let fill = color(p.ink);
        let on_press = self.on_press;
        let tip = self.tip;
        let (head, tail) = self.path;
        let is_missing = self.missing.is_some();

        let place = match self.missing {
            Some(missing) => div()
                .id(("recent-missing", index))
                .test_support()
                .w_full()
                .min_w_0()
                .h_flex()
                .gap(px(INLINE_GAP))
                .text_color(error)
                .child(
                    Icon::new(IconName::TriangleAlert)
                        .size(px(ICON_SMALL))
                        .flex_none(),
                )
                .child(div().min_w_0().child(missing)),
            None => div()
                .id(("recent-path", index))
                .test_support()
                .w_full()
                .min_w_0()
                .h_flex()
                .text_color(soft)
                .when(!head.is_empty(), |this| {
                    this.child(
                        div()
                            .id(("recent-path-head", index))
                            .test_support()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis_start()
                            // What is left of a cut text goes before it, not between it
                            // and the last folder.
                            .text_right()
                            .child(head),
                    )
                })
                .child(
                    div()
                        .id(("recent-path-tail", index))
                        .test_support()
                        // Gives way only if it is wider than the whole line.
                        .flex_none()
                        .max_w_full()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis_start()
                        .child(tail),
                ),
        };

        Pressable::new(id)
            .accessibility_label(self.name)
            .track_focus(&handle)
            .when_some(on_press, |this, on_press| wire_press(this, on_press))
            .on_hover(move |over, _, cx| {
                hovered.update(cx, |hovered, cx| {
                    *hovered = *over;
                    cx.notify();
                })
            })
            .relative()
            .flex_1()
            .min_w_0()
            .justify_start()
            .gap(px(ITEM_GAP))
            .px(px(CONTROL_GAP))
            .py(px(ROW_PAD))
            .cursor_pointer()
            .text_color(ink)
            .when(inverted, |this| this.bg(fill))
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .child(
                div()
                    .id(("recent-number", index))
                    .test_support()
                    .flex_none()
                    .w(px(NUMBER_WIDTH))
                    .whitespace_nowrap()
                    .font_family(fonts::DISPLAY)
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_size(px(TEXT_NUMBER))
                    .text_color(soft)
                    .child(format!("{:02}", index + 1)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .v_flex()
                    .items_start()
                    .gap(px(HAIR_GAP))
                    .child(
                        div()
                            .id(("recent-name", index))
                            .test_support()
                            .min_w_0()
                            .text_size(px(TEXT_SECTION))
                            .font_weight(FontWeight::SEMIBOLD)
                            .line_height(relative(1.25))
                            .when(is_missing, |this| this.text_color(soft))
                            .child(self.shown),
                    )
                    .child(
                        place
                            .text_size(px(TEXT_SECONDARY))
                            .line_height(relative(1.3)),
                    ),
            )
            .child(
                div()
                    .id(("recent-key", index))
                    .test_support()
                    .flex_none()
                    .text_size(px(TEXT_SECONDARY))
                    .text_color(soft)
                    .child(self.shortcut),
            )
            .when(focused, |this| this.child(focus_line(Line::Inside(paper))))
    }
}
