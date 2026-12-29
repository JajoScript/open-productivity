// SPDX-License-Identifier: GPL-3.0-or-later

//! The selector of the view of a list, in its header: segments where they fit, and a menu
//! where they do not. A view is one more variant of `TaskView`, and a name here.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::base::Popup;
use gpui_kit::component::{Icon, StyledExt as _};
use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, AnyElement, Bounds, Context, ElementId, FocusHandle, KeyDownEvent, MouseDownEvent,
    Pixels, Role, Subscription, TestSupportExt as _, Window, canvas, div, px,
};

use open_productivity_core::TaskView;

use crate::app::view::AppView;
use crate::components::controls::menu::MenuItem;
use crate::components::controls::segmented::{Segment, segmented};
use crate::design::scale::*;
use crate::design::theme::{self, color};
use crate::screens::tasks::controls::place_field::PlaceField;
use crate::state::TaskList;
use crate::text;

/// The menu of views: whether it is open and where its parts are.
pub(crate) struct ViewMenu {
    pub open: bool,
    pub button: FocusHandle,
    button_bounds: Rc<Cell<Bounds<Pixels>>>,
    menu: FocusHandle,
    items: Vec<FocusHandle>,
    _left: Subscription,
}

impl ViewMenu {
    pub fn new(window: &mut Window, cx: &mut Context<AppView>) -> Self {
        let menu = cx.focus_handle();
        let button_bounds: Rc<Cell<Bounds<Pixels>>> = Rc::default();
        let left = cx.on_focus_out(&menu, window, |this, _, window, cx| {
            // Also said when the window is left, with everything still in use.
            let pressing = !window.last_input_was_keyboard()
                && this
                    .view_menu
                    .button_bounds
                    .get()
                    .contains(&window.mouse_position());
            if window.is_window_active() && !pressing {
                this.close_view_menu(cx);
            }
        });
        Self {
            open: false,
            button: cx.focus_handle().tab_stop(true),
            button_bounds,
            menu,
            items: TaskView::ALL.iter().map(|_| cx.focus_handle()).collect(),
            _left: left,
        }
    }

    /// Whether the focus is on the button or in the menu.
    pub fn has_focus(&self, window: &Window, cx: &gpui_kit::App) -> bool {
        self.button.is_focused(window) || self.menu.contains_focused(window, cx)
    }
}

/// The icon of each view, in its segment and button.
pub(crate) fn view_icon(view: TaskView) -> IconName {
    match view {
        TaskView::List => IconName::List,
        TaskView::Week => IconName::Columns3,
        TaskView::Kanban => IconName::SquareKanban,
        TaskView::Eisenhower => IconName::Grid2x2,
    }
}

