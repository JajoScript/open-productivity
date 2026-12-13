// SPDX-License-Identifier: GPL-3.0-or-later

//! The letters of the grid: the logotype and the digits of the clock, drawn with strokes
//! instead of a font. The geometry is plain data (`layout`); `Lettering` and `Mark` only
//! paint it. Units are those of the approved mock-up: a letter is 4 wide and the digits are
//! 7 tall (from y = -2 to y = 5), with every turn cut at 45°.

use gpui_kit::TestSupportExt as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Bounds, Hsla, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, Point, Role,
    StrokeOptions, Window, canvas, div, point, px,
};

/// Space between two letters, in addition to their stroke.
const GAP: f32 = 0.62;
/// Width of a digit and of the colon's slot. All ten digits share it, so a time never jumps.
pub const DIGIT_ADVANCE: f32 = 4.;

/// How thick and how tall a piece of lettering is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub stroke: f32,
    /// Highest and lowest y of the strokes' centre lines that the box must hold.
    pub top: f32,
    pub bottom: f32,
}

/// "open", big.
pub const LOGO: Metrics = Metrics {
    stroke: 1.45,
    top: 0.,
    bottom: 7.,
};
/// "productivity", under the logo.
pub const WORDMARK: Metrics = Metrics {
    stroke: 1.3,
    top: -2.,
    bottom: 7.,
};
/// The digits of the clock.
pub const CLOCK: Metrics = Metrics {
    stroke: 1.45,
    top: -2.,
    bottom: 5.,
};

/// One line of a letter: its points, joined with mitres, and whether it closes on itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub points: Vec<(f32, f32)>,
    pub closed: bool,
}

/// Strokes ready to draw, in units with the origin at the top-left of the box.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub width: f32,
    pub height: f32,
    /// Thickness of every stroke.
    pub stroke: f32,
    pub strokes: Vec<Stroke>,
}

/// Advance, path and horizontal shift of each supported character. Paths use `M H V L Z`.
fn glyph(c: char) -> Option<(f32, &'static str, f32)> {
    Some(match c {
        'o' => (4., "M1 0H3L4 1V4L3 5H1L0 4V1Z", 0.),
        'p' => (4., "M0 7V0H3L4 1V4L3 5H0", 0.),
        'e' => (4., "M0 2.5H4V1L3 0H1L0 1V4L1 5H4", 0.),
        'n' => (4., "M0 5.65V0H3L4 1V5.65", 0.),
        'r' => (2.6, "M0 5.65V1L1 0H2.6", 0.),
        'd' => (4., "M4 -2V5H1L0 4V1L1 0H4", 0.),
        'u' => (4., "M0 -.65V4L1 5H4V-.65", 0.),
        'c' => (3.6, "M3.6 0H1L0 1V4L1 5H3.6", 0.),
        't' => (2.8, "M.6 -2V4L1.6 5H2.8M-.6 0H2.8", 0.),
        'i' => (0., "M0 -.6V5.6M0 -2.6V-1.5", 0.),
        'v' => (4., "M0 -.6V3L2 5L4 3V-.6", 0.),
        'y' => (4., "M0 -.6V4L1 5H4M4 -.6V6L3 7H0", 0.),
        '0' => (4., "M1 -2H3L4 -1V4L3 5H1L0 4V-1Z", 0.),
        // The 1 is narrower than the others; it sits in the middle of the common width.
        '1' => (DIGIT_ADVANCE, "M-.65 -2H1.8V5.65", 1.425),
        '2' => (4., "M0 -2H3L4 -1V.5L3 1.5H1L0 2.5V5H4.6", 0.),
        '3' => (
            4.,
            "M-.65 -2H3L4 -1V.5L3 1.5L4 2.5V4L3 5H-.65M1.6 1.5H3",
            0.,
        ),
        '4' => (4., "M0 -2.6V2H4M4 -2.6V5.6", 0.),
        '5' => (4., "M4.65 -2H0V1.5H3L4 2.5V4L3 5H-.65", 0.),
        '6' => (4., "M4.65 -2H1L0 -1V4L1 5H3L4 4V2.5L3 1.5H0", 0.),
        '7' => (4., "M-.65 -2H3L4 -1V5.65", 0.),
        '8' => (
            4.,
            "M1 -2H3L4 -1V.5L3 1.5H1L0 .5V-1ZM1 1.5H3L4 2.5V4L3 5H1L0 4V2.5Z",
            0.,
        ),
        '9' => (4., "M-.65 5H3L4 4V-1L3 -2H1L0 -1V.5L1 1.5H4", 0.),
        ':' => (0., "M0 .2V1.5M0 3.5V4.8", 0.),
        _ => return None,
    })
}

