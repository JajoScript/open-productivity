// SPDX-License-Identifier: GPL-3.0-or-later

//! Cell field example, to look at it and to measure what it costs. Run it with
//! `cargo run --release -p open-productivity-app --example cell_field -- [day|python] [--still] [--dark] [--fps N] [--fill]`.
//! Closing the window ends the program and prints how many frames the field painted.

#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

// The crate root is the example file itself, so the module paths are explicit.
#[path = "../src/components/cell_field.rs"]
#[allow(dead_code)]
mod cell_field;
#[path = "../src/design/cells.rs"]
#[allow(dead_code)]
mod cells;
// Where `cell_field.rs` looks for `cells`, as it does in the application.
mod design {
    pub(crate) use crate::cells;
}

use std::cell::Cell as Counter;
use std::rc::Rc;
use std::time::Instant;

use gpui_kit::component::{Theme, ThemeMode, TitleBar};
use gpui_kit::prelude::*;
use gpui_kit::{
    Bounds, Context, Entity, Hsla, StyleRefinement, Window, WindowBounds, canvas, div, px, rgb,
    size,
};

use crate::cell_field::{CellField, DEFAULT_FPS, Tones};
use crate::design::cells::Field;

const TITLE: &str = "cell field";
/// Rows of static text around the field, so that redrawing the window costs something real.
const ROWS: usize = 60;

struct Options {
    field: Field,
    still: bool,
    dark: bool,
    fps: f32,
    /// Fill the free space instead of the size of the design.
    fill: bool,
}

impl Options {
    fn parse() -> Self {
        let mut options = Self {
            field: Field::Day { now: 11.5 },
            still: false,
            dark: false,
            fps: DEFAULT_FPS,
            fill: false,
        };
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "day" => options.field = Field::Day { now: 11.5 },
                "python" => options.field = Field::Python { dark: false },
                "--still" => options.still = true,
                "--dark" => options.dark = true,
                "--fill" => options.fill = true,
                "--fps" => match args.next().and_then(|n| n.parse::<f32>().ok()) {
                    Some(fps) if fps > 0. => options.fps = fps,
                    _ => usage("--fps needs a number above 0"),
                },
                other => usage(&format!("unknown argument {other}")),
            }
        }
        if let Field::Python { dark } = &mut options.field {
            *dark = options.dark;
        }
        options
    }
}

fn usage(problem: &str) -> ! {
    eprintln!("cell field: {problem}");
    eprintln!("usage: cell_field [day|python] [--still] [--dark] [--fps N] [--fill]");
    std::process::exit(2);
}

struct Palette {
    paper: Hsla,
    ink: Hsla,
    tones: Tones,
}

impl Palette {
    fn new(dark: bool) -> Self {
        let signal: Hsla = rgb(0xFF5C1A).into();
        if dark {
            Self {
                paper: rgb(0x111315).into(),
                ink: rgb(0xE6E8E8).into(),
                tones: Tones {
                    past: rgb(0x5C6469).into(),
                    now: signal,
                    next: rgb(0xE6E8E8).into(),
                },
            }
        } else {
            Self {
                paper: rgb(0xDFE2E2).into(),
                ink: rgb(0x14171A).into(),
                tones: Tones {
                    past: rgb(0x979E9F).into(),
                    now: signal,
                    next: rgb(0x14171A).into(),
                },
            }
        }
    }
}

/// Static text. It never changes, so a cached view should not render it again.
struct Content {
    ink: Hsla,
    renders: Rc<Counter<u32>>,
}

impl Render for Content {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        div()
            .size_full()
            .overflow_hidden()
            .text_color(self.ink)
            .children((0..ROWS).map(|row| {
                div()
                    .h(px(12.))
                    .px_2()
                    .text_xs()
                    .child(format!("row {row:02}  ·  static text that is not redrawn"))
            }))
    }
}

struct Example {
    content: Entity<Content>,
    field: Entity<CellField>,
    /// Frames drawn with the field in them.
    painted: Rc<Counter<u64>>,
    paper: Hsla,
    /// Size of the field, or `None` to fill the free space.
    field_size: Option<(f32, f32)>,
}

