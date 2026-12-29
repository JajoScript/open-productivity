// SPDX-License-Identifier: GPL-3.0-or-later

//! An illustration of squares as a view: it draws the scene into one image per frame and moves
//! it on a timer while it may move. The squares are not painted one by one: a frame is about
//! 15,000 of them, and a single image costs a small part of that.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
#[cfg(test)]
use std::sync::Weak;
use std::time::{Duration, Instant};

use gpui_kit::{
    App, Bounds, Context, Corners, Hsla, IntoElement, Pixels, Render, RenderImage, Styled as _,
    Subscription, Task, Window, canvas, px,
};
use image::{Frame, RgbaImage};

use crate::design::scenes::{self, CALM, Grid, Scene};

/// Frames per second.
pub const FPS: f32 = 12.;
/// A tick that arrives later than this (a stalled process, a laptop that slept) advances the
/// animation only this much, so it does not jump.
const MAX_STEP: Duration = Duration::from_millis(250);

/// What to show and how.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub scene: Scene,
    /// One firework for each task completed, as many as the scene allows.
    pub fireworks: usize,
    /// Whether the scene starts with its celebration; otherwise it starts in calm.
    pub celebrating: bool,
    pub dark: bool,
    /// Side of a square in logical pixels: 4, or 3 in a narrow window.
    pub cell: usize,
    pub height: f32,
    pub ink: Hsla,
    pub signal: Hsla,
    pub past: Hsla,
}

/// Everything a picture depends on: when it is the same, so is the image.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Key {
    size: (usize, usize),
    unit: usize,
    gap: usize,
    scene: Scene,
    fireworks: usize,
    dark: bool,
    still: bool,
    seconds: u64,
    colors: [[u8; 4]; 3],
}

#[derive(Default)]
struct Cache {
    grid: Option<Grid>,
    key: Option<Key>,
    image: Option<Arc<RenderImage>>,
    /// The images that were made, to see that the old ones are let go.
    #[cfg(test)]
    made: Vec<Weak<RenderImage>>,
    #[cfg(test)]
    drawn: u32,
}

pub struct SceneView {
    look: Look,
    /// Whether it is in view: out of view it does not move.
    visible: bool,
    seconds: f64,
    last_tick: Option<Instant>,
    /// The running timer. Present only while the scene moves: no timer, no redraws.
    ticker: Option<Task<()>>,
    cache: Rc<RefCell<Cache>>,
    #[cfg(test)]
    ticks: u32,
    _activation: Subscription,
}

fn bgra(color: Hsla) -> [u8; 4] {
    let c = color.to_rgb();
    let byte = |x: f32| (x.clamp(0., 1.) * 255.).round() as u8;
    [byte(c.b), byte(c.g), byte(c.r), 255]
}

/// The side of a square and the gap between two, in device pixels, for a square of `cell`
/// logical pixels at `scale`.
pub fn pitch(cell: usize, scale: f32) -> (usize, usize) {
    let scale = if scale.is_finite() && scale > 0. {
        scale
    } else {
        1.
    };
    let unit = (cell as f32 * scale).round().max(2.) as usize;
    // A pixel of gap at 100 and 125 %, two at 150 % and over, as the mock-up has it.
    let gap = (scale.round() as usize).clamp(1, 2).min(unit - 1);
    (unit, gap)
}