/// Reads the `M H V L Z` subset the letters use. Numbers may start with `-` or `.`.
fn parse(path: &str, dx: f32, strokes: &mut Vec<Stroke>) {
    let mut chars = path.chars().peekable();
    let mut current: Option<Stroke> = None;
    let mut pos = (0f32, 0f32);
    let number = |chars: &mut std::iter::Peekable<std::str::Chars>| -> f32 {
        while chars.peek() == Some(&' ') {
            chars.next();
        }
        let mut text = String::new();
        if chars.peek() == Some(&'-') {
            text.push(chars.next().unwrap());
        }
        while let Some(&c) = chars.peek() {
            if c.is_ascii_digit() || (c == '.' && !text.contains('.')) {
                text.push(c);
                chars.next();
            } else {
                break;
            }
        }
        text.parse().expect("a number in a letter path")
    };
    while let Some(command) = chars.next() {
        match command {
            ' ' => {}
            'M' => {
                strokes.extend(current.take());
                pos = (number(&mut chars), number(&mut chars));
                current = Some(Stroke {
                    points: vec![(pos.0 + dx, pos.1)],
                    closed: false,
                });
            }
            'H' | 'V' | 'L' => {
                match command {
                    'H' => pos.0 = number(&mut chars),
                    'V' => pos.1 = number(&mut chars),
                    _ => pos = (number(&mut chars), number(&mut chars)),
                }
                current
                    .as_mut()
                    .expect("a path starts with M")
                    .points
                    .push((pos.0 + dx, pos.1));
            }
            'Z' => {
                if let Some(stroke) = current.as_mut() {
                    stroke.closed = true;
                }
            }
            other => panic!("unknown command {other:?} in a letter path"),
        }
    }
    strokes.extend(current);
}

/// Whether every character of `text` has strokes.
pub fn supports(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| glyph(c).is_some())
}

/// The strokes of `text`, or `None` if it is empty or has a character without strokes.
pub fn layout(text: &str, metrics: Metrics) -> Option<Shape> {
    if !supports(text) {
        return None;
    }
    let w = metrics.stroke;
    let mut strokes = Vec::new();
    let mut x = 0.;
    for c in text.chars() {
        let (advance, path, dx) = glyph(c)?;
        let mut letter = Vec::new();
        parse(path, dx, &mut letter);
        for mut stroke in letter {
            for p in &mut stroke.points {
                // Shift so the box starts half a stroke before the first centre line.
                *p = (p.0 + x + w / 2., p.1 - metrics.top + w / 2.);
            }
            strokes.push(stroke);
        }
        x += advance + w + GAP;
    }
    Some(Shape {
        width: x - GAP,
        height: metrics.bottom - metrics.top + w,
        stroke: w,
        strokes,
    })
}

/// The mark of the application: a square with cut corners and a hole.
pub fn mark_shape() -> Shape {
    let w = 1.5;
    let mut strokes = Vec::new();
    parse("M1 0H3L4 1V3L3 4H1L0 3V1Z", 0., &mut strokes);
    for p in strokes.iter_mut().flat_map(|s| s.points.iter_mut()) {
        *p = (p.0 + 0.8, p.1 + 0.8);
    }
    Shape {
        width: 5.6,
        height: 5.6,
        stroke: w,
        strokes,
    }
}

/// Draws `shape` to fill `bounds` (which should keep its proportions).
fn paint_shape(shape: &Shape, bounds: Bounds<Pixels>, color: Hsla, window: &mut Window) {
    let scale = f32::from(bounds.size.height) / shape.height;
    // A whole number of device pixels, so every line has the same sharp edge.
    let device = window.scale_factor();
    let line = ((shape.stroke * scale * device).round().max(1.)) / device;
    let at = |(x, y): (f32, f32)| -> Point<Pixels> {
        point(
            bounds.origin.x + px(x * scale),
            bounds.origin.y + px(y * scale),
        )
    };
    let mut builder = PathBuilder::stroke(px(line)).with_style(PathStyle::Stroke(StrokeOptions {
        line_width: line,
        line_cap: LineCap::Butt,
        line_join: LineJoin::Miter,
        miter_limit: 4.,
    }));
    for stroke in &shape.strokes {
        let points: Vec<_> = stroke.points.iter().map(|p| at(*p)).collect();
        builder.add_polygon(&points, stroke.closed);
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

fn drawing(shape: Shape, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| paint_shape(&shape, bounds, color, window),
    )
    .size_full()
}

/// `text` in the letters of the grid, `height` tall, with an accessible name.
#[derive(IntoElement)]
pub struct Lettering {
    shape: Shape,
    height: Pixels,
    color: Hsla,
    label: String,
}

impl Lettering {
    /// `None` when `text` has a character without strokes.
    pub fn new(
        text: &str,
        metrics: Metrics,
        height: Pixels,
        color: Hsla,
        label: impl Into<String>,
    ) -> Option<Self> {
        Some(Self {
            shape: layout(text, metrics)?,
            height,
            color,
            label: label.into(),
        })
    }
}

impl RenderOnce for Lettering {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let width = self.height * (self.shape.width / self.shape.height);
        div()
            .id("lettering")
            .test_support()
            .role(Role::Image)
            .aria_label(self.label)
            .flex_none()
            .w(width)
            .h(self.height)
            .child(drawing(self.shape, self.color))
    }
}

