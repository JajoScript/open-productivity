// SPDX-License-Identifier: GPL-3.0-or-later

//! A row of a menu.

use std::rc::Rc;

use gpui_kit::base::Button as Pressable;
use gpui_kit::component::{Icon, IconName, StyledExt as _};
use gpui_kit::prelude::*;
use gpui_kit::{App, ElementId, FocusHandle, Role, SharedString, Window, div, px, relative};

use super::{OnPress, focus_visible, wire_press};
use crate::design::scale::*;
use crate::design::theme::{self, Palette, color};

/// An option of a menu, with its text and, at the right, what it amounts to. Inverted with
/// the keyboard focus on it.
#[derive(IntoElement)]
pub struct MenuItem {
    id: ElementId,
    label: SharedString,
    said: SharedString,
    hint: Option<SharedString>,
    icon: Option<Icon>,
    ruled: bool,
    /// Whether it is the chosen one, in a menu that has one; it leaves room for the mark.
    marked: Option<Option<String>>,
    /// Not a stop of Tab: the arrows move between the options.
    roving: bool,
    focus: FocusHandle,
    on_press: OnPress,
    inert: bool,
}

impl MenuItem {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        focus: FocusHandle,
        on_press: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        let label = label.into();
        Self {
            id: id.into(),
            said: label.clone(),
            label,
            hint: None,
            icon: None,
            ruled: false,
            marked: None,
            roving: false,
            focus,
            on_press: Rc::new(on_press),
            inert: false,
        }
    }

    /// In a menu of which one is chosen: a tick at the right of the chosen one. `said` is
    /// what a screen reader adds to it.
    pub fn marked(mut self, marked: bool, said: &str) -> Self {
        self.marked = Some(marked.then(|| said.to_string()));
        self
    }

    /// Only painted, in a menu that is leaving.
    pub fn inert(mut self, inert: bool) -> Self {
        self.inert = inert;
        self
    }

    /// Tab does not stop at it: it goes past the menu, which closes with the focus.
    pub fn roving(mut self) -> Self {
        self.roving = true;
        self
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        let hint = hint.into();
        self.said = format!("{}, {hint}", self.label).into();
        self.hint = Some(hint);
        self
    }

    pub fn icon(mut self, icon: impl Into<Icon>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// With a rule above it, apart from the ones before.
    pub fn ruled(mut self) -> Self {
        self.ruled = true;
        self
    }
}

impl RenderOnce for MenuItem {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let focused = !self.inert && focus_visible(&self.focus, window);
        let quiet = if !focused {
            p.ink_soft
        } else if theme::is_dark(cx) {
            p.rule
        } else {
            p.rule_faint
        };
        let ruled = self.ruled;
        let icon = self.icon.map(|icon| icon.size(px(ICON)).flex_none());
        // A long one is cut; the screen reader has it whole.
        let label = div()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .line_height(relative(1.4))
            .child(self.label);
        let hint = self.hint.map(|hint| {
            div()
                .flex_1()
                .h_flex()
                .justify_end()
                .text_size(px(TEXT_SECONDARY))
                .text_color(color(quiet))
                .child(hint)
        });
        // Without a hint, the room between the text and the mark.
        let spacer = (hint.is_none() && self.marked.is_some()).then(|| div().flex_1());
        let said = match self.marked.as_ref().and_then(Option::as_ref) {
            Some(marked) => format!("{}, {marked}", self.said).into(),
            None => self.said,
        };
        let mark = self.marked.map(|on| {
            let slot = div().flex_none().size(px(ICON_SMALL));
            if on.is_some() {
                slot.child(Icon::new(IconName::Check).size(px(ICON_SMALL)))
            } else {
                slot
            }
        });
        if self.inert {
            return menu_row(div().h_flex().items_center(), focused, ruled, p)
                .children(icon)
                .child(label)
                .children(spacer)
                .children(hint)
                .children(mark)
                .into_any_element();
        }
        let hover = color(p.rule_faint);
        Pressable::new(self.id)
            .accessibility_label(said)
            .role(Role::MenuItem)
            .track_focus(&self.focus)
            .tab_stop(!self.roving)
            .map(|this| wire_press(this, self.on_press))
            .cursor_pointer()
            .map(|this| menu_row(this, focused, ruled, p))
            .when(!focused, |this| this.hover(|style| style.bg(hover)))
            .children(icon)
            .child(label)
            .children(spacer)
            .children(hint)
            .children(mark)
            .into_any_element()
    }
}

/// How an option of a menu is painted, also in a menu that is leaving.
fn menu_row<E: Styled + FluentBuilder>(row: E, focused: bool, ruled: bool, p: Palette) -> E {
    row.w_full()
        .h(px(DAY_HEIGHT))
        .flex_none()
        .justify_start()
        .gap(px(CONTROL_GAP))
        .px(px(ITEM_GAP))
        .text_size(px(TEXT))
        .when(ruled, |this| this.border_t_1().border_color(color(p.rule)))
        .map(|this| {
            if focused {
                this.bg(color(p.ink)).text_color(color(p.paper))
            } else {
                this.text_color(color(p.ink))
            }
        })
}