impl Render for Example {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        // The field is never cached, so it is painted whenever the window is: an element beside
        // it that counts its own paints counts the field's.
        let painted = self.painted.clone();
        let count = canvas(
            |_, _, _| (),
            move |_, (), _, _| painted.set(painted.get() + 1),
        )
        .absolute()
        .size_full();
        div()
            .size_full()
            .flex()
            .bg(self.paper)
            .child(
                self.content
                    .clone()
                    .cached(StyleRefinement::default().w(px(420.)).h_full()),
            )
            .child(match self.field_size {
                Some((w, h)) => div()
                    .relative()
                    .w(px(w))
                    .h(px(h))
                    .child(self.field.clone())
                    .child(count),
                None => div()
                    .relative()
                    .flex_1()
                    .h_full()
                    .child(self.field.clone())
                    .child(count),
            })
    }
}

fn main() {
    let options = Options::parse();
    let started = Instant::now();
    let painted: Rc<Counter<u64>> = Rc::default();
    let renders: Rc<Counter<u32>> = Rc::default();

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run({
            let (painted, renders) = (painted.clone(), renders.clone());
            move |cx| {
                gpui_kit::init(cx);
                Theme::change(
                    if options.dark {
                        ThemeMode::Dark
                    } else {
                        ThemeMode::Light
                    },
                    None,
                    cx,
                );

                // Closing the window ends the program, with the numbers of the run.
                let (counter, content_renders) = (painted.clone(), renders.clone());
                cx.on_window_closed(move |cx, _| {
                    if cx.windows().is_empty() {
                        let frames = counter.get();
                        let seconds = started.elapsed().as_secs_f32();
                        println!(
                            "painted {frames} field frames in {seconds:.1} s; static content rendered {} time(s)",
                            content_renders.get()
                        );
                        cx.quit();
                    }
                })
                .detach();

                let mut window = TitleBar::window_options();
                if let Some(titlebar) = window.titlebar.as_mut() {
                    titlebar.title = Some(TITLE.into());
                }
                window.window_bounds = Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1200.), px(760.)),
                    cx,
                )));

                let palette = Palette::new(options.dark);
                gpui_kit::open_window(window, cx, move |window, cx| {
                    let field = cx.new(|cx| {
                        CellField::new(
                            options.field,
                            palette.tones,
                            options.still,
                            options.fps,
                            window,
                            cx,
                        )
                    });
                    let content = cx.new(|_| Content {
                        ink: palette.ink,
                        renders,
                    });
                    cx.new(|_| Example {
                        content,
                        field,
                        painted,
                        paper: palette.paper,
                        field_size: (!options.fill).then_some(match options.field {
                            Field::Day { .. } => (696., 215.),
                            Field::Python { .. } => (518., 518.),
                        }),
                    })
                })
                .detach_and_log_err(cx);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::TestAppContext;
    use gpui_kit::base::Root;
    use gpui_kit::test::TestWindowExt as _;
    use std::time::Duration;

    /// Notifying only the field redraws it and leaves the cached static content alone.
    #[gpui_kit::test]
    fn the_field_advancing_does_not_render_the_rest(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let palette = Palette::new(false);
        let renders: Rc<Counter<u32>> = Rc::default();
        let painted: Rc<Counter<u64>> = Rc::default();
        let (_, cx) = cx.add_window_view(|window, cx| {
            let field = cx.new(|cx| {
                CellField::new(
                    Field::Python { dark: false },
                    palette.tones,
                    false,
                    DEFAULT_FPS,
                    window,
                    cx,
                )
            });
            let content = cx.new(|_| Content {
                ink: palette.ink,
                renders: renders.clone(),
            });
            Root::new(
                cx.new(|_| Example {
                    content,
                    field,
                    painted: painted.clone(),
                    paper: palette.paper,
                    field_size: Some((518., 518.)),
                }),
                window,
                cx,
            )
        });
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
        let (renders_before, painted_before) = (renders.get(), painted.get());

        for _ in 0..24 {
            cx.executor().advance_clock(Duration::from_millis(84));
            cx.run_until_parked();
            // `render_frame` would refresh everything and defeat the cache.
            cx.update(|window, cx| window.draw(cx).clear(cx));
        }

        assert!(painted.get() >= painted_before + 20);
        assert_eq!(renders.get(), renders_before);
    }
}
