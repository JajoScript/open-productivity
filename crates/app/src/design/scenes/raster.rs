// SPDX-License-Identifier: GPL-3.0-or-later

//! The small grid the scenes are drawn on, and a canvas to draw shapes on it. Each point of the
//! grid is one square of the picture: its value is how big the square is and its kind, which of
//! the three colors it has. No window code.

use tiny_skia::{
    BlendMode, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Rect, Stroke,
    Transform,
};

/// What a square is made of: gray ink, the orange signal or the soft blue of the background.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    Ink = 0,
    Signal = 1,
    Soft = 2,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Ink, Kind::Signal, Kind::Soft];
}

/// A color as the canvas sees it before it becomes a square: the grid reads it back by its
/// hue, so these three families are the only ones in use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb(pub u8, pub u8, pub u8);

/// Gray ink of density `d`, 0 (nothing) to 1 (full).
pub fn ink(d: f64) -> Rgb {
    let v = js_round(255. * (1. - d)).clamp(0., 255.) as u8;
    Rgb(v, v, v)
}

/// Soft blue of density `d`.
pub fn soft(d: f64) -> Rgb {
    Rgb(0, js_round(200. * d).clamp(0., 255.) as u8, 255)
}

pub const SIGNAL: Rgb = Rgb(255, 0, 0);

/// Rounds halves up, as the drawings were made with.
pub fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

pub fn clamp(x: f64) -> f64 {
    x.clamp(0., 1.)
}

pub fn clamp_to(x: f64, a: f64, b: f64) -> f64 {
    x.max(a).min(b)
}

pub fn ease(x: f64) -> f64 {
    let x = clamp(x);
    x * x * (3. - 2. * x)
}

/// A repeatable pseudo-random number between 0 and 1 for each `n`.
pub fn rnd(n: f64) -> f64 {
    let s = (n * 127.1 + 11.7).sin() * 43758.5453;
    s - s.floor()
}

pub struct Grid {
    pub w: usize,
    pub h: usize,
    /// Density of each point, 0 to 1.
    pub v: Vec<f32>,
    pub k: Vec<Kind>,
    pub dark: bool,
    /// The step of "how it works" being shown, or -1.
    pub step: i32,
    pix: Pixmap,
}

impl Grid {
    pub fn new(w: usize, h: usize) -> Self {
        let (w, h) = (w.max(1), h.max(1));
        Self {
            w,
            h,
            v: vec![0.; w * h],
            k: vec![Kind::Ink; w * h],
            dark: false,
            step: -1,
            pix: Pixmap::new(w as u32, h as u32).expect("a grid has a size"),
        }
    }

    pub fn clear(&mut self) {
        self.v.fill(0.);
        self.k.fill(Kind::Ink);
        self.step = -1;
    }

    fn index(&self, a: f64, b: f64) -> Option<usize> {
        let (a, b) = (js_round(a), js_round(b));
        (a >= 0. && b >= 0. && a < self.w as f64 && b < self.h as f64)
            .then(|| b as usize * self.w + a as usize)
    }

    pub fn put(&mut self, a: f64, b: f64, s: f64, kind: Kind) {
        if let Some(i) = self.index(a, b) {
            self.v[i] = s as f32;
            self.k[i] = kind;
        }
    }

    /// Whether the point is a solid square of the signal color.
    pub fn is_signal(&self, a: f64, b: f64) -> bool {
        self.index(a, b)
            .is_some_and(|i| self.k[i] == Kind::Signal && self.v[i] > 0.5)
    }

    /// Whether the point is a square of a color other than ink, big enough to be seen.
    pub fn is_colored(&self, a: f64, b: f64) -> bool {
        self.index(a, b)
            .is_some_and(|i| self.k[i] != Kind::Ink && self.v[i] > 0.5)
    }

    /// Draws with `draw` on a clean canvas, and what it leaves with enough ink replaces the
    /// points under it.
    pub fn layer(&mut self, draw: impl FnOnce(&mut Canvas)) {
        self.pix.fill(tiny_skia::Color::TRANSPARENT);
        draw(&mut Canvas::new(&mut self.pix));
        for (i, pixel) in self.pix.pixels().iter().enumerate() {
            if pixel.alpha() < 120 {
                continue;
            }
            let c = pixel.demultiply();
            let (r, g, b) = (c.red() as i32, c.green() as i32, c.blue() as i32);
            if r > g + 90 {
                self.v[i] = 1.;
                self.k[i] = Kind::Signal;
            } else if b > r + 50 {
                self.v[i] = g as f32 / 200.;
                self.k[i] = Kind::Soft;
            } else {
                self.v[i] = 1. - r as f32 / 255.;
                self.k[i] = Kind::Ink;
            }
        }
    }
}