impl SceneView {
    pub fn new(look: Look, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            look,
            visible: true,
            seconds: Self::start(&look),
            last_tick: None,
            ticker: None,
            cache: Rc::default(),
            #[cfg(test)]
            ticks: 0,
            _activation: cx
                .observe_window_activation(window, |this, window, cx| this.sync(window, cx)),
        };
        this.sync(window, cx);
        this
    }

    /// Where the time starts: at the beginning to celebrate, and well after it in calm.
    fn start(look: &Look) -> f64 {
        match look.scene {
            Scene::Sunset | Scene::Summit if !look.celebrating => CALM,
            _ => 0.,
        }
    }

    /// Changes what is shown. A different scene starts over; the same one goes on.
    pub fn show(&mut self, look: Look, window: &mut Window, cx: &mut Context<Self>) {
        let changed = look.scene != self.look.scene
            || (look.celebrating && !self.look.celebrating)
            || look.fireworks != self.look.fireworks && look.celebrating;
        if changed {
            self.seconds = Self::start(&look);
        } else if !look.celebrating && self.look.celebrating {
            // The celebration is over for good: calm.
            self.seconds = self.seconds.max(Self::start(&look));
        }
        if self.look != look {
            self.look = look;
            cx.notify();
        }
        self.sync(window, cx);
    }

    pub fn set_visible(&mut self, visible: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.visible = visible;
        self.sync(window, cx);
    }

    fn may_move(&self, window: &Window, cx: &App) -> bool {
        self.visible && !cx.reduce_motion() && window.is_window_active()
    }

    /// Starts or stops the timer to match whether the scene may move.
    pub fn sync(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !self.may_move(window, cx) {
            self.stop();
            return;
        }
        if self.ticker.is_some() {
            return;
        }
        self.last_tick = Some(cx.background_executor().now());
        let interval = Duration::from_secs_f32(1. / FPS);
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
        self.seconds += elapsed.as_secs_f64();
        #[cfg(test)]
        {
            self.ticks += 1;
        }
        cx.notify();
        true
    }

    /// The step of "how it works" that is going on, for the labels under the picture; -1 when
    /// none or when this is another scene.
    pub fn step(&self, cx: &App) -> i32 {
        match self.look.scene {
            Scene::How => scenes::how_step(self.seconds, cx.reduce_motion()),
            _ => -1,
        }
    }

    #[cfg(test)]
    pub fn is_moving(&self) -> bool {
        self.ticker.is_some()
    }

    #[cfg(test)]
    pub fn seconds(&self) -> f64 {
        self.seconds
    }

    #[cfg(test)]
    pub fn look(&self) -> Look {
        self.look
    }

    /// How many images were made, and how many of them are still alive.
    #[cfg(test)]
    pub fn images(&self) -> (usize, usize) {
        let cache = self.cache.borrow();
        let alive = cache.made.iter().filter(|w| w.strong_count() > 0).count();
        (cache.made.len(), alive)
    }

    /// How many times a frame was drawn from the scene, as opposed to painted again.
    #[cfg(test)]
    pub fn drawn(&self) -> u32 {
        self.cache.borrow().drawn
    }
}

/// Paints the image of the scene in `bounds`, making it first if nothing like it was made.
fn paint(
    look: Look,
    still: bool,
    seconds: f64,
    cache: &RefCell<Cache>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let scale = window.scale_factor();
    let device = |logical: Pixels| (f32::from(logical) * scale).round().max(0.) as usize;
    let (w, h) = (device(bounds.size.width), device(bounds.size.height));
    if w == 0 || h == 0 {
        return;
    }
    let (unit, gap) = pitch(look.cell, scale);
    let key = Key {
        size: (w, h),
        unit,
        gap,
        scene: look.scene,
        fireworks: look.fireworks,
        dark: look.dark,
        still,
        seconds: seconds.to_bits(),
        colors: [bgra(look.ink), bgra(look.signal), bgra(look.past)],
    };
    let mut cache = cache.borrow_mut();
    if cache.key != Some(key) {
        let (cols, rows) = (w.div_ceil(unit), (h / unit).max(1));
        let grid = match cache.grid.take() {
            Some(grid) if (grid.w, grid.h) == (cols, rows) => grid,
            _ => Grid::new(cols, rows),
        };
        let mut grid = grid;
        grid.dark = look.dark;
        scenes::draw(&mut grid, look.scene, seconds, still, look.fireworks);
        let mut pixels = vec![0u8; w * h * 4];
        scenes::paint_squares(&grid, unit, gap, key.colors, &mut pixels, w, h);
        cache.grid = Some(grid);
        let image = RgbaImage::from_raw(w as u32, h as u32, pixels).expect("sized to fit");
        let new = Arc::new(RenderImage::new(vec![Frame::new(image)]));
        // The one before goes, so the memory does not grow with every frame.
        if let Some(old) = cache.image.replace(new.clone()) {
            window.drop_image(old).ok();
        }
        cache.key = Some(key);
        #[cfg(test)]
        {
            cache.made.push(Arc::downgrade(&new));
            cache.drawn += 1;
        }
    }
    if let Some(image) = cache.image.clone() {
        window
            .paint_image(bounds, bounds, Corners::default(), image, 0, false)
            .ok();
    }
}

impl Render for SceneView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (look, cache, seconds) = (self.look, self.cache.clone(), self.seconds);
        // "Motion: Stopped" is the last picture; a window that is only inactive, or a scene out
        // of view, stays where it was.
        let still = cx.reduce_motion();
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| paint(look, still, seconds, &cache, bounds, window),
        )
        .w_full()
        .h(px(look.height))
    }
}
