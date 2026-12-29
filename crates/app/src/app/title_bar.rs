// SPDX-License-Identifier: GPL-3.0-or-later

//! The title bar of the window.

use gpui_kit::component::{StyledExt as _, TitleBar};
use gpui_kit::prelude::*;
use gpui_kit::{App, WeakEntity, div, px, svg};

use super::view::AppView;
use crate::design::logo;
use crate::design::scale::*;
use crate::design::theme::{self, color};
use crate::text;

/// The logo the title bar shows with the theme that is on.
pub fn bar_logo(cx: &App) -> &'static str {
    logo::bar_path(theme::is_dark(cx))
}

/// The title bar: the logo and the name, and the controls of the window at the right. The
/// close button asks the application first, as closing in any other way does: there may be
/// something to publish.
pub fn title_bar(cx: &App, app: WeakEntity<AppView>) -> impl IntoElement {
    TitleBar::new()
        .on_close_window(move |_, window, cx| {
            let close = app
                .update(cx, |this, cx| this.request_close(window, cx))
                .unwrap_or(true);
            if close {
                window.remove_window();
            }
        })
        .child(
            div()
                .h_flex()
                .items_center()
                .gap(px(CONTROL_GAP))
                .text_size(px(TEXT_TITLE_BAR))
                .child(
                    // Decorative: the name next to it already says what it is.
                    svg()
                        .path(bar_logo(cx))
                        .text_color(color(theme::palette(cx).ink))
                        .size(px(logo::BAR_LOGICAL))
                        .flex_none(),
                )
                .child(text::APP_TITLE),
        )
}
