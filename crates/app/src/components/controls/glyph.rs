// SPDX-License-Identifier: GPL-3.0-or-later

//! The icons the loaded set does not have, drawn as strokes.

use gpui_kit::prelude::*;
use gpui_kit::{Hsla, PathBuilder, canvas, point, px};

use crate::design::scale::*;

/// The icons the loaded set does not have, as strokes on a square of 16.
#[derive(Clone, Copy, Debug)]
pub enum Glyph {
    Bolt,
    Flag,
    Trash,
    /// An arrow that turns back: undo.
    Undo,
    /// Two ticked lines: the steps of a task.
    Steps,
    /// Two arrows, one each way: a task that repeats.
    Repeat,
}

impl Glyph {
    fn strokes(self) -> &'static [&'static [(f32, f32)]] {
        match self {
            Glyph::Bolt => &[&[
                (9., 1.5),
                (3.5, 9.),
                (8., 9.),
                (7., 14.5),
                (12.5, 7.),
                (8., 7.),
                (9., 1.5),
            ]],
            Glyph::Flag => &[&[
                (3.5, 14.5),
                (3.5, 2.),
                (12.5, 2.),
                (10.5, 5.5),
                (12.5, 9.),
                (3.5, 9.),
            ]],
            Glyph::Trash => &[
                &[(2.5, 4.), (13.5, 4.)],
                &[(6., 4.), (6., 2.), (10., 2.), (10., 4.)],
                &[(4., 4.), (4.8, 14.5), (11.2, 14.5), (12., 4.)],
            ],
            Glyph::Undo => &[
                &[(5.5, 2.5), (2.5, 5.5), (5.5, 8.5)],
                &[
                    (2.5, 5.5),
                    (9.5, 5.5),
                    (13., 8.),
                    (13., 11.5),
                    (10., 13.5),
                    (5., 13.5),
                ],
            ],
            Glyph::Repeat => &[
                &[(2., 5.), (14., 5.)],
                &[(11., 2.), (14., 5.), (11., 8.)],
                &[(14., 11.), (2., 11.)],
                &[(5., 8.), (2., 11.), (5., 14.)],
            ],
            Glyph::Steps => &[
                &[(1.5, 4.), (3., 5.5), (6., 2.5)],
                &[(1.5, 11.), (3., 12.5), (6., 9.5)],
                &[(8.5, 4.5), (14.5, 4.5)],
                &[(8.5, 11.5), (14.5, 11.5)],
            ],
        }
    }

    pub fn draw(self, ink: Hsla) -> impl IntoElement {
        self.draw_sized(ink, ICON)
    }

    /// The strokes are laid on a square of `ICON`, and scaled to `side`.
    pub(crate) fn draw_sized(self, ink: Hsla, side: f32) -> impl IntoElement {
        let scale = side / ICON;
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                for stroke in self.strokes() {
                    let mut path = PathBuilder::stroke(px(1.4));
                    for (i, (x, y)) in stroke.iter().enumerate() {
                        let at = bounds.origin + point(px(*x * scale), px(*y * scale));
                        if i == 0 {
                            path.move_to(at);
                        } else {
                            path.line_to(at);
                        }
                    }
                    if let Ok(path) = path.build() {
                        window.paint_path(path, ink);
                    }
                }
            },
        )
        .flex_none()
        .size(px(side))
    }
}
