// SPDX-License-Identifier: GPL-3.0-or-later

//! The cell field as a view: draws `cells` and advances it on a timer while it may move.

use std::cell::Cell as Counter;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::{
    App, BorderStyle, Bounds, Context, Hsla, IntoElement, Pixels, Render, Styled as _,
    Subscription, Task, Window, canvas, point, px, quad, size,
};

use crate::cells::{Cell, Field, Tone, cells, hole};

/// Frames per second unless asked otherwise.
pub const DEFAULT_FPS: f32 = 12.;
/// Where the animation starts, and so the frame shown when it never runs. The approved
/// mock-up's still frame.
const STILL_SECONDS: f32 = 2.;
/// A tick that arrives later than this (a stalled process, a laptop that slept) advances
/// the animation only this much, so it does not jump.
const MAX_STEP: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tones {
    pub past: Hsla,
    pub now: Hsla,
    pub next: Hsla,
}

impl Tones {
    fn of(&self, tone: Tone) -> Hsla {
        match tone {
            Tone::Past => self.past,
            Tone::Now => self.now,
            Tone::Next => self.next,
        }
    }
}

pub struct CellField {
    field: Field,
    tones: Tones,
    interval: Duration,
    /// Explicit "keep still" mark.
    still: bool,
    /// Animation time. It only grows while ticks arrive, so a stopped field resumes where
    /// it was.
    seconds: f32,
    /// When the previous tick ran; `None` while stopped.
    last_tick: Option<Instant>,
    /// The running timer. Present only while the field moves: no timer, no redraws.
    ticker: Option<Task<()>>,
    painted: Rc<Counter<u64>>,
    _activation: Subscription,
}

impl CellField {
    pub fn new(
        field: Field,
        tones: Tones,
        still: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self {
            field,
            tones,
            interval: Duration::from_secs_f32(1. / DEFAULT_FPS),
            still,
            seconds: STILL_SECONDS,
            last_tick: None,
            ticker: None,
            painted: Rc::default(),
            _activation: cx
                .observe_window_activation(window, |this, window, cx| this.sync(window, cx)),
        };
        this.sync(window, cx);
        this
    }

    /// Sets the frame rate. Takes effect the next time the field starts moving.
    pub fn with_fps(mut self, fps: f32) -> Self {
        if fps.is_finite() && fps > 0. {
            self.interval = Duration::from_secs_f32(1. / fps);
        }
        self
    }

    pub fn set_still(&mut self, still: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.still = still;
        self.sync(window, cx);
    }

    pub fn set_field(&mut self, field: Field, cx: &mut Context<Self>) {
        if self.field != field {
            self.field = field;
            cx.notify();
        }
    }

    pub fn set_tones(&mut self, tones: Tones, cx: &mut Context<Self>) {
        if self.tones != tones {
            self.tones = tones;
            cx.notify();
        }
    }

    /// How many times the field has been painted. Shared, so it outlives the view.
    pub fn paint_counter(&self) -> Rc<Counter<u64>> {
        self.painted.clone()
    }

    /// Whether a timer is running right now.
    pub fn is_moving(&self) -> bool {
        self.ticker.is_some()
    }

    fn may_move(&self, window: &Window, cx: &App) -> bool {
        !self.still && !cx.reduce_motion() && window.is_window_active()
    }

