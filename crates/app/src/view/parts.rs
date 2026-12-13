// SPDX-License-Identifier: GPL-3.0-or-later

//! Small pieces of the design that several screens share: the empty-cell grid, the type
//! styles, the notice and the title bar.

use gpui_kit::component::{
    Icon, IconName, StyledExt as _, TitleBar, scroll::ScrollableElement as _,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    Bounds, Div, FontWeight, Role, SharedString, TestSupportExt as _, Window, canvas, div, fill,
    img, point, px, relative, size,
};

use open_productivity_core::Language;

use gpui_kit::{ElementId, WeakEntity};

use super::AppView;
use crate::logo;
use crate::state::{Notice, NoticeKind};
use crate::theme::{Palette, color};
use crate::{fonts, text};

/// Where a thin line of the grid goes, one every this many pixels.
const GRID: f32 = 24.;

/// Zero-width spaces after the separators of a path, so a long one is broken there and not
/// in the middle of a name when there is a choice.
pub fn breakable(path: &str) -> String {
    let mut out = String::with_capacity(path.len() + 8);
    for c in path.chars() {
        out.push(c);
        if c == '/' || c == '\\' {
            out.push('\u{200B}');
        }
    }
    out
}

/// The 24 px grid of the empty zones, drawn behind whatever is placed over it.
pub fn grid(p: Palette) -> impl IntoElement {
    let line = color(p.rule_faint);
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let mut x = 0.;
            while x < w {
                window.paint_quad(fill(
                    Bounds::new(
                        bounds.origin + point(px(x), px(0.)),
                        size(px(1.), bounds.size.height),
                    ),
                    line,
                ));
                x += GRID;
            }
            let mut y = 0.;
            while y < h {
                window.paint_quad(fill(
                    Bounds::new(
                        bounds.origin + point(px(0.), px(y)),
                        size(bounds.size.width, px(1.)),
                    ),
                    line,
                ));
                y += GRID;
            }
        },
    )
    .absolute()
    .size_full()
}

/// A cell of the empty grid: the grid behind and, in front, whatever the caller adds.
pub fn grid_cell(p: Palette) -> Div {
    div().relative().child(grid(p))
}

/// The space left in a column or a window, which `child` fills. Taking the size from an
/// absolute box is what gives a percentage height something definite to be a percentage
/// of, and a cached view needs exactly that.
pub fn fill_space(child: impl IntoElement) -> Div {
    div()
        .flex_1()
        .min_h_0()
        .relative()
        .child(div().absolute().top_0().left_0().size_full().child(child))
}

/// `content` in an area that scrolls vertically, with a scrollbar, as large as the space it
/// is given. `id` names the area for tests and screen readers; the scrolling element inside
/// is `{id}-scroll`.
pub fn scrolling(id: &'static str, content: impl IntoElement) -> impl IntoElement {
    div().id(id).test_support().size_full().child(
        div()
            .id(SharedString::from(format!("{id}-scroll")))
            .size_full()
            .overflow_y_scrollbar()
            .child(content),
    )
}

/// The sizes of the type of the design. `Display` is the face of the titles.
pub fn display(size: f32, line: f32) -> Div {
    div()
        .font_family(fonts::DISPLAY)
        .font_weight(FontWeight::EXTRA_BOLD)
        .text_size(px(size))
        .line_height(relative(line))
}

/// 44 px: the title of a view.
pub fn display_title() -> Div {
    display(44., 1.)
}

/// 37 px: what is done now. One per screen.
pub fn headline() -> Div {
    display(37., 1.06)
}

/// 17 px, 19 px in groups: the title of a cell.
pub fn title(size: f32) -> Div {
    display(size, 1.15)
}

pub fn label_text(p: Palette) -> Div {
    div().text_size(px(13.)).text_color(color(p.ink_soft))
}

/// What the application says about something that went wrong, that it could not save or
/// that happened: always an icon and text, never only a color. `index` is its place among
/// those on screen; the first keeps the plain name `notice`.
pub fn notice(notice: &Notice, language: Language, p: Palette, index: usize) -> impl IntoElement {
    let message: SharedString = notice.text(language).into();
    let (icon, tone) = match notice.kind {
        NoticeKind::Error => (IconName::CircleX, color(p.error)),
        NoticeKind::Warning => (IconName::TriangleAlert, color(p.ink)),
        NoticeKind::Info => (IconName::Info, color(p.ink)),
    };
    let id: ElementId = if index == 0 {
        "notice".into()
    } else {
        ("notice", index).into()
    };
    div()
        .id(id)
        .test_support()
        .role(Role::Alert)
        .aria_label(message.clone())
        .h_flex()
        .items_start()
        .gap(px(12.))
        .px(px(16.))
        .py(px(12.))
        .bg(color(p.sheet))
        .border_1()
        .border_color(tone)
        .text_color(tone)
        .text_size(px(14.))
        .child(Icon::new(icon).size(px(18.)).flex_none())
        .child(div().flex_1().min_w_0().child(message))
}

/// Every notice, one over the other. Empty if there are none.
pub fn notices(list: &[Notice], language: Language, p: Palette) -> Option<Div> {
    if list.is_empty() {
        return None;
    }
    Some(
        div().v_flex().gap(px(12.)).children(
            list.iter()
                .enumerate()
                .map(|(index, n)| notice(n, language, p, index)),
        ),
    )
}

/// A name with the places where it may be broken, for one with no spaces and too long for
/// the line: after every `STRETCH` letters of a word longer than that.
pub fn breakable_name(name: &str) -> String {
    const STRETCH: usize = 14;
    let mut out = String::with_capacity(name.len() + 8);
    let mut run = 0;
    for c in name.chars() {
        if c.is_whitespace() {
            run = 0;
        } else {
            if run == STRETCH {
                out.push('\u{200B}');
                run = 0;
            }
            run += 1;
        }
        out.push(c);
    }
    out
}

/// The title bar: the logo and the name, and the controls of the window at the right. The
/// close button asks the application first, as closing in any other way does: there may be
/// something to publish.
pub fn title_bar(window: &Window, app: WeakEntity<AppView>) -> impl IntoElement {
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
                .gap(px(9.))
                .text_size(px(13.))
                .child(
                    // Decorative: the name next to it already says what it is.
                    img(logo::path(logo::bar_size(window.scale_factor())))
                        .size(px(logo::BAR_LOGICAL))
                        .flex_none(),
                )
                .child(text::APP_TITLE),
        )
}