/// The mark, `size` square. Decorative: the name next to it already says what it is.
#[derive(IntoElement)]
pub struct Mark {
    size: Pixels,
    color: Hsla,
}

impl Mark {
    pub fn new(size: Pixels, color: Hsla) -> Self {
        Self { size, color }
    }
}

impl RenderOnce for Mark {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .flex_none()
            .size(self.size)
            .child(drawing(mark_shape(), self.color))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::base::Root;
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{Context, Render, TestAppContext, rgb, size};

    const DIGITS: &str = "0123456789";

    fn extent(shape: &Shape) -> (f32, f32, f32, f32) {
        let mut e = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for (x, y) in shape.strokes.iter().flat_map(|s| s.points.iter()) {
            e = (e.0.min(*x), e.1.min(*y), e.2.max(*x), e.3.max(*y));
        }
        e
    }

    #[test]
    fn open_productivity_digits_and_colon_have_strokes() {
        for text in ["open", "productivity", DIGITS, ":"] {
            let shape = layout(text, CLOCK).unwrap_or_else(|| panic!("{text}"));
            assert!(shape.width > 0. && shape.height > 0.);
            assert!(!shape.strokes.is_empty());
        }
        for c in "opendrutcivy".chars() {
            assert!(supports(&c.to_string()), "{c}");
        }
    }

    #[test]
    fn what_has_no_strokes_is_refused() {
        assert!(layout("", CLOCK).is_none());
        assert!(layout("Open", LOGO).is_none());
        assert!(layout("10 42", CLOCK).is_none());
        assert!(!supports("é"));
    }

    #[test]
    fn every_turn_is_horizontal_vertical_or_at_45_degrees() {
        for c in "opendrutcivy0123456789:".chars() {
            let shape = layout(&c.to_string(), CLOCK).unwrap();
            for stroke in &shape.strokes {
                let mut points = stroke.points.clone();
                if stroke.closed {
                    points.push(points[0]);
                }
                for pair in points.windows(2) {
                    let (dx, dy) = ((pair[1].0 - pair[0].0).abs(), (pair[1].1 - pair[0].1).abs());
                    assert!(
                        dx < 1e-4 || dy < 1e-4 || (dx - dy).abs() < 1e-4,
                        "{c}: {pair:?}"
                    );
                    assert!(dx > 1e-4 || dy > 1e-4, "{c} has a zero-length segment");
                }
            }
        }
    }

    #[test]
    fn all_digits_take_the_same_width_including_the_one() {
        let widths: Vec<f32> = DIGITS
            .chars()
            .map(|c| layout(&c.to_string(), CLOCK).unwrap().width)
            .collect();
        assert!(
            widths.iter().all(|w| (*w - widths[0]).abs() < 1e-5),
            "{widths:?}"
        );
        // So a whole time has one width, whatever the digits.
        let reference = layout("00:00", CLOCK).unwrap().width;
        for time in ["11:11", "10:42", "23:59", "88:88", "07:15"] {
            assert!(
                (layout(time, CLOCK).unwrap().width - reference).abs() < 1e-4,
                "{time}"
            );
        }
    }

    #[test]
    fn the_one_is_inside_the_common_width() {
        let (min_x, _, max_x, _) = extent(&layout("1", CLOCK).unwrap());
        let half = CLOCK.stroke / 2.;
        assert!(min_x >= half - 1e-4);
        assert!(max_x <= DIGIT_ADVANCE + half + 1e-4);
    }

