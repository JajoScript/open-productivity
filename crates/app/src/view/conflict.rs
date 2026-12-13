// SPDX-License-Identifier: GPL-3.0-or-later

//! The two screens that stand in for a workspace while it is not open yet: the wait while it
//! is being opened and the choice between versions that cannot be told apart.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::{
    StyledExt as _,
    scroll::{Scrollbar, ScrollbarAxis},
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, Context, FocusHandle, FontWeight, Pixels, Role, ScrollHandle,
    Subscription, TestSupportExt as _, Window, canvas, div, point, px, relative,
};

use super::AppView;
use super::controls::{Action, Kind};
use super::layout;
use super::parts::{breakable_name, display, grid_cell, notices};
use crate::clock::Stamp;
use crate::state::Screen;
use crate::text;
use crate::theme::{self, color};

/// What brings a version into view when the keyboard moves the focus to it: the list scrolls,
/// and a button below its edge would otherwise be reached without being seen.
struct Follow {
    focus: FocusHandle,
    /// Where the row was drawn, in the window.
    row: Rc<Cell<Bounds<Pixels>>>,
    _subscription: Subscription,
}

fn follow(
    index: usize,
    scroll: &ScrollHandle,
    window: &mut Window,
    cx: &mut App,
) -> (FocusHandle, Rc<Cell<Bounds<Pixels>>>) {
    let scroll = scroll.clone();
    let state = window.use_keyed_state(("version-follow", index), cx, move |window, cx| {
        let focus = cx.focus_handle();
        let row: Rc<Cell<Bounds<Pixels>>> = Rc::default();
        let subscription = {
            let (scroll, row) = (scroll, row.clone());
            window.on_focus_in(&focus, cx, move |window, _| {
                let (view, row) = (scroll.bounds(), row.get());
                let at = scroll.offset();
                if row.top() < view.top() {
                    scroll.set_offset(point(at.x, at.y + (view.top() - row.top())));
                } else if row.bottom() > view.bottom() {
                    scroll.set_offset(point(at.x, at.y - (row.bottom() - view.bottom())));
                }
                window.refresh();
            })
        };
        Follow {
            focus,
            row,
            _subscription: subscription,
        }
    });
    let follow = state.read(cx);
    (follow.focus.clone(), follow.row.clone())
}