/// The few operations of a 2D canvas the scenes need.
pub struct Canvas<'a> {
    pix: &'a mut Pixmap,
    ts: Transform,
    saved: Vec<Transform>,
    pub cap: LineCap,
    pub join: LineJoin,
}

impl<'a> Canvas<'a> {
    fn new(pix: &'a mut Pixmap) -> Self {
        Self {
            pix,
            ts: Transform::identity(),
            saved: Vec::new(),
            cap: LineCap::Round,
            join: LineJoin::Round,
        }
    }

    pub fn save(&mut self) {
        self.saved.push(self.ts);
    }

    pub fn restore(&mut self) {
        if let Some(ts) = self.saved.pop() {
            self.ts = ts;
        }
    }

    pub fn translate(&mut self, x: f64, y: f64) {
        self.ts = self.ts.pre_translate(x as f32, y as f32);
    }

    pub fn scale(&mut self, s: f64) {
        self.ts = self.ts.pre_scale(s as f32, s as f32);
    }

    /// Turns clockwise (the y axis goes down), in radians.
    pub fn rotate(&mut self, angle: f64) {
        let (s, c) = (angle.sin() as f32, angle.cos() as f32);
        self.ts = self.ts.pre_concat(Transform::from_row(c, s, -s, c, 0., 0.));
    }

    fn paint(color: Rgb) -> Paint<'static> {
        let mut paint = Paint::default();
        paint.set_color_rgba8(color.0, color.1, color.2, 255);
        paint.anti_alias = true;
        paint
    }

    pub fn fill(&mut self, path: &Path, color: Rgb) {
        self.pix
            .fill_path(path, &Self::paint(color), FillRule::Winding, self.ts, None);
    }

    pub fn stroke(&mut self, path: &Path, color: Rgb, width: f64) {
        let stroke = Stroke {
            width: width as f32,
            line_cap: self.cap,
            line_join: self.join,
            miter_limit: 10.,
            ..Stroke::default()
        };
        self.pix
            .stroke_path(path, &Self::paint(color), &stroke, self.ts, None);
    }

    pub fn rect(&mut self, color: Rgb, x: f64, y: f64, w: f64, h: f64) {
        if let Some(rect) = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32) {
            self.pix.fill_rect(rect, &Self::paint(color), self.ts, None);
        }
    }

    /// Clears a rectangle to nothing, whatever was under it.
    pub fn clear_rect(&mut self, x: f64, y: f64, w: f64, h: f64) {
        if let Some(rect) = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32) {
            let mut paint = Paint::default();
            paint.blend_mode = BlendMode::Clear;
            self.pix.fill_rect(rect, &paint, self.ts, None);
        }
    }

    /// A rounded line through the points: the first one, then a curve for each pair after it
    /// (control point and end).
    pub fn line(&mut self, color: Rgb, width: f64, p: &[f64]) {
        let mut b = PathBuilder::new();
        b.move_to(p[0] as f32, p[1] as f32);
        for q in p[2..].chunks_exact(4) {
            b.quad_to(q[0] as f32, q[1] as f32, q[2] as f32, q[3] as f32);
        }
        if let Some(path) = b.finish() {
            self.stroke(&path, color, width);
        }
    }

    /// Fills the shape of SVG path data.
    pub fn shape(&mut self, color: Rgb, data: &str) {
        if let Some(path) = path(data) {
            self.fill(&path, color);
        }
    }

    pub fn outline(&mut self, color: Rgb, width: f64, data: &str) {
        if let Some(path) = path(data) {
            self.stroke(&path, color, width);
        }
    }

    /// A filled ellipse, turned by `turn` radians around its centre.
    pub fn oval(&mut self, color: Rgb, a: f64, b: f64, rx: f64, ry: f64, turn: f64) {
        let Some(rect) = Rect::from_xywh(
            (a - rx) as f32,
            (b - ry) as f32,
            (rx * 2.) as f32,
            (ry * 2.) as f32,
        ) else {
            return;
        };
        let Some(path) = PathBuilder::from_oval(rect) else {
            return;
        };
        self.save();
        self.translate(a, b);
        self.rotate(turn);
        self.translate(-a, -b);
        self.fill(&path, color);
        self.restore();
    }

    /// A filled polygon through `points`.
    pub fn polygon(&mut self, color: Rgb, points: &[(f64, f64)]) {
        let mut b = PathBuilder::new();
        for (i, &(x, y)) in points.iter().enumerate() {
            if i == 0 {
                b.move_to(x as f32, y as f32);
            } else {
                b.line_to(x as f32, y as f32);
            }
        }
        b.close();
        if let Some(path) = b.finish() {
            self.fill(&path, color);
        }
    }

    /// A line through `points` that does not turn into a curve.
    pub fn polyline(&mut self, color: Rgb, width: f64, points: &[(f64, f64)]) {
        let mut b = PathBuilder::new();
        for (i, &(x, y)) in points.iter().enumerate() {
            if i == 0 {
                b.move_to(x as f32, y as f32);
            } else {
                b.line_to(x as f32, y as f32);
            }
        }
        if let Some(path) = b.finish() {
            self.stroke(&path, color, width);
        }
    }

    /// Filled circles, as one shape.
    pub fn circles(&mut self, color: Rgb, circles: &[(f64, f64, f64)]) {
        let mut b = PathBuilder::new();
        for &(x, y, r) in circles {
            b.push_circle(x as f32, y as f32, r as f32);
        }
        if let Some(path) = b.finish() {
            self.fill(&path, color);
        }
    }
}

