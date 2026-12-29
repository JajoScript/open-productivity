// SPDX-License-Identifier: GPL-3.0-or-later

//! The controls of the design, drawn here because the library's cannot: a primary action with
//! a cut corner, borders of ink, and a focus line 2 px thick set 2 px away from the control.
//!
//! All of them stand on `gpui_kit::base::Button`, which already does what a control must:
//! role and accessible name, Enter and Space, the focus handle and the tab stop, and the
//! action a screen reader invokes. What is added is only how it looks.

pub(crate) mod button;
pub(crate) mod checkbox;
pub(crate) mod chip;
pub(crate) mod choice;
pub(crate) mod day_cell;
pub(crate) mod disclosure;
pub(crate) mod glyph;
pub(crate) mod icon_button;
pub(crate) mod menu;
pub(crate) mod nav;
pub(crate) mod recent_row;
pub(crate) mod segmented;
pub(crate) mod toggle;

use std::rc::Rc;

use gpui_kit::base::Button as Pressable;
use gpui_kit::prelude::*;
use gpui_kit::{
    AccessibleAction, App, ElementId, FocusHandle, Hsla, TestSupportExt as _, Window, div, px,
};

/// What a control does when it is pressed, by pointer, by Enter or Space, or by a screen reader.
pub type OnPress = Rc<dyn Fn(&mut Window, &mut App)>;

/// The focus handle of a control. It lives as long as the control keeps its id.
pub(crate) fn focus_handle(id: &ElementId, window: &mut Window, cx: &mut App) -> FocusHandle {
    window
        .use_keyed_state(id.clone(), cx, |_, cx| cx.focus_handle())
        .read(cx)
        .clone()
}

/// Runs `on_press` for the pointer, the keyboard and a screen reader. The last one needs its
/// own handler: without it the library clicks where the control is drawn, and nothing happens
/// when that place is scrolled out of view.
pub(crate) fn wire_press(control: Pressable, on_press: OnPress) -> Pressable {
    let for_reader = on_press.clone();
    control
        .on_click(move |_, window, cx| on_press(window, cx))
        .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
            for_reader(window, cx)
        })
}

/// The line is drawn only when the keyboard put the focus there, as a click would not need it.
pub(crate) fn focus_visible(handle: &FocusHandle, window: &Window) -> bool {
    handle.is_focused(window) && window.last_input_was_keyboard()
}

/// Where the focus line goes.
#[derive(Clone, Copy)]
pub(crate) enum Line {
    /// 2 px thick, with 2 px of space between it and the edge of the control, whose border
    /// is as wide as the second value: the line is placed from inside of it.
    Outside(Hsla, f32),
    /// For a control that touches its neighbours: inside it, 2 px from the edge.
    Inside(Hsla),
}

pub(crate) fn focus_line(line: Line) -> impl IntoElement {
    let (color, inset) = match line {
        Line::Outside(color, border) => (color, -4. - border),
        Line::Inside(color) => (color, 2.),
    };
    div()
        .id("focus-line")
        .test_support()
        .absolute()
        .top(px(inset))
        .left(px(inset))
        .right(px(inset))
        .bottom(px(inset))
        .border_2()
        .border_color(color)
}

/// The line around a field that already has a border of 2 px while it is not focused.
pub fn framed_field_focus(ink: Hsla) -> impl IntoElement {
    focus_line(Line::Outside(ink, 2.))
}
