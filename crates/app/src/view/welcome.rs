// SPDX-License-Identifier: GPL-3.0-or-later

use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _,
    alert::Alert,
    button::{Button, ButtonVariants as _},
    input::Input,
};
use gpui_kit::prelude::*;
use gpui_kit::{Context, TestSupportExt as _, div, px};

use open_productivity_core::Language;

use super::AppView;
use crate::state::{Notice, NoticeKind};
use crate::text;

pub(super) fn notice(notice: &Notice, language: Language) -> impl IntoElement {
    let message = notice.text(language);
    let alert = match notice.kind {
        NoticeKind::Error => Alert::error("alert", message.clone()),
        NoticeKind::Warning => Alert::warning("alert", message.clone()),
    };
    div()
        .id("notice")
        .test_support()
        .aria_label(message)
        .w(px(520.))
        .max_w_full()
        .child(alert)
}

impl AppView {
    pub(super) fn welcome(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let l = self.session.language();
        div()
            .v_flex()
            .gap_4()
            .items_center()
            .child(
                div()
                    .text_2xl()
                    .font_semibold()
                    .child(text::welcome_title(l)),
            )
            .child(
                div()
                    .max_w(px(520.))
                    .text_center()
                    .text_color(cx.theme().muted_foreground)
                    .child(text::welcome_body(l)),
            )
            .child(
                div()
                    .h_flex()
                    .gap_3()
                    .child(
                        Button::new("create")
                            .primary()
                            .label(text::create_workspace(l))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.choose_folder(true, window, cx)
                            })),
                    )
                    .child(Button::new("open").label(text::open_workspace(l)).on_click(
                        cx.listener(|this, _, window, cx| this.choose_folder(false, window, cx)),
                    )),
            )
            .children(self.manual.map(|create| {
                let label = if create {
                    text::create_workspace(l)
                } else {
                    text::open_workspace(l)
                };
                div()
                    .h_flex()
                    .gap_3()
                    .w(px(520.))
                    .child(Input::new(&self.path_input).id("path").flex_1())
                    .child(
                        Button::new("path-submit").primary().label(label).on_click(
                            cx.listener(|this, _, window, cx| this.submit_typed(window, cx)),
                        ),
                    )
            }))
    }
}