/// SVG path data with absolute `M`, `L`, `C` and `Z` commands.
pub fn path(data: &str) -> Option<Path> {
    let mut b = PathBuilder::new();
    let mut numbers: Vec<f32> = Vec::new();
    let mut command = 'M';
    let mut chars = data.char_indices().peekable();
    let flush = |b: &mut PathBuilder, command: char, numbers: &mut Vec<f32>| {
        match (command, numbers.as_slice()) {
            ('M', [x, y]) => b.move_to(*x, *y),
            ('L', [x, y]) => b.line_to(*x, *y),
            ('C', [a, c, d, e, f, g]) => b.cubic_to(*a, *c, *d, *e, *f, *g),
            ('Z', []) => b.close(),
            _ => {}
        }
        numbers.clear();
    };
    while let Some((at, c)) = chars.next() {
        if c.is_ascii_alphabetic() {
            flush(&mut b, command, &mut numbers);
            command = c;
            if c == 'Z' {
                flush(&mut b, command, &mut numbers);
            }
        } else if c == '-' || c == '.' || c.is_ascii_digit() {
            let mut end = at + c.len_utf8();
            while let Some(&(i, d)) = chars.peek() {
                if d.is_ascii_digit() || d == '.' {
                    end = i + d.len_utf8();
                    chars.next();
                } else {
                    break;
                }
            }
            numbers.push(data[at..end].parse().ok()?);
            let needed = match command {
                'M' | 'L' => 2,
                'C' => 6,
                _ => usize::MAX,
            };
            if numbers.len() == needed {
                flush(&mut b, command, &mut numbers);
            }
        }
    }
    b.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_data_is_read_with_signs_and_decimals() {
        let p = path("M-7 3C-9 -6 -3 -12 4 -11.5L21 -4Z").expect("a path");
        let b = p.bounds();
        assert!(b.left() <= -7. && b.right() >= 21.);
    }

    #[test]
    fn a_filled_shape_lands_on_the_grid_with_its_kind() {
        let mut g = Grid::new(10, 10);
        g.layer(|c| {
            c.rect(SIGNAL, 2., 2., 3., 3.);
            c.rect(ink(0.5), 6., 6., 2., 2.);
        });
        assert!(g.is_signal(3., 3.));
        let i = 6 * 10 + 6;
        assert_eq!(g.k[i], Kind::Ink);
        assert!((g.v[i] - 0.5).abs() < 0.01);
        assert_eq!(g.v[0], 0.);
    }

    #[test]
    fn the_soft_color_keeps_its_density() {
        let mut g = Grid::new(4, 4);
        g.layer(|c| c.rect(soft(0.5), 0., 0., 4., 4.));
        assert_eq!(g.k[5], Kind::Soft);
        assert!((g.v[5] - 0.5).abs() < 0.01);
    }

    #[test]
    fn a_layer_leaves_what_was_there_where_it_draws_nothing() {
        let mut g = Grid::new(6, 6);
        g.put(1., 1., 0.7, Kind::Soft);
        g.layer(|c| c.rect(SIGNAL, 3., 3., 2., 2.));
        assert_eq!(g.k[7], Kind::Soft);
        assert!(g.is_signal(3., 3.));
    }

    #[test]
    fn rounding_halves_goes_up() {
        assert_eq!(js_round(2.5), 3.);
        assert_eq!(js_round(-0.4), 0.);
    }
}
