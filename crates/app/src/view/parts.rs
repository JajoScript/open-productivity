// SPDX-License-Identifier: GPL-3.0-or-later

//! Small pieces of the design that several screens share: the empty-cell grid, the type
//! styles, the notice and the title bar.

use gpui_kit::component::{
    Icon, IconName, StyledExt as _, TitleBar, scroll::ScrollableElement as _,
};
use gpui_kit::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::{
    App, Bounds, Div, FocusHandle, FontWeight, Pixels, Role, ScrollHandle, SharedString,
    Subscription, TestSupportExt as _, Window, canvas, div, fill, point, px, relative, size, svg,
};

use open_productivity_core::Language;

use gpui_kit::{ElementId, WeakEntity};

use super::AppView;
use super::scale::*;
use crate::logo;
use crate::state::{Notice, NoticeKind};
use crate::theme::{self, Palette, color};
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

/// The longest end of a path that is never cut: what tells one folder from another.
const PATH_TAIL: usize = 28;

/// A path in two pieces, so that when the line is short the first one gives way and the
/// last folder stays whole. A name longer than `PATH_TAIL` keeps its last letters.
pub fn split_path(path: &str) -> (String, String) {
    let chars: Vec<char> = path.chars().collect();
    let end = chars.len();
    // A separator at the very end belongs to the last name.
    let body = end.saturating_sub(1);
    let last = chars[..body]
        .iter()
        .rposition(|c| matches!(c, '/' | '\\'))
        .map_or(0, |i| i + 1);
    let from = last.max(end.saturating_sub(PATH_TAIL));
    (
        chars[..from].iter().collect(),
        chars[from..].iter().collect(),
    )
}

/// What brings a row into view when the keyboard moves the focus into it: the list scrolls,
/// and a control below its edge would otherwise be reached without being seen.
struct Follow {
    focus: FocusHandle,
    /// Where the row was drawn, in the window.
    row: Rc<Cell<Bounds<Pixels>>>,
    _subscription: Subscription,
}

/// The focus handle to put on the row, and where the row is drawn, which the row reports
/// with a canvas. `key` tells the row from the others.
pub fn follow(
    key: (&'static str, usize),
    scroll: &ScrollHandle,
    window: &mut Window,
    cx: &mut App,
) -> (FocusHandle, Rc<Cell<Bounds<Pixels>>>) {
    let scroll = scroll.clone();
    let state = window.use_keyed_state(key, cx, move |window, cx| {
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

/// The title of a view.
pub fn display_title() -> Div {
    display(TEXT_VIEW_TITLE, 1.)
}

/// What is done now. One per screen.
pub fn headline() -> Div {
    display(TEXT_HEADLINE, 1.06)
}

/// The title of a cell or a section.
pub fn title(size: f32) -> Div {
    display(size, 1.15)
}

pub fn label_text(p: Palette) -> Div {
    div()
        .text_size(px(TEXT_SECONDARY))
        .text_color(color(p.ink_soft))
}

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
pub(super) fn notice_box(notice: &Notice, language: Language, p: Palette) -> Div {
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

/// The logo the title bar shows with the theme that is on.
pub(super) fn bar_logo(cx: &App) -> &'static str {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_keeps_its_last_folder_whole() {
        assert_eq!(
            split_path("/home/me/Cloud/Work"),
            ("/home/me/Cloud/".into(), "Work".into())
        );
        assert_eq!(
            split_path(r"C:\Users\me\Work"),
            (r"C:\Users\me\".into(), "Work".into())
        );
        assert_eq!(
            split_path("/home/me/Work/"),
            ("/home/me/".into(), "Work/".into())
        );
        assert_eq!(split_path("Work"), (String::new(), "Work".into()));
        assert_eq!(split_path("/"), (String::new(), "/".into()));
        assert_eq!(split_path(""), (String::new(), String::new()));
    }

    #[test]
    fn a_last_folder_that_is_too_long_keeps_only_its_end() {
        let name = "x".repeat(40) + "end";
        let (head, tail) = split_path(&format!("/a/{name}"));
        assert_eq!(tail.chars().count(), PATH_TAIL);
        assert!(tail.ends_with("end"));
        assert_eq!(format!("{head}{tail}"), format!("/a/{name}"));
    }

    #[test]
    fn the_pieces_of_a_path_with_wide_letters_join_back() {
        let path = "/ünïcode/日本語のフォルダ/".to_string() + &"é".repeat(50);
        let (head, tail) = split_path(&path);
        assert_eq!(format!("{head}{tail}"), path);
    }
}