impl AppView {
    /// Closes the menu without moving the focus.
    pub(crate) fn close_view_menu(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.view_menu.open) {
            cx.notify();
        }
    }

    /// Shows the list in `view`, and remembers it for the next time.
    pub(crate) fn choose_view(&mut self, list: TaskList, view: TaskView, cx: &mut Context<Self>) {
        if self.session.task_view(list) != view {
            self.session.set_task_view(list, view);
            // What belongs to the way the list was drawn is not drawn any more.
            self.motions.tasks = Default::default();
            self.week_offset = 0;
            self.rows.clear();
            self.board.forget();
            self.task_scroll.set_offset(Default::default());
        }
        cx.notify();
    }

    fn toggle_view_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.view_menu.open {
            self.view_menu.open = false;
            self.view_menu.button.focus(window, cx);
        } else {
            self.view_menu.open = true;
            let list = self.list();
            let at = self
                .session
                .task_views(list)
                .iter()
                .position(|view| *view == self.session.task_view(list))
                .unwrap_or(0);
            self.view_menu.items[at].focus(window, cx);
        }
        cx.notify();
    }

    fn key_in_view_menu(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let items = &self.view_menu.items;
        let count = items.len();
        let at = items.iter().position(|item| item.is_focused(window));
        let next = match event.keystroke.key.as_str() {
            "down" => at.map_or(0, |at| (at + 1) % count),
            "up" => at.map_or(count - 1, |at| (at + count - 1) % count),
            "home" => 0,
            "end" => count - 1,
            "escape" => {
                cx.stop_propagation();
                self.view_menu.open = false;
                self.view_menu.button.focus(window, cx);
                cx.notify();
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        items[next].focus(window, cx);
        cx.notify();
    }

    /// The selector: `wide` puts every view in a row of segments, else a button opens a menu.
    pub(crate) fn view_switch(
        &mut self,
        list: TaskList,
        wide: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let l = self.session.language();
        let current = self.session.task_view(list);
        let views = self.session.task_views(list);
        if wide {
            // The button and the menu are not drawn: nothing is left to keep the focus.
            if self.view_menu.has_focus(window, cx) {
                window.blur(cx);
            }
            self.view_menu.open = false;
            let ids: Rc<[ElementId]> = views
                .iter()
                .map(|view| ElementId::Name(format!("view-{view:?}").into()))
                .collect();
            let count = views.len();
            let segments = views.iter().enumerate().map(|(at, &view)| {
                let app = cx.weak_entity();
                let name = text::view_name(l, view);
                Segment::new(ids[at].clone(), name, name, view == current)
                    .icon(view_icon(view))
                    .first(at == 0)
                    .arrows(ids.clone(), at)
                    .on_press(move |_, cx| {
                        app.update(cx, |this, cx| this.choose_view(list, view, cx))
                            .ok();
                    })
            });
            return segmented("view-switch", text::view_selector(l), cx)
                .test_support()
                .flex_none()
                .w(px(VIEW_SEGMENT_WIDTH * count as f32))
                .children(segments)
                .into_any_element();
        }

        let p = theme::palette(cx);
        let app = cx.weak_entity();
        let bounds = self.view_menu.button_bounds.clone();
        let button = div()
            .relative()
            .w(px(SEGMENT_WIDTH * 1.5))
            .flex_none()
            .child(PlaceField {
                id: "view-button",
                disabled: false,
                name: text::view_name(l, current).into(),
                said: text::view_button(l, current).into(),
                icon: Some(Icon::new(view_icon(current))),
                glyph: None,
                open: self.view_menu.open,
                focus: self.view_menu.button.clone(),
                on_press: Rc::new(move |window, cx| {
                    app.update(cx, |this, cx| this.toggle_view_menu(window, cx))
                        .ok();
                }),
            })
            .child(
                canvas(move |drawn, _, _| bounds.set(drawn), |_, (), _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            );
        let menu = self.view_menu.open.then(|| {
            let items = views.iter().enumerate().map(|(at, &view)| {
                let app = cx.weak_entity();
                let focus = self.view_menu.items[at].clone();
                MenuItem::new(
                    ElementId::Name(format!("view-item-{view:?}").into()),
                    text::view_name(l, view),
                    focus,
                    move |window, cx| {
                        app.update(cx, |this, cx| {
                            this.view_menu.open = false;
                            this.choose_view(list, view, cx);
                            this.view_menu.button.focus(window, cx);
                        })
                        .ok();
                    },
                )
                .icon(Icon::new(view_icon(view)))
                .marked(view == current, text::view_selected(l))
            });
            div()
                .id("view-menu")
                .test_support()
                .role(Role::Menu)
                .aria_label(text::view_selector(l))
                .track_focus(&self.view_menu.menu)
                .w(px(SEGMENT_WIDTH * 1.5))
                .v_flex()
                .py(px(LABEL_GAP))
                .bg(color(p.sheet))
                .border_1()
                .border_color(color(p.ink))
                .on_key_down(cx.listener(Self::key_in_view_menu))
                .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    if !this.view_menu.button_bounds.get().contains(&event.position) {
                        this.close_view_menu(cx);
                    }
                }))
                .children(items)
        });
        Popup::new("view-popup", button)
            .anchor(Anchor::TopRight)
            .offset(px(HAIR_GAP))
            .flex_none()
            .when_some(menu, |this, menu| this.content(menu))
            .into_any_element()
    }
}
