// SPDX-License-Identifier: GPL-3.0-or-later

//! What the application says when something went wrong or happened.

use gpui_kit::component::{Icon, IconName, StyledExt as _};
use gpui_kit::prelude::*;
use gpui_kit::{Div, ElementId, Role, SharedString, TestSupportExt as _, div, px};
use open_productivity_core::Language;

use crate::design::scale::*;
use crate::design::theme::{Palette, color};
use crate::state::notices::{Notice, NoticeKind};

/// What the application says about something that went wrong, that it could not save or
/// that happened: always an icon and text, never only a color. `index` is its place among
/// those on screen; the first keeps the plain name `notice`.
pub fn notice(notice: &Notice, language: Language, p: Palette, index: usize) -> impl IntoElement {
    let id: ElementId = if index == 0 {
        "notice".into()
    } else {
        ("notice", index).into()
    };
    notice_box(notice, language, p)
        .id(id)
        .test_support()
        .role(Role::Alert)
        .aria_label(SharedString::from(notice.text(language)))
}

/// The notice as it is painted, which is all there is of one that is leaving.
pub fn notice_box(notice: &Notice, language: Language, p: Palette) -> Div {
    let message: SharedString = notice.text(language).into();
    let (icon, tone) = match notice.kind {
        NoticeKind::Error => (IconName::CircleX, color(p.error)),
        NoticeKind::Warning => (IconName::TriangleAlert, color(p.ink)),
        NoticeKind::Info => (IconName::Info, color(p.ink)),
    };
    div()
        .h_flex()
        .items_start()
        .gap(px(CONTROL_GAP))
        .px(px(ITEM_GAP))
        .py(px(CONTROL_GAP))
        .bg(color(p.sheet))
        .border_1()
        .border_color(tone)
        .text_color(tone)
        .text_size(px(TEXT))
        .child(Icon::new(icon).size(px(ICON)).flex_none())
        .child(div().flex_1().min_w_0().child(message))
}

/// Every notice, one over the other. Empty if there are none.
pub fn notices(list: &[Notice], language: Language, p: Palette, live: bool) -> Option<Div> {
    if list.is_empty() {
        return None;
    }
    Some(
        div()
            .v_flex()
            .gap(px(CONTROL_GAP))
            .children(list.iter().enumerate().map(|(index, n)| {
                match live {
                    true => notice(n, language, p, index).into_any_element(),
                    false => notice_box(n, language, p)
                        .debug_selector(|| "notice-leaving".into())
                        .into_any_element(),
                }
            })),
    )
}