    /// Starts or stops the timer to match whether the field may move. It reacts to the window
    /// and to `set_still`; GPUI offers no signal for `App::reduce_motion`, so a change there is
    /// noticed by the next tick (to stop) or the next call to this method (to start).
    pub fn sync(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !self.may_move(window, cx) {
            self.stop();
            return;
        }
        if self.ticker.is_some() {
            return;
        }
        self.last_tick = Some(cx.background_executor().now());
        let interval = self.interval;
        self.ticker = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(interval).await;
                let keep_going = this
                    .update_in(cx, |this, window, cx| this.tick(window, cx))
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        }));
    }

    fn stop(&mut self) {
        self.ticker = None;
        self.last_tick = None;
    }

    /// Advances by the time that really passed. Returns whether to keep ticking.
    fn tick(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        if !self.may_move(window, cx) {
            self.stop();
            return false;
        }
        let now = cx.background_executor().now();
        let elapsed = self
            .last_tick
            .map_or(Duration::ZERO, |last| now.saturating_duration_since(last))
            .min(MAX_STEP);
        self.last_tick = Some(now);
        self.seconds += elapsed.as_secs_f32();
        cx.notify();
        true
    }

    #[cfg(test)]
    fn seconds(&self) -> f32 {
        self.seconds
    }
}

fn paint_cell(origin: Bounds<Pixels>, cell: &Cell, color: Hsla, window: &mut Window) {
    let bounds = Bounds {
        origin: origin.origin + point(px(cell.x), px(cell.y)),
        size: size(px(cell.size), px(cell.size)),
    };
    let hole = hole(cell.size);
    if hole == 0. {
        window.paint_quad(quad(
            bounds,
            px(0.),
            color,
            px(0.),
            Hsla::transparent_black(),
            BorderStyle::Solid,
        ));
    } else {
        // A thick border with no fill: the hole shows what is really behind the square,
        // and it is one `paint_quad` call. A filled square with a hole cut out would need
        // the same four strips; one painted in the background colour would cost a second
        // square and lie about the background.
        window.paint_quad(quad(
            bounds,
            px(0.),
            Hsla::transparent_black(),
            px((cell.size - hole) / 2.),
            color,
            BorderStyle::Solid,
        ));
    }
}

