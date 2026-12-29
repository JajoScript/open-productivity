// SPDX-License-Identifier: GPL-3.0-or-later

//! What the application says when something went wrong or happened. Two places: the problems
//! and what other computers brought stay at the top of the content until they are closed, and
//! what the person just did floats at the bottom, over the content, and goes by itself.
//!
//! Every notice has an icon, its text, maybe an action, and a button to close it. They are
//! centered on the first line of the text, also when the text takes several.

use std::rc::Rc;

use gpui_kit::component::{Icon, IconName, StyledExt as _};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Div, ElementId, FocusHandle, Role, SharedString, TestSupportExt as _, Window,
    div, px,
};
use open_productivity_core::Language;

use crate::components::controls::chip::{Chip, ChipLook};
use crate::components::controls::glyph::Glyph;
use crate::components::controls::icon_button::IconButton;
use crate::design::scale::*;
use crate::design::theme::{Palette, color};
use crate::state::cause::Cause;
use crate::state::notices::{Notice, NoticeKind};
use crate::state::undo::{Toast, Undoable};
use crate::text;

pub type OnPress = Rc<dyn Fn(&mut Window, &mut App)>;

/// What a notice can be pressed for: closing it and, at the bottom, undoing.
pub struct Buttons {
    pub close: OnPress,
    pub close_focus: FocusHandle,
    pub undo: Option<(OnPress, FocusHandle)>,
}

/// The icon of a notice.
enum Mark {
    Icon(IconName),
    Glyph(Glyph),
}

fn mark(notice: &Notice) -> Mark {
    match notice.kind {
        NoticeKind::Error => return Mark::Icon(IconName::CircleX),
        NoticeKind::Warning => return Mark::Icon(IconName::TriangleAlert),
        NoticeKind::Info => {}
    }
    match &notice.cause {
        Cause::Completed { .. }
        | Cause::Repeats { .. }
        | Cause::Created { .. }
        | Cause::Exported { .. } => Mark::Icon(IconName::Check),
        Cause::Deleted { .. } | Cause::StepDeleted { .. } => Mark::Glyph(Glyph::Trash),
        Cause::Rescheduled { .. } => Mark::Icon(IconName::Calendar),
        Cause::Marked { .. } | Cause::Progressed { .. } => Mark::Icon(IconName::Check),
        Cause::Unscheduled { .. } => Mark::Icon(IconName::Calendar),
        Cause::Undone(Undoable::Completed(_) | Undoable::Deleted(_)) | Cause::Reopened { .. } => {
            Mark::Glyph(Glyph::Undo)
        }
        Cause::Undone(_) => Mark::Glyph(Glyph::Undo),
        _ => Mark::Icon(IconName::Info),
    }
}

/// The names of the parts of a notice: the first one of its place has the plain names and
/// those after it are numbered.
struct Ids {
    undo: ElementId,
    close: ElementId,
    close_cell: ElementId,
    text: ElementId,
    icon: ElementId,
    actions: ElementId,
}

impl Ids {
    fn of(prefix: &'static str, index: usize) -> Self {
        let name = |part: &'static str| -> ElementId {
            let part: SharedString = format!("{prefix}-{part}").into();
            if index == 0 {
                part.into()
            } else {
                (part, index).into()
            }
        };
        Self {
            undo: name("undo"),
            close: name("close"),
            close_cell: name("close-cell"),
            text: name("text"),
            icon: name("icon"),
            actions: name("actions"),
        }
    }
}

/// The height of the first line, with its content centered in it.
fn first_line(id: ElementId, content: impl IntoElement) -> impl IntoElement {
    div()
        .flex_none()
        .h(px(NOTICE_FIRST))
        .h_flex()
        .items_center()
        .child(content)
        .id(id)
        .test_support()
}

