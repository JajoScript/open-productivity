// SPDX-License-Identifier: GPL-3.0-or-later

use gpui_kit::StyleRefinement;
use gpui_kit::component::{IconName, StyledExt as _, input::Input};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Role, TestSupportExt as _, WeakEntity, Window, div, px, relative,
};

use open_productivity_core::Language;

use super::AppView;
use super::controls::{ACTION_HEIGHT, Action, Kind};
use super::layout;
use super::panel::show;
use super::parts::{grid_cell, label_text, notice, scrolling};
use crate::lettering::{self, Lettering};
use crate::text;
use crate::theme::{self, color};

/// The cell with the logotype and the sentence under it.
#[derive(Clone, PartialEq)]
pub struct LogoProps {
    pub language: Language,
    pub logo_h: f32,
    pub wordmark_h: f32,
    pub body_px: f32,
    pub pad_top: f32,
    pub pad_bottom: f32,
}

pub fn build_logo(
    props: &LogoProps,
    _: &WeakEntity<AppView>,
    _: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let p = theme::palette(cx);
    let ink = color(p.ink);
    let l = props.language;
    div()
        .size_full()
        .v_flex()
        .justify_between()
        .pt(px(props.pad_top))
        .pb(px(props.pad_bottom))
        .pl(px(48.))
        .pr(px(24.))
        .child(
            // The title of the screen is the name of the logotype: the letters are drawings.
            div()
                .id("logo")
                .test_support()
                .role(Role::Heading)
                .aria_label(text::welcome_title(l))
                .v_flex()
                .gap(px((props.wordmark_h * 34. / 92.).round()))
                .child(div().id("logo-open").children(Lettering::new(
                    "open",
                    lettering::LOGO,
                    px(props.logo_h),
                    ink,
                    "open",
                )))
                .child(div().id("logo-wordmark").children(Lettering::new(
                    "productivity",
                    lettering::WORDMARK,
                    px(props.wordmark_h),
                    ink,
                    "productivity",
                ))),
        )
        .child(
            div()
                .id("welcome-body")
                .test_support()
                .max_w(px(500.))
                .text_size(px(props.body_px))
                .line_height(relative(1.32))
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .child(text::welcome_body(l)),
        )
        .into_any_element()
}

impl AppView {
    /// `w` × `h` is the area under the title bar.
    pub(super) fn welcome_screen(
        &self,
        w: f32,
        h: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let l = self.session.language();
        let p = theme::palette(cx);
        let rule = color(p.rule);
        let lay = layout::welcome(w, h);
        let actions_h = lay.actions_h;

        let face = div()
            .id("python")
            .test_support()
            .role(Role::Image)
            .aria_label(text::python_label(l))
            .flex_none()
            .w(px(lay.face))
            .h(px(lay.face_h))
            .child(self.field.clone());
        let logo = show(
            &self.logo,
            StyleRefinement::default()
                .w(px(lay.left_w))
                .h(px(lay.top_h))
                .flex_none(),
            window,
        );
        let face_cell = div()
            .flex_none()
            .h_flex()
            .items_center()
            .justify_center()
            .h(px(lay.face_cell_h))
            .map(|this| {
                if lay.stacked {
                    this.w_full().border_t_1()
                } else {
                    this.w(px(lay.face_cell_w)).border_l_1()
                }
            })
            .border_color(rule)
            .child(face);
        let top = div()
            .flex_none()
            .border_b_1()
            .border_color(rule)
            .map(|this| {
                if lay.stacked {
                    this.v_flex()
                } else {
                    this.h_flex()
                }
            })
            .child(logo)
            .child(face_cell);

        let app = cx.weak_entity();
        let choose = move |create: bool| {
            let app = app.clone();
            move |window: &mut Window, cx: &mut App| {
                app.update(cx, |this, cx| this.choose_folder(create, window, cx))
                    .ok();
            }
        };
        let actions = div()
            .id("welcome-actions")
            .test_support()
            .flex_none()
            .h_flex()
            .flex_wrap()
            // Top-aligned, with the room above that centers a single row: the cell next
            // to this one may grow and the buttons must stay where they are.
            .items_start()
            .content_start()
            .gap(px(14.))
            .px(px(48.))
            .pt(px((actions_h - ACTION_HEIGHT) / 2.))
            .pb(px(if lay.compact {
                (actions_h - ACTION_HEIGHT) / 2.
            } else {
                24.
            }))
            .min_h(px(actions_h))
            .bg(color(p.sheet))
            .map(|this| {
                if lay.stacked || lay.compact {
                    this.w_full()
                } else {
                    this.w(px(lay.left_w))
                }
            })
            .child(
                Action::new("create", Kind::Primary, text::create_workspace(l))
                    .icon(IconName::Plus)
                    .width(px(264.))
                    .disabled(self.picking)
                    .on_press(choose(true)),
            )
            .child(
                Action::new("open", Kind::Secondary, text::open_workspace(l))
                    .width(px(264.))
                    .disabled(self.picking)
                    .on_press(choose(false)),
            );

        // The notice and the typed path go in the empty cell next to the actions: nothing
        // above moves when they appear.
        let notice = self.session.notice.as_ref().map(|n| notice(n, l, p));
        let field = self.manual.map(|create| self.path_entry(create, cx));
        let has_side = notice.is_some() || field.is_some();
        let side = grid_cell(p)
            .id("welcome-side")
            .test_support()
            .flex_1()
            .min_w_0()
            .when(lay.stacked || lay.compact, |this| {
                this.border_t_1().min_h(px(96.))
            })
            .when(!(lay.stacked || lay.compact), |this| this.border_l_1())
            .border_color(rule)
            .child(
                div()
                    .relative()
                    .v_flex()
                    .gap(px(16.))
                    .p(px(24.))
                    .children(notice)
                    .children(field),
            );
        let bottom = div()
            .flex_1()
            .map(|this| {
                if lay.stacked || lay.compact {
                    this.v_flex()
                } else {
                    this.h_flex()
                }
            })
            .items_stretch()
            .child(actions)
            // A low window has no room beside the actions: the cell comes below them, and
            // only when it has something to show.
            .when(has_side || !lay.compact, |this| this.child(side));

        scrolling(
            "welcome",
            div().v_flex().min_h_full().child(top).child(bottom),
        )
        .into_any_element()
    }

    /// The field where a path is typed, with its label and its button.
    fn path_entry(&self, create: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let l = self.session.language();
        let p = theme::palette(cx);
        let label = if create {
            text::create_workspace(l)
        } else {
            text::open_workspace(l)
        };
        let app = cx.weak_entity();
        div()
            .v_flex()
            .gap(px(8.))
            .child(label_text(p).child(text::path_placeholder(l)))
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .bg(color(p.sheet))
                            .child(Input::new(&self.path_input).id("path").h(px(54.))),
                    )
                    .child(Action::new("path-submit", Kind::Secondary, label).on_press(
                        move |window, cx| {
                            app.update(cx, |this, cx| this.submit_typed(window, cx))
                                .ok();
                        },
                    )),
            )
    }
}
