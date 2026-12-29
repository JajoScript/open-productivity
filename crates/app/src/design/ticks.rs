// SPDX-License-Identifier: GPL-3.0-or-later

//! The two small movements inside a control: a box that fills and draws its mark, and a
//! number that comes in when it changes.

use std::time::Instant;

use gpui_kit::component::{Icon, IconName, StyledExt as _};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Div, ElementId, Global, Hsla, PathBuilder, SharedString, Window, canvas, div, point, px,
};

use crate::design::scale::*;
use crate::design::transitions::{self, FILL, STAGGER, TICK, Transition};

/// What the numbers and the boxes on screen are of. With another one, they are simply drawn:
/// another list, workspace, language or day is not a change of what was there.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Epoch(pub u64);
impl Global for Epoch {}

fn epoch(cx: &App) -> u64 {
    cx.try_global::<Epoch>().map_or(0, |epoch| epoch.0)
}

/// How much of the box is filled, and of its mark drawn, `since` it was completed.
pub(crate) fn tick_at(since: Instant, now: Instant) -> (f32, f32) {
    let gone = now.saturating_duration_since(since).as_secs_f32();
    let fill = gone / FILL.as_secs_f32();
    let mark = (gone - STAGGER.as_secs_f32()) / TICK.as_secs_f32();
    (fill.clamp(0., 1.), mark.clamp(0., 1.))
}

#[derive(Default)]
struct Tick {
    checked: Option<bool>,
    since: Option<Instant>,
}

/// How far the box known by `key` is on the way of being completed, if it is. It is when it
/// was drawn empty and now is not.
pub(crate) fn ticking(
    key: SharedString,
    checked: bool,
    window: &mut Window,
    cx: &mut App,
) -> Option<(f32, f32)> {
    let key: SharedString = format!("tick-{key}-{}", epoch(cx)).into();
    let state = window.use_keyed_state(ElementId::Name(key), cx, |_, _| Tick::default());
    let now = cx.background_executor().now();
    let still = transitions::still(cx);
    let since = state.update(cx, |tick, _| {
        let was = tick.checked.replace(checked);
        if !checked || still {
            tick.since = None;
        } else if was == Some(false) {
            tick.since = Some(now);
        }
        tick.since = tick
            .since
            .filter(|&since| now.saturating_duration_since(since) < STAGGER + TICK);
        tick.since
    });
    since.map(|since| {
        window.request_animation_frame();
        tick_at(since, now)
    })
}

/// The square of a box. `ticking` is how far it is on the way of being completed.
pub(crate) fn check_square(
    side: f32,
    checked: bool,
    ticking: Option<(f32, f32)>,
    border: Hsla,
    fill: Hsla,
    mark: Hsla,
) -> Div {
    let square = div()
        .relative()
        .flex_none()
        .size(px(side))
        .h_flex()
        .items_center()
        .justify_center();
    match ticking {
        Some((filled, drawn)) => square
            .child(div().absolute().inset_0().border_2().border_color(border))
            .child(div().absolute().inset_0().bg(fill).opacity(filled))
            .child(stroke(drawn, mark)),
        None if checked => square.bg(fill).child(
            Icon::new(IconName::Check)
                .size(px(ICON_SMALL))
                .text_color(mark),
        ),
        None => square.border_2().border_color(border),
    }
}

/// The first `drawn` of the mark of the check icon, stroke by stroke as a hand would.
fn stroke(drawn: f32, ink: Hsla) -> impl IntoElement {
    // The points of the icon, in its 24 by 24, and its width.
    const POINTS: [(f32, f32); 3] = [(4., 12.), (9., 17.), (20., 6.)];
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            if drawn <= 0. {
                return;
            }
            let scale = f32::from(bounds.size.width) / 24.;
            let at = |(x, y): (f32, f32)| bounds.origin + point(px(x * scale), px(y * scale));
            let length = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0).hypot(b.1 - a.1);
            let mut left = drawn * (length(POINTS[0], POINTS[1]) + length(POINTS[1], POINTS[2]));
            let mut path = PathBuilder::stroke(px(2. * scale));
            path.move_to(at(POINTS[0]));
            for pair in POINTS.windows(2) {
                let (from, to) = (pair[0], pair[1]);
                let part = (left / length(from, to)).min(1.);
                if part <= 0. {
                    break;
                }
                path.line_to(at((
                    from.0 + (to.0 - from.0) * part,
                    from.1 + (to.1 - from.1) * part,
                )));
                left -= length(from, to);
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, ink);
            }
        },
    )
    .size(px(ICON_SMALL))
}

#[derive(Default)]
struct Counted {
    value: Option<usize>,
    up: bool,
    coming: Transition,
}

/// A number that comes in from below when it goes up, and from above when it goes down.
#[derive(IntoElement)]
pub(crate) struct Ticker {
    key: SharedString,
    value: usize,
    text: SharedString,
}

impl Ticker {
    /// `key` tells it apart from its siblings; `value` says which way `text` changed.
    pub(crate) fn new(
        key: impl Into<SharedString>,
        value: usize,
        text: impl Into<SharedString>,
    ) -> Self {
        Self {
            key: key.into(),
            value,
            text: text.into(),
        }
    }
}

impl RenderOnce for Ticker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key: SharedString = format!("count-{}-{}", self.key, epoch(cx)).into();
        let state = window.use_keyed_state(ElementId::Name(key), cx, |_, _| Counted::default());
        let (open, up) = state.update(cx, |counted, cx| {
            if let Some(was) = counted.value.replace(self.value)
                && was != self.value
            {
                counted.up = self.value > was;
                counted.coming = Transition::default();
                counted.coming.appear(false, window, cx);
            }
            let open = counted.coming.toward(true, transitions::CLOSE, window, cx);
            (open, counted.up)
        });
        let from = if up { 1. } else { -1. } * transitions::SHIFT_NUMBER;
        transitions::arrive(div(), open, 0., from)
            .when(open < 1., |this| {
                this.debug_selector(|| "number-coming".into())
            })
            .child(self.text)
    }
}
