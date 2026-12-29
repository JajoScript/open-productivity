// SPDX-License-Identifier: GPL-3.0-or-later

//! A group of options of which one is chosen, each with its name and what choosing it means.

use gpui_kit::accesskit::Toggled;
use gpui_kit::base::Button as Pressable;
use gpui_kit::component::StyledExt as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    App, ElementId, FocusHandle, FontWeight, Role, SharedString, TestSupportExt as _, Window, div,
    px,
};

use super::{Line, OnPress, focus_handle, focus_line, focus_visible, wire_press};
use crate::design::scale::*;
use crate::design::theme::{self, color};

/// What one option of the group says and does.
pub struct ChoiceItem {
    pub id: ElementId,
    pub name: SharedString,
    pub detail: SharedString,
    pub chosen: bool,
    pub on_choose: OnPress,
}

/// The options one under the other. The arrows choose the previous or the next, and the
/// chosen one is the only stop of Tab.
pub fn choice_group(
    id: ElementId,
    name: SharedString,
    items: Vec<ChoiceItem>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let handles: Vec<FocusHandle> = items
        .iter()
        .map(|item| focus_handle(&item.id, window, cx))
        .collect();
    let count = items.len();
    let chosen: Vec<OnPress> = items.iter().map(|item| item.on_choose.clone()).collect();
    let options: Vec<_> = items
        .into_iter()
        .enumerate()
        .map(|(at, item)| {
            let (before, after) = ((at + count - 1) % count, (at + 1) % count);
            let go = [
                (handles[before].clone(), chosen[before].clone()),
                (handles[after].clone(), chosen[after].clone()),
            ];
            option(item, handles[at].clone(), go, window, cx)
        })
        .collect();
    div()
        .id(id)
        .test_support()
        .role(Role::RadioGroup)
        .aria_label(name)
        .v_flex()
        .gap(px(CONTROL_GAP))
        .children(options)
}

/// One option. `go` is the previous and the next with what choosing each does.
fn option(
    item: ChoiceItem,
    handle: FocusHandle,
    go: [(FocusHandle, OnPress); 2],
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let p = theme::palette(cx);
    let ink = color(p.ink);
    let focused = focus_visible(&handle, window);
    let chosen = item.chosen;
    let [(previous, choose_previous), (next, choose_next)] = go;
    let on_choose = item.on_choose;
    // The two borders take the same room, so choosing does not move the text.
    let mark = div()
        .flex_none()
        .size(px(CHECK_ROW))
        .mt(px(HAIR_GAP))
        .border_2()
        .border_color(ink)
        .h_flex()
        .items_center()
        .justify_center()
        .when(chosen, |this| {
            this.child(div().size(px(CHECK_ROW / 2.)).bg(ink))
        });
    let words = div()
        .flex_1()
        .min_w_0()
        .v_flex()
        .child(
            div()
                .id(ElementId::Name(format!("{}-name", item.id).into()))
                .test_support()
                .text_size(px(TEXT))
                .font_weight(if chosen {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .child(item.name.clone()),
        )
        .child(
            div()
                .id(ElementId::Name(format!("{}-detail", item.id).into()))
                .test_support()
                .text_size(px(TEXT_SECONDARY))
                .text_color(color(p.ink_soft))
                .child(item.detail.clone()),
        );
    Pressable::new(item.id)
        .accessibility_label(format!("{}. {}", item.name, item.detail))
        .role(Role::RadioButton)
        .aria_toggled(if chosen {
            Toggled::True
        } else {
            Toggled::False
        })
        .track_focus(&handle)
        .tab_stop(chosen)
        .map(|this| wire_press(this, on_choose))
        .on_key_down(move |event, window, cx| {
            let (target, choose) = match event.keystroke.key.as_str() {
                "left" | "up" => (&previous, &choose_previous),
                "right" | "down" => (&next, &choose_next),
                _ => return,
            };
            target.focus(window, cx);
            choose(window, cx);
            cx.stop_propagation();
        })
        .relative()
        .w_full()
        .h_flex()
        .items_start()
        .gap(px(CONTROL_GAP))
        .p(px(ROW_PAD - if chosen { 2. } else { 1. }))
        .bg(color(p.sheet))
        .cursor_pointer()
        .border_color(if chosen { ink } else { color(p.rule) })
        .map(|this| {
            if chosen {
                this.border_2()
            } else {
                this.border_1()
            }
        })
        .child(mark)
        .child(words)
        .when(focused, |this| this.child(focus_line(Line::Inside(ink))))
}
