// SPDX-License-Identifier: GPL-3.0-or-later

//! Charts made of squares, one for each thing counted, drawn like the squares of the cell
//! field: its size, its hole and its colors. They take counts and labels, not tasks.
//!
//! What does not fit is not drawn: the squares that fit and "+n". The count is always the
//! real one.

use gpui_kit::component::StyledExt as _;
use gpui_kit::prelude::*;
use gpui_kit::{FontWeight, Hsla, Role, SharedString, TestSupportExt as _, canvas, div, px};

use super::cell_field::paint_cell;
use crate::design::cells::{Cell, DAY_CELL, Tone};
use crate::design::fonts;
use crate::design::scale::*;
use crate::design::theme::{Palette, color};

const SQUARE: f32 = DAY_CELL;
const GAP: f32 = LABEL_GAP;
const PITCH: f32 = SQUARE + GAP;
/// Room kept for the "+n" after a line of squares.
const PLUS_WIDTH: f32 = 34.;

/// How many squares fit in `room` pixels in a line.
pub fn fit(room: f32) -> usize {
    if room < SQUARE {
        0
    } else {
        ((room + GAP) / PITCH).floor() as usize
    }
}

/// Height of a column of `n` squares.
fn extent(n: usize) -> f32 {
    if n == 0 { 0. } else { n as f32 * PITCH - GAP }
}

/// `n` squares in a line, from the bottom up or from the left.
fn stack(n: usize, color: Hsla, vertical: bool) -> impl IntoElement {
    let len = extent(n);
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            for i in 0..n {
                let at = i as f32 * PITCH;
                let (x, y) = if vertical {
                    (0., len - SQUARE - at)
                } else {
                    (at, 0.)
                };
                let cell = Cell {
                    x,
                    y,
                    size: SQUARE,
                    tone: Tone::Next,
                };
                paint_cell(bounds, &cell, color, window);
            }
        },
    )
    .flex_none()
    .w(px(if vertical { SQUARE } else { len }))
    .h(px(if vertical { len } else { SQUARE }))
}

pub struct Bar {
    pub label: SharedString,
    pub count: usize,
    /// The one of today: in the color of the accent.
    pub now: bool,
}

/// Height the chart of columns needs besides its squares: the count, the "+n" and the axis.
pub const COLUMNS_FIXED: f32 = CHART_AXIS + 2. * TEXT_LINE + 1.;
const TEXT_LINE: f32 = 16.;

/// Columns of squares side by side, one for each bar, with its label under the axis.
/// `capacity` is how many squares a column may have. `said` is what a screen reader hears.
pub fn columns(
    p: Palette,
    id: &'static str,
    bars: &[Bar],
    capacity: usize,
    said: String,
) -> impl IntoElement {
    let ink = color(p.ink);
    let soft = color(p.ink_soft);
    let count_text = || {
        div()
            .h(px(TEXT_LINE))
            .text_size(px(TEXT_SECONDARY))
            .flex_none()
    };
    let cell = |bar: &Bar| {
        let shown = bar.count.min(capacity);
        let extra = bar.count - shown;
        let tone = if bar.now { color(p.signal) } else { ink };
        div()
            .flex_1()
            .min_w_0()
            .v_flex()
            .items_center()
            .justify_end()
            .child(
                count_text()
                    .font_weight(FontWeight::BOLD)
                    .font_features(fonts::tnum())
                    .text_color(if bar.count == 0 { soft } else { ink })
                    .child(bar.count.to_string()),
            )
            .child(
                count_text()
                    .text_color(soft)
                    .font_features(fonts::tnum())
                    .when(extra > 0, |this| this.child(format!("+{extra}"))),
            )
            .child(stack(shown, tone, true))
    };
    let label = |bar: &Bar| {
        div()
            .flex_1()
            .min_w_0()
            .h(px(CHART_AXIS))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(TEXT_SECONDARY))
            .text_color(if bar.now { ink } else { soft })
            .when(bar.now, |this| this.font_weight(FontWeight::BOLD))
            .child(bar.label.clone())
    };
    div()
        .id(id)
        .test_support()
        .role(Role::Image)
        .aria_label(said)
        .v_flex()
        .w_full()
        .child(div().h_flex().items_end().children(bars.iter().map(cell)))
        .child(
            div()
                .h_flex()
                .border_t_1()
                .border_color(ink)
                .children(bars.iter().map(label)),
        )
}

pub struct Line {
    pub label: SharedString,
    pub count: usize,
}

/// Rows with a label, a line of squares and the count at the right. `room` is the width a
/// line has for its squares and, if they do not all fit, the "+n".
pub fn rows(
    p: Palette,
    id: &'static str,
    lines: &[Line],
    room: f32,
    tone: Hsla,
    said: String,
) -> impl IntoElement {
    let soft = color(p.ink_soft);
    let row = |line: &Line| {
        let shown = if line.count <= fit(room) {
            line.count
        } else {
            fit(room - PLUS_WIDTH)
        };
        let extra = line.count - shown;
        div()
            .h_flex()
            .h(px(CHART_ROW))
            .items_center()
            .gap(px(CONTROL_GAP))
            .border_t_1()
            .border_color(color(p.rule))
            .text_size(px(TEXT_SECONDARY))
            .child(
                div()
                    .w(px(CHART_LABEL_WIDTH))
                    .flex_none()
                    .text_size(px(TEXT))
                    .child(line.label.clone()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_flex()
                    .items_center()
                    .gap(px(INLINE_GAP))
                    .child(stack(shown, tone, false))
                    .when(extra > 0, |this| {
                        this.child(
                            div()
                                .flex_none()
                                .text_color(soft)
                                .font_features(fonts::tnum())
                                .child(format!("+{extra}")),
                        )
                    }),
            )
            .child(
                div()
                    .w(px(CHART_COUNT_WIDTH))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .font_weight(FontWeight::BOLD)
                    .font_features(fonts::tnum())
                    .text_color(color(p.ink))
                    .child(line.count.to_string()),
            )
    };
    div()
        .id(id)
        .test_support()
        .role(Role::Image)
        .aria_label(said)
        .v_flex()
        .w_full()
        .children(lines.iter().map(row))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squares_fit_with_a_gap_between_them() {
        assert_eq!(fit(0.), 0);
        assert_eq!(fit(11.), 0);
        assert_eq!(fit(12.), 1);
        assert_eq!(fit(27.), 1);
        assert_eq!(fit(28.), 2);
        assert_eq!(extent(0), 0.);
        assert_eq!(extent(1), 12.);
        assert_eq!(extent(3), 44.);
        for room in 0..200 {
            let n = fit(room as f32);
            assert!(extent(n) <= room as f32, "{room}");
            assert!(extent(n + 1) > room as f32, "{room}");
        }
    }
}
