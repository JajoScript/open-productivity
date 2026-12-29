// SPDX-License-Identifier: GPL-3.0-or-later

//! The row of a group in the panel, and the subgroup that leaves.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::base::{Button as Pressable, Popup};
use gpui_kit::component::{Icon, IconName, StyledExt as _, tooltip::Tooltip};
use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, AnyElement, App, Bounds, Div, ElementId, FocusHandle, FontWeight, KeyDownEvent,
    MouseButton, Pixels, Role, SharedString, Window, canvas, div, px, relative,
};

use crate::components::controls::disclosure::chevron;
use crate::components::controls::{Line, OnPress, focus_line, focus_visible, wire_press};
use crate::design::scale::*;
use crate::design::theme::{self, Palette, color};
use crate::design::ticks::Ticker;
use crate::screens::tasks::drag::DragSource;

/// What a key does on a group of the panel.
pub type OnKey = Rc<dyn Fn(&KeyDownEvent, &mut Window, &mut App)>;

/// A group in the panel of the tasks: the button that shows its subgroups, if it has any, its
/// name and how much is pending in it, and the button of its menu. The row is drawn as one,
/// inverted when it is the one on screen, under the cursor or with the keyboard on it.
#[derive(IntoElement)]
pub struct GroupRow {
    pub id: ElementId,
    pub name: SharedString,
    /// What a screen reader says of it.
    pub said: SharedString,
    pub count: Option<usize>,
    pub icon: Icon,
    /// Under another group.
    pub nested: bool,
    /// Whether its subgroups are shown; `None` without any.
    pub expanded: Option<bool>,
    /// How far open its subgroups are.
    pub turned: f32,
    /// Its place among its siblings, from one, and how many they are.
    pub place: (usize, usize),
    pub active: bool,
    pub focus: FocusHandle,
    pub on_open: OnPress,
    pub on_toggle: OnPress,
    pub on_key: OnKey,
    /// The id, name and focus of the button that shows the subgroups.
    pub chevron: (ElementId, SharedString),
    /// Whether the menu is open, and the button of it, which shows the menu.
    pub menu_open: bool,
    pub more: (ElementId, SharedString, FocusHandle, OnPress),
    /// Where the button of the menu was drawn: pressing it is not pressing outside.
    pub more_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub menu: Option<AnyElement>,
    pub drag: DragSource,
    /// It is the one being dragged: it stays in its place, dimmed.
    pub dragged: bool,
    /// A drop now would go into it.
    pub target: bool,
}