/// The notice as it is painted. `buttons` is `None` for one that is leaving, which is only
/// painted: it shows the same, and takes no press.
fn notice_box(
    notice: &Notice,
    language: Language,
    p: Palette,
    buttons: Option<Buttons>,
    ids: Ids,
) -> Div {
    let message: SharedString = notice.text(language).into();
    let tone = match notice.kind {
        NoticeKind::Error => color(p.error),
        NoticeKind::Warning | NoticeKind::Info => color(p.ink),
    };
    let icon = match mark(notice) {
        Mark::Icon(name) => Icon::new(name).size(px(ICON)).into_any_element(),
        Mark::Glyph(glyph) => glyph.draw(tone).into_any_element(),
    };
    let Ids {
        undo: undo_id,
        close: close_id,
        close_cell,
        text: text_id,
        icon: icon_id,
        actions: actions_id,
    } = ids;
    let (undo, close) = match buttons {
        Some(Buttons {
            close,
            close_focus,
            undo,
        }) => {
            let undo = undo.map(|(press, focus)| {
                Chip::new(undo_id, text::undo(language))
                    .look(ChipLook::Framed)
                    .glyph(Glyph::Undo)
                    .bold()
                    .hint(text::undo_hint())
                    .focus(focus)
                    .on_press(move |window, cx| press(window, cx))
                    .into_any_element()
            });
            let close = IconButton::new(close_id, text::close_notice(language), IconName::Close)
                .size(NOTICE_FIRST)
                .focus(close_focus)
                .on_press(move |window, cx| close(window, cx))
                .into_any_element();
            (undo, close)
        }
        None => (
            None,
            Icon::new(IconName::Close).size(px(ICON)).into_any_element(),
        ),
    };
    div()
        .h_flex()
        .items_start()
        .gap(px(ITEM_GAP))
        .px(px(ITEM_GAP))
        .py(px(CONTROL_GAP))
        .bg(color(p.sheet))
        .border_1()
        .border_color(tone)
        .text_color(tone)
        .text_size(px(TEXT))
        .child(first_line(icon_id, icon))
        .child(
            div()
                .id(text_id)
                .test_support()
                .flex_1()
                .min_w_0()
                // The line is centered in the first cell by the room above it.
                .pt(px((NOTICE_FIRST - NOTICE_LINE) / 2.))
                .line_height(px(NOTICE_LINE))
                .child(message),
        )
        .children(undo.map(|undo| first_line(actions_id, undo)))
        .child(first_line(close_cell, close))
}

/// A notice that only says, with no buttons: where it is part of another box.
pub fn painted(notice: &Notice, language: Language, p: Palette) -> Div {
    notice_box(notice, language, p, None, Ids::of("notice", 0))
}

/// A notice of the top. `index` is its place among those on screen; the first keeps the
/// plain name `notice`.
pub fn notice(
    notice: &Notice,
    language: Language,
    p: Palette,
    index: usize,
    buttons: Buttons,
) -> impl IntoElement {
    let id: ElementId = if index == 0 {
        "notice".into()
    } else {
        ("notice", index).into()
    };
    notice_box(notice, language, p, Some(buttons), Ids::of("notice", index))
        .id(id)
        .test_support()
        .role(Role::Alert)
        .aria_label(SharedString::from(notice.text(language)))
}

/// The notices of the top, one over the other: with their buttons when `buttons` gives them,
/// only painted if not, as they leave. Empty if there are none.
pub fn notices(
    list: &[Notice],
    language: Language,
    p: Palette,
    mut buttons: Option<&mut dyn FnMut(usize) -> Buttons>,
) -> Option<Div> {
    if list.is_empty() {
        return None;
    }
    Some(
        div()
            .v_flex()
            .gap(px(CONTROL_GAP))
            .children(list.iter().enumerate().map(|(index, n)| {
                match buttons.as_mut() {
                    Some(buttons) => {
                        notice(n, language, p, index, buttons(index)).into_any_element()
                    }
                    None => notice_box(n, language, p, None, Ids::of("notice", index))
                        .debug_selector(|| "notice-leaving".into())
                        .into_any_element(),
                }
            })),
    )
}

/// The notice at the bottom, centered in the content and as wide as its text asks for up to
/// `NOTICE_MAX_WIDTH`. It floats: nothing under it moves. `live` is false for one that is
/// leaving.
pub fn toast(
    toast: &Toast,
    language: Language,
    p: Palette,
    buttons: Option<Buttons>,
) -> AnyElement {
    let live = buttons.is_some();
    let message = toast.notice.text(language);
    let boxed = notice_box(&toast.notice, language, p, buttons, Ids::of("toast", 0))
        .w_full()
        .max_w(px(NOTICE_MAX_WIDTH));
    if live {
        boxed
            .id("toast")
            .test_support()
            .role(Role::Status)
            .aria_label(SharedString::from(message))
            .into_any_element()
    } else {
        boxed
            .debug_selector(|| "toast-leaving".into())
            .into_any_element()
    }
}
