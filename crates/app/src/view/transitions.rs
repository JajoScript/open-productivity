// SPDX-License-Identifier: GPL-3.0-or-later

//! How things arrive, leave and unfold. Every duration, curve and distance of the interface's
//! movement is here.
//!
//! State, focus and announcements change at once; a `Transition` only says how much of the
//! way the drawing has gone. GPUI keeps nothing of what stops being drawn and cannot make a
//! subtree inert, so whoever wants to show something leaving draws it again with no ids, no
//! focus handles and no listeners.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::component::StyledExt as _;
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, Window, canvas, div, px};

pub(super) const OPEN: Duration = Duration::from_millis(200);
/// Leaving is always shorter than arriving.
pub(super) const CLOSE: Duration = Duration::from_millis(150);
/// The box of what is completed fills, and then, a moment into it, its mark is drawn.
pub(super) const FILL: Duration = Duration::from_millis(100);
pub(super) const TICK: Duration = Duration::from_millis(150);
pub(super) const STAGGER: Duration = Duration::from_millis(40);
/// How far a number comes from when it changes.
pub(super) const SHIFT_NUMBER: f32 = 3.;
/// How far a menu comes from, and a panel or a notice.
pub(super) const SHIFT: f32 = 4.;
pub(super) const SHIFT_PANEL: f32 = 8.;
/// cubic-bezier(0.22, 1, 0.36, 1), for everything that moves.
const SMOOTH_OUT: [f32; 4] = [0.22, 1., 0.36, 1.];

/// Tests start still, so the ones that are not about movement see the final state at once.
#[cfg(test)]
pub(super) struct MovingInTests;
#[cfg(test)]
impl gpui_kit::Global for MovingInTests {}

pub(super) fn still(cx: &App) -> bool {
    #[cfg(test)]
    if !cx.has_global::<MovingInTests>() {
        return true;
    }
    cx.reduce_motion()
}

/// The y of the curve at the time `x`, both from 0 to 1.
pub(super) fn smooth_out(x: f32) -> f32 {
    let [x1, y1, x2, y2] = SMOOTH_OUT;
    let at = |a: f32, b: f32, s: f32| {
        let r = 1. - s;
        3. * r * r * s * a + 3. * r * s * s * b + s * s * s
    };
    // x grows with s, so it can be searched by halves.
    let (mut low, mut high) = (0., 1.);
    for _ in 0..20 {
        let s = (low + high) / 2.;
        if at(x1, x2, s) < x {
            low = s;
        } else {
            high = s;
        }
    }
    at(y1, y2, (low + high) / 2.)
}

/// How open something is, from 0 (gone) to 1 (there). Turned around halfway, it goes on from
/// where it was. It asks for frames only while it is on the way.
#[derive(Default)]
pub(super) struct Transition {
    /// Which way it goes, from where and since when. `None` until it is first looked at.
    way: Option<(bool, f32, Instant)>,
    value: f32,
}

impl Transition {
    /// The first time it is found as it is asked for, with no movement.
    pub(super) fn toward(
        &mut self,
        open: bool,
        closing: Duration,
        window: &mut Window,
        cx: &App,
    ) -> f32 {
        let now = cx.background_executor().now();
        let target = if open { 1. } else { 0. };
        let settled = (open, target, now);
        let (was_open, mut from, mut since) = *self.way.get_or_insert(settled);
        if still(cx) {
            self.way = Some(settled);
            self.value = target;
            return target;
        }
        if was_open != open {
            (from, since) = (self.value, now);
            self.way = Some((open, from, since));
        }
        let duration = if open { OPEN } else { closing };
        let progress = now.saturating_duration_since(since).as_secs_f32() / duration.as_secs_f32();
        self.value = if from == target || progress >= 1. {
            self.way = Some(settled);
            target
        } else {
            window.request_animation_frame();
            from + (target - from) * smooth_out(progress)
        };
        self.value
    }

    /// For what comes in with a movement and goes at once: it starts from nothing each time.
    pub(super) fn appear(&mut self, shown: bool, window: &mut Window, cx: &App) -> f32 {
        if !shown {
            self.way = Some((false, 0., cx.background_executor().now()));
            self.value = 0.;
            return 0.;
        }
        self.way
            .get_or_insert((false, 0., cx.background_executor().now()));
        self.toward(true, CLOSE, window, cx)
    }

    /// What the last look gave.
    pub(super) fn value(&self) -> f32 {
        self.value
    }
}

/// Faded and `(dx, dy)` away at 0, in its place at 1. It moves what is painted and what is
/// pressed, not what is around it.
pub(super) fn arrive<E: Styled>(element: E, open: f32, dx: f32, dy: f32) -> E {
    if open >= 1. {
        return element;
    }
    element
        .opacity(open)
        .left(px(dx * (1. - open)))
        .top(px(dy * (1. - open)))
}

/// A part that opens and closes its height.
#[derive(Default)]
pub(super) struct Fold {
    pub(super) transition: Transition,
    /// The height of what is inside, as last drawn.
    height: Rc<Cell<f32>>,
}

impl Fold {
    /// `content` cut to as much of its height as `open` says. At 1 nothing is cut.
    pub(super) fn frame(&self, open: f32, content: impl IntoElement) -> Div {
        let height = self.height.clone();
        let drawn = self.height.get();
        div()
            .flex_none()
            .v_flex()
            .when(open < 1., |this| this.h(px(drawn * open)).overflow_hidden())
            .child(
                div().relative().flex_none().v_flex().child(content).child(
                    canvas(
                        move |bounds, _, _| height.set(f32::from(bounds.size.height)),
                        |_, (), _, _| {},
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_starts_at_0_ends_at_1_and_is_fast_first() {
        assert!(smooth_out(0.) < 0.001);
        assert!((smooth_out(1.) - 1.).abs() < 0.001);
        assert!(smooth_out(0.5) > 0.9);
        assert!(smooth_out(0.1) > 0.3 && smooth_out(0.1) < 0.6);
    }
}
