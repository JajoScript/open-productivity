// SPDX-License-Identifier: GPL-3.0-or-later

//! The two screens that stand in for a workspace while it is not open yet: the wait while it
//! is being opened and the choice between versions that cannot be told apart.

use std::rc::Rc;

use gpui_kit::component::{
    StyledExt as _,
    scroll::{Scrollbar, ScrollbarAxis},
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, FontWeight, Role, TestSupportExt as _, Window, canvas, div, px,
    relative,
};

use crate::app::view::AppView;
use crate::components::controls::button::{Action, Kind};
use crate::components::parts::{breakable_name, display, follow, grid_cell};
use crate::design::scale::*;
use crate::design::theme::{self, color};
use crate::screens::layout;
use crate::screens::notices::notices;
use crate::state::Screen;
use crate::state::clock::Stamp;
use crate::text;

impl AppView {
    /// The empty grid, and when the wait has gone on, what it is waiting for and a way out.
    pub(crate) fn opening_screen(&self, cx: &mut Context<Self>) -> AnyElement {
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
                    .p(px(BLOCK_GAP))
                    .child(
                        div()
                            .v_flex()
                            .gap(px(BLOCK_GAP))
                            .max_w(px(DIALOG_WIDTH))
                            .p(px(PANEL_PAD))
                            .bg(color(p.sheet))
                            .border_1()
                            .border_color(color(p.rule))
                            .child(
                                div()
                                    .id("opening")
                                    .test_support()
                                    .role(Role::Status)
                                    .aria_label(message.clone())
                                    .text_size(px(TEXT_SECTION))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .line_height(relative(1.3))
                                    .child(crate::components::parts::breakable(&message)),
                            )
                            .child(
                                Action::new("cancel-open", Kind::Secondary, text::cancel(l))
                                    .width(px(ACTION_WIDTH_SHORT))
                                    .on_press(move |_, cx| {
                                        app.update(cx, |this, cx| this.cancel_opening(cx)).ok();
                                    }),
                            ),
                    )
            }))
            .into_any_element()
    }

    /// `w` × `h` is the area under the title bar.
    pub(crate) fn conflict_screen(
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
            .gap(px(CONTROL_GAP))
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
                    .max_w(px(PARAGRAPH_WIDTH))
                    .text_size(px(TEXT))
                    .line_height(relative(1.4))
                    .text_color(color(p.ink_soft))
                    .child(text::conflict_body(l)),
            );

        let scroll = self.versions_scroll.clone();
        let rows = screen.versions.iter().enumerate().map(|(index, version)| {
            let stamp = Stamp::new(version.changed_at, &now);
            let device = version.device.name.clone();
            let (focus, drawn) = follow(("version-follow", index), &scroll, window, cx);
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
                .gap(px(ITEM_GAP))
                .px(px(lay.pad_x))
                .py(px(ROW_PAD))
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
                        .min_w(px(ACTION_WIDTH_SHORT))
                        .v_flex()
                        .gap(px(LABEL_GAP))
                        .child(
                            div()
                                .h_flex()
                                .flex_wrap()
                                .items_baseline()
                                .gap(px(CONTROL_GAP))
                                .child(
                                    div()
                                        .id(("version-name", index))
                                        .test_support()
                                        .aria_label(device.clone())
                                        .min_w_0()
                                        .text_size(px(TEXT_SECTION))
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
                                            .px(px(INLINE_GAP))
                                            .py(px(HAIR_GAP))
                                            .border_1()
                                            .border_color(color(p.ink))
                                            .text_size(px(TEXT_SECONDARY))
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
                                .text_size(px(TEXT_SECONDARY))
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
                        .width(px(ACTION_WIDTH_SHORT))
                        .disabled(busy)
                        .on_press(move |window, cx| press(window, cx)),
                    ),
                )
        });

        let list = div()
            .v_flex()
            .child(
                div().children(notices(self.session.notices(), l, p, true).map(|list| {
                    div()
                        .px(px(lay.pad_x))
                        .py(px(ITEM_GAP))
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
            .gap(px(ITEM_GAP))
            .px(px(lay.pad_x))
            .py(px(lay.pad_y))
            .border_t_1()
            .border_color(rule)
            .bg(color(p.sheet))
            .child(
                Action::new("cancel-conflict", Kind::Secondary, text::cancel(l))
                    .width(px(ACTION_WIDTH_SHORT))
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
                        .text_size(px(TEXT))
                        .font_weight(FontWeight::MEDIUM)
                        .child(text::resolving(l)),
                )
            });

        div()
            .size_full()
            .v_flex()
            .child(head)
            .child(crate::components::parts::fill_space(versions))
            .child(foot)
            .into_any_element()
    }
}