impl AppView {
    /// The empty grid, and when the wait has gone on, what it is waiting for and a way out.
    pub(super) fn opening_screen(&self, cx: &mut Context<Self>) -> AnyElement {
        let l = self.session.language();
        let p = theme::palette(cx);
        let shown = self.session.opening().filter(|o| o.visible);
        let app = cx.weak_entity();
        grid_cell(p)
            .size_full()
            .children(shown.map(|opening| {
                let message = text::opening(l, &opening.folder_name());
                div()
                    .absolute()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(24.))
                    .child(
                        div()
                            .v_flex()
                            .gap(px(20.))
                            .max_w(px(520.))
                            .p(px(28.))
                            .bg(color(p.sheet))
                            .border_1()
                            .border_color(color(p.rule))
                            .child(
                                div()
                                    .id("opening")
                                    .test_support()
                                    .role(Role::Status)
                                    .aria_label(message.clone())
                                    .text_size(px(18.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .line_height(relative(1.3))
                                    .child(super::parts::breakable(&message)),
                            )
                            .child(
                                Action::new("cancel-open", Kind::Secondary, text::cancel(l))
                                    .width(px(200.))
                                    .on_press(move |_, cx| {
                                        app.update(cx, |this, cx| this.cancel_opening(cx)).ok();
                                    }),
                            ),
                    )
            }))
            .into_any_element()
    }

    /// `w` × `h` is the area under the title bar.
    pub(super) fn conflict_screen(
        &self,
        w: f32,
        h: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Screen::Conflict(screen) = &self.session.screen else {
            return div().into_any_element();
        };
        let l = self.session.language();
        let p = theme::palette(cx);
        let rule = color(p.rule);
        let lay = layout::conflict(w, h);
        let busy = screen.resolving;
        let now = (self.time)();
        let app = cx.weak_entity();

        let head = div()
            .flex_none()
            .v_flex()
            .gap(px(12.))
            .px(px(lay.pad_x))
            .py(px(lay.pad_y))
            .border_b_1()
            .border_color(rule)
            .bg(color(p.sheet))
            .child(
                display(lay.title_px, 1.1)
                    .id("conflict-title")
                    .test_support()
                    .role(Role::Heading)
                    .aria_label(text::conflict_title(l))
                    .child(text::conflict_title(l)),
            )
            .child(
                div()
                    .id("conflict-body")
                    .test_support()
                    .max_w(px(680.))
                    .text_size(px(15.))
                    .line_height(relative(1.4))
                    .text_color(color(p.ink_soft))
                    .child(text::conflict_body(l)),
            );

        let scroll = self.versions_scroll.clone();
        let rows = screen.versions.iter().enumerate().map(|(index, version)| {
            let stamp = Stamp::new(version.changed_at, &now);
            let device = version.device.name.clone();
            let (focus, drawn) = follow(index, &scroll, window, cx);
            let press = {
                let app = app.clone();
                Rc::new(move |_: &mut Window, cx: &mut App| {
                    app.update(cx, |this, cx| this.choose_version(index, cx))
                        .ok();
                })
            };
            div()
                .id(("version", index))
                .test_support()
                .track_focus(&focus)
                .relative()
                .flex_none()
                .h_flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(16.))
                .px(px(lay.pad_x))
                .py(px(20.))
                .border_b_1()
                .border_color(rule)
                .bg(color(p.sheet))
                .child(
                    canvas(move |bounds, _, _| drawn.set(bounds), |_, (), _, _| {})
                        .absolute()
                        .size_full(),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(220.))
                        .v_flex()
                        .gap(px(4.))
                        .child(
                            div()
                                .h_flex()
                                .flex_wrap()
                                .items_baseline()
                                .gap(px(10.))
                                .child(
                                    div()
                                        .id(("version-name", index))
                                        .test_support()
                                        .aria_label(device.clone())
                                        .min_w_0()
                                        .text_size(px(19.))
                                        .font_weight(FontWeight::BOLD)
                                        .line_height(relative(1.2))
                                        .child(breakable_name(&device)),
                                )
                                .when(version.local, |this| {
                                    this.child(
                                        div()
                                            .id(("version-here", index))
                                            .test_support()
                                            .aria_label(text::this_computer(l))
                                            .px(px(8.))
                                            .py(px(2.))
                                            .border_1()
                                            .border_color(color(p.ink))
                                            .text_size(px(12.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(text::this_computer(l)),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .id(("version-when", index))
                                .test_support()
                                .aria_label(text::last_change(l, stamp))
                                .text_size(px(14.))
                                .text_color(color(p.ink_soft))
                                .child(text::last_change(l, stamp)),
                        ),
                )
                .child(
                    div().flex_none().child(
                        Action::new(
                            ("use-version", index),
                            Kind::Secondary,
                            text::use_version(l),
                        )
                        .named(text::use_version_of(l, &device, version.local))
                        .width(px(220.))
                        .disabled(busy)
                        .on_press(move |window, cx| press(window, cx)),
                    ),
                )
        });

        let list = div()
            .v_flex()
            .child(
                div().children(notices(self.session.notices(), l, p).map(|list| {
                    div()
                        .px(px(lay.pad_x))
                        .py(px(16.))
                        .border_b_1()
                        .border_color(rule)
                        .child(list)
                })),
            )
            .children(rows);
        let versions = div()
            .id("versions")
            .test_support()
            .role(Role::List)
            .aria_label(text::conflict_versions(l))
            .size_full()
            .relative()
            .child(
                div()
                    .id("versions-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    .child(list),
            )
            .child(
                div().absolute().inset_0().child(
                    Scrollbar::new(&scroll)
                        .id("versions-bar")
                        .axis(ScrollbarAxis::Vertical)
                        .viewport_from_layout(),
                ),
            );

        let foot = div()
            .flex_none()
            .h_flex()
            .flex_wrap()
            .items_center()
            .gap(px(16.))
            .px(px(lay.pad_x))
            .py(px(lay.pad_y))
            .border_t_1()
            .border_color(rule)
            .bg(color(p.sheet))
            .child(
                Action::new("cancel-conflict", Kind::Secondary, text::cancel(l))
                    .width(px(220.))
                    .disabled(busy)
                    .on_press(move |_, cx| {
                        app.update(cx, |this, cx| this.cancel_conflict(cx)).ok();
                    }),
            )
            .when(busy, |this| {
                this.child(
                    div()
                        .id("resolving")
                        .test_support()
                        .role(Role::Status)
                        .aria_label(text::resolving(l))
                        .text_size(px(15.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(text::resolving(l)),
                )
            });

        div()
            .size_full()
            .v_flex()
            .child(head)
            .child(super::parts::fill_space(versions))
            .child(foot)
            .into_any_element()
    }
}