impl Render for CellField {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (field, tones, seconds) = (self.field, self.tones, self.seconds);
        let painted = self.painted.clone();
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                painted.set(painted.get() + 1);
                let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                for cell in cells(field, w, h, seconds) {
                    paint_cell(bounds, &cell, tones.of(cell.tone), window);
                }
            },
        )
        .size_full()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::AppContext as _;
    use gpui_kit::base::Root;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Entity, TestAppContext, VisualTestContext, hsla};

    fn tones() -> Tones {
        Tones {
            past: hsla(0., 0., 0.6, 1.),
            now: hsla(0.05, 1., 0.55, 1.),
            next: hsla(0., 0., 0.1, 1.),
        }
    }

    /// A window with a field in it, active, and one frame drawn.
    fn open(still: bool, cx: &mut TestAppContext) -> (Entity<CellField>, &mut VisualTestContext) {
        cx.update(gpui_kit::init);
        let mut field = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| CellField::new(Field::Ring, tones(), still, window, cx));
            field = Some(view.clone());
            Root::new(view, window, cx)
        });
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        let field = field.unwrap();
        // Activation arrives after construction; the observer starts the timer.
        draw(cx);
        (field, cx)
    }

    fn draw(cx: &mut VisualTestContext) {
        cx.update(|window, cx| window.render_frame(cx));
    }

    fn seconds(field: &Entity<CellField>, cx: &mut VisualTestContext) -> f32 {
        field.read_with(cx, |field, _| field.seconds())
    }

    fn run(cx: &mut VisualTestContext, time: Duration) {
        cx.executor().advance_clock(time);
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn moves_while_active(cx: &mut TestAppContext) {
        let (field, cx) = open(false, cx);
        assert!(field.read_with(cx, |f, _| f.is_moving()));
        let before = seconds(&field, cx);
        run(cx, Duration::from_secs(1));
        let after = seconds(&field, cx);
        assert!((after - before - 1.).abs() < 0.2, "{before} -> {after}");
    }

    #[gpui_kit::test]
    fn does_not_move_with_the_window_inactive(cx: &mut TestAppContext) {
        let (field, cx) = open(false, cx);
        run(cx, Duration::from_millis(500));
        cx.deactivate_window();
        assert!(!field.read_with(cx, |f, _| f.is_moving()));
        let frozen = seconds(&field, cx);
        run(cx, Duration::from_secs(5));
        assert_eq!(seconds(&field, cx), frozen);
    }

    #[gpui_kit::test]
    fn does_not_move_with_reduced_motion(cx: &mut TestAppContext) {
        let (field, cx) = open(false, cx);
        cx.update(|_, cx| cx.set_reduce_motion(true));
        // The pending tick notices and stops the timer.
        run(cx, Duration::from_secs(1));
        assert!(!field.read_with(cx, |f, _| f.is_moving()));
        let frozen = seconds(&field, cx);
        run(cx, Duration::from_secs(5));
        assert_eq!(seconds(&field, cx), frozen);
    }

    #[gpui_kit::test]
    fn reduced_motion_from_the_start_never_starts(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(|cx| cx.set_reduce_motion(true));
        let (field, cx) = open(false, cx);
        assert!(!field.read_with(cx, |f, _| f.is_moving()));
        run(cx, Duration::from_secs(5));
        assert_eq!(seconds(&field, cx), STILL_SECONDS);
    }

    #[gpui_kit::test]
    fn does_not_move_when_marked_still(cx: &mut TestAppContext) {
        let (field, cx) = open(true, cx);
        assert!(!field.read_with(cx, |f, _| f.is_moving()));
        run(cx, Duration::from_secs(5));
        assert_eq!(seconds(&field, cx), STILL_SECONDS);
    }

    #[gpui_kit::test]
    fn still_mark_can_stop_and_restart_it(cx: &mut TestAppContext) {
        let (field, cx) = open(false, cx);
        cx.update(|window, cx| field.update(cx, |f, cx| f.set_still(true, window, cx)));
        assert!(!field.read_with(cx, |f, _| f.is_moving()));
        let frozen = seconds(&field, cx);
        run(cx, Duration::from_secs(3));
        assert_eq!(seconds(&field, cx), frozen);

        cx.update(|window, cx| field.update(cx, |f, cx| f.set_still(false, window, cx)));
        run(cx, Duration::from_secs(1));
        assert!(seconds(&field, cx) > frozen + 0.8);
    }

    #[gpui_kit::test]
    fn resumes_where_it_stopped_without_a_jump(cx: &mut TestAppContext) {
        let (field, cx) = open(false, cx);
        run(cx, Duration::from_secs(1));
        cx.deactivate_window();
        let frozen = seconds(&field, cx);
        // A long time away, then back.
        run(cx, Duration::from_secs(600));
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        assert_eq!(seconds(&field, cx), frozen);
        run(cx, Duration::from_secs(1));
        let resumed = seconds(&field, cx);
        assert!(
            resumed > frozen && resumed - frozen < 1.5,
            "{frozen} -> {resumed}"
        );
    }

    #[gpui_kit::test]
    fn a_late_tick_does_not_jump(cx: &mut TestAppContext) {
        let (field, cx) = open(false, cx);
        let before = seconds(&field, cx);
        // As if the previous tick had run ten minutes ago (the fake clock cannot skip time
        // without running every timer in between).
        cx.update(|window, cx| {
            field.update(cx, |f, cx| {
                let now = cx.background_executor().now();
                f.last_tick = now.checked_sub(Duration::from_secs(600));
                assert!(f.tick(window, cx));
            })
        });
        let step = seconds(&field, cx) - before;
        assert!(step <= MAX_STEP.as_secs_f32() + 0.01, "{step}");
    }

    #[gpui_kit::test]
    fn paints_only_when_it_changes(cx: &mut TestAppContext) {
        let (field, cx) = open(true, cx);
        let painted = field.read_with(cx, |f, _| f.paint_counter());
        draw(cx);
        let first = painted.get();
        assert!(first >= 1);
        run(cx, Duration::from_secs(5));
        draw(cx);
        // Nothing marked it dirty, so the frame replays or skips it.
        assert!(painted.get() <= first + 1, "{} -> {}", first, painted.get());
    }
}