impl RenderOnce for GroupRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let counted = format!("{}", self.id);
        let p = theme::palette(cx);
        let hovered = window.use_keyed_state((self.id.clone(), "hover"), cx, |_, _| false);
        let (more_id, more_name, more_focus, on_more) = self.more;
        let focused = focus_visible(&self.focus, window) || focus_visible(&more_focus, window);
        let held = self.focus.is_focused(window) || more_focus.is_focused(window);
        let (dragged, target) = (self.dragged, self.target);
        let inverted = !dragged && (self.active || focused || self.menu_open || target);
        let over = !dragged && *hovered.read(cx);
        let (ink, paper) = (color(p.ink), color(p.paper));
        let hover = color(p.rule_faint);
        let soft = if dragged {
            p.past
        } else if !inverted {
            p.ink_soft
        } else if theme::is_dark(cx) {
            p.rule
        } else {
            p.rule_faint
        };
        let text = if inverted {
            paper
        } else if dragged {
            color(p.past)
        } else {
            ink
        };
        // Already inverted as the one on screen, the destination takes a line inside.
        let marked = target && self.active;
        let show_more = !dragged && (self.active || over || held || self.menu_open);

        let chevron = self.expanded.map(|expanded| {
            let (id, name) = self.chevron;
            let toggle = self.on_toggle;
            let turned = self.turned;
            Pressable::new(id)
                .accessibility_label(name)
                .aria_expanded(expanded)
                .tab_stop(false)
                .map(|this| wire_press(this, toggle))
                .size_full()
                .cursor_pointer()
                .child(chevron(turned))
        });

        let count = self.count;
        let on_open = self.on_open;
        let on_key = self.on_key;
        let tip = self.name.clone();
        let body = Pressable::new(self.id.clone())
            .accessibility_label(self.said)
            .role(Role::TreeItem)
            .aria_selected(self.active)
            .aria_level(if self.nested { 2 } else { 1 })
            .aria_position_in_set(self.place.0)
            .aria_size_of_set(self.place.1)
            .when_some(self.expanded, |this, expanded| this.aria_expanded(expanded))
            .track_focus(&self.focus)
            .map(|this| wire_press(this, on_open))
            .on_key_down(move |event, window, cx| on_key(event, window, cx))
            .flex_1()
            .min_w_0()
            .h_full()
            .justify_start()
            .gap(px(ROW_PAD))
            .pl(px(INLINE_GAP))
            .cursor_pointer()
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .child(self.icon.size(px(ICON)).flex_none())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_left()
                    .line_height(relative(1.4))
                    .child(self.name),
            )
            .when_some(count, |this, count| {
                this.child(
                    div()
                        .flex_none()
                        .text_size(px(TEXT_SECONDARY))
                        .text_color(color(soft))
                        .child(Ticker::new(counted, count, count.to_string())),
                )
            });

        let bounds = self.more_bounds;
        let more = show_more.then(|| {
            let button = div()
                .relative()
                .flex_none()
                .size(px(SMALL_BUTTON))
                .child(
                    Pressable::new(more_id.clone())
                        .accessibility_label(more_name)
                        .aria_expanded(self.menu_open)
                        .track_focus(&more_focus)
                        .map(|this| wire_press(this, on_more))
                        .relative()
                        .size_full()
                        .cursor_pointer()
                        .child(Icon::new(IconName::Ellipsis).size(px(ICON)).flex_none())
                        .when(focus_visible(&more_focus, window), |this| {
                            this.child(focus_line(Line::Inside(text)))
                        }),
                )
                .when(self.menu_open, |this| {
                    this.child(
                        canvas(move |drawn, _, _| bounds.set(drawn), |_, (), _, _| {})
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full(),
                    )
                });
            Popup::new((more_id, "popup"), button)
                .anchor(Anchor::TopLeft)
                .offset(px(HAIR_GAP))
                .flex_none()
                .when_some(self.menu, |this, menu| this.content(menu))
        });

        let row_focused = !dragged && focus_visible(&self.focus, window);
        // Neither the arrow nor the menu drag the row.
        let stays =
            |this: Div| this.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        div()
            .id((self.id, "row"))
            .on_hover(move |over, _, cx| {
                hovered.update(cx, |hovered, cx| {
                    *hovered = *over;
                    cx.notify();
                })
            })
            .relative()
            .flex_none()
            .w_full()
            .h(px(NAV_ITEM_HEIGHT))
            .h_flex()
            .items_center()
            .pl(px(
                GROUP_INDENT + if self.nested { SUBGROUP_INDENT } else { 0. }
            ))
            // Without the button, the number is under those of the lists.
            .pr(px(if show_more { INLINE_GAP } else { ITEM_GAP }))
            .text_size(px(TEXT))
            .text_color(text)
            .map(|this| {
                if inverted {
                    this.bg(ink).font_weight(FontWeight::SEMIBOLD)
                } else {
                    this.font_weight(FontWeight::MEDIUM)
                        .when(over, |this| this.bg(hover))
                }
            })
            .child(
                div()
                    .flex_none()
                    .w(px(CHEVRON_WIDTH))
                    .h(px(SMALL_BUTTON))
                    // Without subgroups the room for the arrow is part of the row.
                    .when(chevron.is_some(), stays)
                    .children(chevron),
            )
            .child(body)
            .children(more.map(|more| stays(div()).flex_none().ml(px(LABEL_GAP)).child(more)))
            .when(row_focused || marked, |this| {
                this.child(focus_line(Line::Inside(paper)))
            })
            .map(|this| self.drag.wire(this))
    }
}

/// A subgroup only painted, under a group that is closing.
pub fn leaving_subgroup(name: SharedString, count: Option<usize>, icon: Icon, p: Palette) -> Div {
    div()
        .flex_none()
        .w_full()
        .h(px(NAV_ITEM_HEIGHT))
        .h_flex()
        .items_center()
        .gap(px(ROW_PAD))
        .pl(px(GROUP_INDENT
            + SUBGROUP_INDENT
            + CHEVRON_WIDTH
            + INLINE_GAP))
        .pr(px(ITEM_GAP))
        .text_size(px(TEXT))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color(p.ink))
        .child(icon.size(px(ICON)).flex_none())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .line_height(relative(1.4))
                .child(name),
        )
        .when_some(count, |this, count| {
            this.child(
                div()
                    .flex_none()
                    .text_size(px(TEXT_SECONDARY))
                    .text_color(color(p.ink_soft))
                    .child(count.to_string()),
            )
        })
}