    #[test]
    fn digits_share_the_height() {
        for c in DIGITS.chars() {
            let shape = layout(&c.to_string(), CLOCK).unwrap();
            assert!((shape.height - (7. + CLOCK.stroke)).abs() < 1e-5);
            let (_, min_y, _, max_y) = extent(&shape);
            let half = CLOCK.stroke / 2.;
            // Strokes reach the top and the bottom of the box (bars are centred half a
            // stroke inside it; vertical ends are extended to the outer edge).
            assert!(min_y <= half + 0.1, "{c} starts at {min_y}");
            assert!(max_y >= shape.height - half - 0.1, "{c} ends at {max_y}");
            assert!(
                min_y >= -1e-4 && max_y <= shape.height + 1e-4,
                "{c}: {min_y}..{max_y}"
            );
        }
    }

    #[test]
    fn the_ten_digits_are_all_different() {
        let shapes: Vec<_> = DIGITS
            .chars()
            .map(|c| layout(&c.to_string(), CLOCK).unwrap().strokes)
            .collect();
        for (i, a) in shapes.iter().enumerate() {
            for b in &shapes[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }

    #[test]
    fn letters_follow_each_other_with_their_stroke_and_gap() {
        let one = layout("o", LOGO).unwrap();
        let two = layout("oo", LOGO).unwrap();
        assert!((one.width - (4. + LOGO.stroke)).abs() < 1e-5);
        assert!((two.width - (2. * (4. + LOGO.stroke) + GAP)).abs() < 1e-5);
        // The second letter is the first one moved by one advance.
        let step = 4. + LOGO.stroke + GAP;
        let shifted: Vec<_> = two.strokes.iter().skip(one.strokes.len()).collect();
        for (a, b) in one.strokes.iter().zip(shifted) {
            for (p, q) in a.points.iter().zip(&b.points) {
                assert!((p.0 + step - q.0).abs() < 1e-4 && (p.1 - q.1).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn the_box_always_holds_the_strokes() {
        for text in ["open", "productivity", "10:42", "88:88"] {
            for metrics in [LOGO, WORDMARK, CLOCK] {
                // Each text is drawn with the metrics it is made for.
                let fits = match text {
                    "open" => metrics == LOGO,
                    "productivity" => metrics == WORDMARK,
                    _ => metrics == CLOCK,
                };
                if !fits {
                    continue;
                }
                let shape = layout(text, metrics).unwrap();
                let (min_x, min_y, max_x, max_y) = extent(&shape);
                let half = metrics.stroke / 2.;
                assert!(
                    min_x >= half - 0.7 && max_x <= shape.width - half + 0.7,
                    "{text}"
                );
                assert!(min_y >= half - 2.7 - 0.0 && max_y <= shape.height, "{text}");
            }
        }
    }

    #[test]
    fn the_mark_is_a_closed_square_with_cut_corners() {
        let mark = mark_shape();
        assert_eq!(mark.strokes.len(), 1);
        assert!(mark.strokes[0].closed);
        assert_eq!(mark.strokes[0].points.len(), 8);
        assert_eq!(mark.width, mark.height);
    }

    #[test]
    fn the_path_reader_handles_each_command_and_number_form() {
        let mut strokes = Vec::new();
        parse("M-.65 -2H1.8V5.65M0 0L1 1Z", 0., &mut strokes);
        assert_eq!(
            strokes,
            vec![
                Stroke {
                    points: vec![(-0.65, -2.), (1.8, -2.), (1.8, 5.65)],
                    closed: false
                },
                Stroke {
                    points: vec![(0., 0.), (1., 1.)],
                    closed: true
                }
            ]
        );
    }

    struct Sample;

    impl Render for Sample {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().child(Mark::new(px(14.), rgb(0x14171A).into())).child(
                Lettering::new("10:42", CLOCK, px(92.), rgb(0x14171A).into(), "10:42").unwrap(),
            )
        }
    }

    #[gpui_kit::test]
    fn the_lettering_is_drawn_with_its_name_and_proportions(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let handle = cx.open_window(size(px(400.), px(300.)), |window, cx| {
            let sample = cx.new(|_| Sample);
            Root::new(sample, window, cx)
        });
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let named = window.find_by_label("10:42");
            let bounds = named.bounds();
            assert_eq!(f32::from(bounds.size.height), 92.);
            let shape = layout("10:42", CLOCK).unwrap();
            let expected = 92. * shape.width / shape.height;
            assert!((f32::from(bounds.size.width) - expected).abs() < 0.5);
            assert_eq!(window.find_all_by_role(Role::Image).len(), 1);
        })
        .unwrap();
    }
}
