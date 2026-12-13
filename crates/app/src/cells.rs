// SPDX-License-Identifier: GPL-3.0-or-later

//! The squares of the cell field: which squares exist, where, how big and in which tone.
//! No window code, so everything here is plain data and testable.

/// First hour of the day axis.
const DAY_START: f32 = 6.;
/// End of the day axis.
const DAY_END: f32 = 24.;
const DAY_CELL: f32 = 12.;
const RING_CELL: f32 = 14.;
/// Smallest square, in device pixels, that may get a hole.
const MIN_HOLE_SIZE: f32 = 5.;
/// Thinnest frame a square with a hole may have, in device pixels.
const MIN_FRAME: f32 = 2.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Field {
    /// `now` is the hour of the day, 0.0 to 24.0.
    Day {
        now: f32,
    },
    Ring,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Past,
    Now,
    Next,
}

/// A square in pixels, relative to the top-left corner of the area. `x`, `y` and `size`
/// are whole numbers, so every edge lands on a device pixel at scale 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub tone: Tone,
}

/// Side of the hole in a square of `size` device pixels, or 0 when it is solid. Its parity
/// matches the square's, so the frame has the same thickness on every side.
///
/// A frame thinner than 2 pixels reads as a faint outline, lighter than the smaller solid
/// squares next to it, so those squares are solid. The hole is also kept small enough that
/// the ink never goes down as the square grows: `size² - hole² >= (size - 1)²`.
pub fn hole(size: f32) -> f32 {
    if size < MIN_HOLE_SIZE {
        return 0.;
    }
    let widest = (size - 2. * MIN_FRAME).min((2. * size - 1.).sqrt().floor());
    let mut hole = (size * 0.3).round().max(1.).min(widest);
    if (size - hole) % 2. != 0. {
        hole = if hole + 1. <= widest {
            hole + 1.
        } else {
            hole - 1.
        };
    }
    if hole >= 1. { hole } else { 0. }
}

/// A square ready to paint at a given scale factor. Every value is a whole number of device
/// pixels divided by the scale, so GPUI's own rounding leaves it untouched, and two squares
/// of the same logical size always look the same.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Snapped {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    /// Thickness of the frame when the square has a hole; 0 for a solid square.
    pub border: f32,
}

pub fn snap(cell: &Cell, scale: f32) -> Snapped {
    let scale = if scale.is_finite() && scale > 0. {
        scale
    } else {
        1.
    };
    let device = |logical: f32| (logical * scale).round();
    let size = device(cell.size).max(1.);
    let hole = hole(size);
    let border = if hole > 0. { (size - hole) / 2. } else { 0. };
    Snapped {
        x: device(cell.x) / scale,
        y: device(cell.y) / scale,
        size: size / scale,
        border: border / scale,
    }
}

/// Where `hour` falls on the day field, in pixels from the left edge of an area `width` wide:
/// the edge of the columns `cells` really draws, so a label placed there lines up with them.
pub fn day_axis_x(width: f32, hour: f32) -> f32 {
    let columns = (width / DAY_CELL).floor();
    if !(columns >= 1. && width.is_finite()) {
        return 0.;
    }
    let hour = if hour.is_finite() { hour } else { DAY_START };
    (hour.clamp(DAY_START, DAY_END) - DAY_START) / (DAY_END - DAY_START) * columns * DAY_CELL
}

/// The squares of `field` in an area of `width` × `height` pixels at time `seconds`.
/// Pure: the same arguments always give the same squares.
pub fn cells(field: Field, width: f32, height: f32, seconds: f32) -> Vec<Cell> {
    let seconds = if seconds.is_finite() { seconds } else { 0. };
    match field {
        Field::Day { now } => day(now, width, height, seconds),
        Field::Ring => ring(width, height, seconds),
    }
}

/// Columns and rows of `cell` pixels that fit, or `None` when not even one does.
fn grid(width: f32, height: f32, cell: f32) -> Option<(usize, usize)> {
    // `!(x >= cell)` also rejects NaN; an infinite area would never finish.
    if !(width >= cell && height >= cell && width.is_finite() && height.is_finite()) {
        return None;
    }
    Some(((width / cell) as usize, (height / cell) as usize))
}

/// Square of `size` centred in the cell at (`col`, `row`), moved by `(dx, dy)`.
fn square(col: usize, row: usize, cell: f32, size: f32, (dx, dy): (f32, f32), tone: Tone) -> Cell {
    let inset = ((cell - size) / 2.).floor();
    Cell {
        x: dx + col as f32 * cell + inset,
        y: dy + row as f32 * cell + inset,
        size,
        tone,
    }
}

fn day(now: f32, width: f32, height: f32, t: f32) -> Vec<Cell> {
    let Some((nx, ny)) = grid(width, height, DAY_CELL) else {
        return Vec::new();
    };
    let now = if now.is_finite() {
        now.clamp(0., DAY_END)
    } else {
        0.
    };
    // Before the axis nothing has happened yet; after it everything has.
    let current = (DAY_START..DAY_END).contains(&now).then(|| now.floor());
    let relief = |hour: f32| {
        let low = 0.1 + 0.05 * (hour * 1.3).sin();
        match current {
            Some(hour_now) => {
                // A one-hour plateau with soft sides, like the approved mock-up's activities.
                let d = ((hour - (hour_now + 0.5)).abs() - 0.5 * 0.7).max(0.) / 0.55;
                low.max(0.92 * (-d * d).exp())
            }
            None => low,
        }
    };

    let mut out = Vec::with_capacity(nx * ny / 2);
    for i in 0..nx {
        let hour = DAY_START + (DAY_END - DAY_START) * (i as f32 + 0.5) / nx as f32;
        let tone = match current {
            None if now >= DAY_END => Tone::Past,
            None => Tone::Next,
            Some(hour_now) => match hour.floor().partial_cmp(&hour_now) {
                Some(std::cmp::Ordering::Less) => Tone::Past,
                Some(std::cmp::Ordering::Equal) => Tone::Now,
                _ => Tone::Next,
            },
        };
        let amp = relief(hour);
        // Walking up from the base, a square is never bigger than the one below it, so every
        // column is one piece and only its top edge ripples.
        let mut cap = DAY_CELL - 1.;
        let first = out.len();
        for j in (0..ny).rev() {
            let (fi, fj) = (i as f32, j as f32);
            let n = 0.5
                + 0.25
                    * ((fi * 0.41 + t * 0.9).sin() * (fj * 0.53 - t * 0.6).cos()
                        + (fi * 0.17 - fj * 0.31 + t * 0.5).sin());
            let from_bottom = (ny as f32 - fj - 0.5) / ny as f32;
            let v = ((amp * (0.8 + 0.45 * n) - from_bottom) * 2.6 + 0.25 * n).clamp(0., 1.);
            let size = (v * (DAY_CELL - 1.5)).round().min(DAY_CELL - 1.);
            // Where there is no relief a dot remains, so the axis stays readable.
            let size = if size < 2. { 1. } else { size }.min(cap);
            cap = size;
            out.push(square(i, j, DAY_CELL, size, (0., 0.), tone));
        }
        out[first..].reverse();
    }
    out
}

fn ring(width: f32, height: f32, t: f32) -> Vec<Cell> {
    let Some((nx, ny)) = grid(width, height, RING_CELL) else {
        return Vec::new();
    };
    // Centre the grid in the area; the ring is centred in the grid.
    let offset = (
        ((width - nx as f32 * RING_CELL) / 2.).floor(),
        ((height - ny as f32 * RING_CELL) / 2.).floor(),
    );
    let radius = width.min(height) * 0.47;
    let (sin, cos) = (t * 0.5).sin_cos();

    let mut out = Vec::new();
    for i in 0..nx {
        for j in 0..ny {
            let x = (i as f32 + 0.5 - nx as f32 / 2.) * RING_CELL / radius;
            let y = (j as f32 + 0.5 - ny as f32 / 2.) * RING_CELL / radius;
            let r = x.hypot(y);
            let q = (r - 0.66) / 0.33;
            // Also rejects the empty centre, where `r` is 0.
            if q.abs() >= 1. {
                continue;
            }
            // Light from a point that orbits the ring, over the curved surface of a torus.
            let z = (1. - q * q).sqrt();
            let light = (x / r * q) * cos * 0.85 + (y / r * q) * sin * 0.85 + z * 0.42;
            let v = (0.98 - 0.95 * light.max(0.)
                + 0.06 * (i as f32 * 0.7 + j as f32 * 0.9 + t).sin())
            .min(1.);
            let size = (v.max(0.) * (RING_CELL - 1.5)).round().min(RING_CELL - 1.);
            if size < 2. {
                continue;
            }
            out.push(square(i, j, RING_CELL, size, offset, Tone::Next));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: f32 = 696.;
    const H: f32 = 215.;

    fn day_at(now: f32) -> Vec<Cell> {
        cells(Field::Day { now }, W, H, 2.)
    }

    #[test]
    fn the_day_axis_follows_the_columns_that_are_drawn() {
        // 696 px is 58 columns, which fill it exactly.
        assert_eq!(day_axis_x(696., 6.), 0.);
        assert_eq!(day_axis_x(696., 24.), 696.);
        assert!((day_axis_x(696., 15.) - 348.).abs() < 1e-3);
        // 700 px is still 58 columns: the leftover 4 px stay empty on the right.
        assert_eq!(day_axis_x(700., 24.), 696.);
        // The axis hour of a column's middle is inside that column.
        let nx = 58.;
        let hour = 6. + 18. * (10. + 0.5) / nx;
        let x = day_axis_x(696., hour);
        assert!((120.0..132.0).contains(&x), "{x}");
        // Nothing to line up with.
        assert_eq!(day_axis_x(5., 12.), 0.);
        assert_eq!(day_axis_x(f32::NAN, 12.), 0.);
        assert_eq!(day_axis_x(696., f32::NAN), 0.);
        assert_eq!(day_axis_x(696., 3.), 0.);
    }

    fn tones(cells: &[Cell]) -> (bool, bool, bool) {
        let has = |tone| cells.iter().any(|c| c.tone == tone);
        (has(Tone::Past), has(Tone::Now), has(Tone::Next))
    }

    #[test]
    fn day_before_the_axis_is_all_next() {
        assert_eq!(tones(&day_at(0.)), (false, false, true));
        assert_eq!(tones(&day_at(5.)), (false, false, true));
        assert_eq!(tones(&day_at(5.999)), (false, false, true));
    }

    #[test]
    fn day_at_six_starts_with_the_first_hour() {
        let cells = day_at(6.);
        assert_eq!(tones(&cells), (false, true, true));
        let first = cells.iter().map(|c| c.x).fold(f32::MAX, f32::min);
        assert!(
            cells
                .iter()
                .filter(|c| c.x == first)
                .all(|c| c.tone == Tone::Now)
        );
    }

    #[test]
    fn day_midday_has_the_three_tones_in_order() {
        let cells = day_at(11.5);
        assert_eq!(tones(&cells), (true, true, true));
        let edge = |tone, pick: fn(f32, f32) -> f32, init| {
            cells
                .iter()
                .filter(|c| c.tone == tone)
                .map(|c| c.x)
                .fold(init, pick)
        };
        let past_end = edge(Tone::Past, f32::max, f32::MIN);
        let now_start = edge(Tone::Now, f32::min, f32::MAX);
        let now_end = edge(Tone::Now, f32::max, f32::MIN);
        let next_start = edge(Tone::Next, f32::min, f32::MAX);
        assert!(past_end < now_start && now_end < next_start);
    }

    #[test]
    fn day_current_column_is_one_hour_wide_and_tall() {
        let cells = day_at(11.5);
        let columns = |tone| {
            let mut xs: Vec<i32> = cells
                .iter()
                .filter(|c| c.tone == tone)
                .map(|c| (c.x / DAY_CELL).floor() as i32)
                .collect();
            xs.dedup();
            xs.sort_unstable();
            xs.dedup();
            xs.len()
        };
        // 58 columns over 18 hours: a little over three per hour.
        assert!((3..=4).contains(&columns(Tone::Now)));
        let mean = |tone| {
            let sizes: Vec<f32> = cells
                .iter()
                .filter(|c| c.tone == tone)
                .map(|c| c.size)
                .collect();
            sizes.iter().sum::<f32>() / sizes.len() as f32
        };
        // Past is low relief; the current hour towers over it.
        assert!(mean(Tone::Now) > 2. * mean(Tone::Past));
        let tallest = cells
            .iter()
            .filter(|c| c.tone == Tone::Now)
            .map(|c| c.size)
            .fold(0., f32::max);
        assert!(tallest >= 9.);
    }

    #[test]
    fn day_last_minute_is_the_last_hour_and_midnight_is_all_past() {
        let late = day_at(23. + 59. / 60.);
        assert_eq!(tones(&late), (true, true, false));
        assert_eq!(tones(&day_at(24.)), (true, false, false));
    }

    #[test]
    fn day_ignores_a_now_outside_the_day() {
        assert_eq!(day_at(30.), day_at(24.));
        assert_eq!(day_at(-3.), day_at(0.));
        assert_eq!(day_at(f32::NAN), day_at(0.));
    }

    #[test]
    fn day_leaves_a_dot_where_there_is_no_relief() {
        let cells = day_at(11.5);
        assert!(cells.iter().any(|c| c.size == 1.));
        assert!(cells.iter().all(|c| c.size >= 1.));
        // One square per cell.
        assert_eq!(cells.len(), 58 * 17);
    }

    #[test]
    fn ring_has_an_empty_centre_and_is_all_next() {
        let cells = cells(Field::Ring, 560., 560., 2.);
        assert!(!cells.is_empty());
        assert!(cells.iter().all(|c| c.tone == Tone::Next));
        let centre = 280.;
        assert!(
            cells
                .iter()
                .all(|c| (c.x + c.size / 2. - centre).hypot(c.y + c.size / 2. - centre) > 60.)
        );
    }

    #[test]
    fn ring_is_centred_in_a_wide_area() {
        let cells = cells(Field::Ring, 900., 500., 2.);
        let left = cells.iter().map(|c| c.x).fold(f32::MAX, f32::min);
        let right = cells.iter().map(|c| c.x + c.size).fold(f32::MIN, f32::max);
        assert!((left + right - 900.).abs() <= 2. * RING_CELL);
    }

    #[test]
    fn squares_stay_inside_the_area_and_their_cell() {
        for (field, cell) in [
            (Field::Day { now: 10.5 }, DAY_CELL),
            (Field::Ring, RING_CELL),
        ] {
            for (w, h) in [(696., 215.), (561., 333.7), (30., 30.), (13., 700.)] {
                for t in [0., 1.3, 40.] {
                    for c in cells(field, w, h, t) {
                        assert!(c.size >= 1. && c.size < cell, "{c:?}");
                        assert!(c.x >= 0. && c.y >= 0., "{c:?}");
                        assert!(c.x + c.size <= w && c.y + c.size <= h, "{c:?}");
                        assert_eq!((c.x, c.y, c.size), (c.x.round(), c.y.round(), c.size));
                    }
                }
            }
        }
    }

    #[test]
    fn tiny_or_odd_areas_give_nothing_and_do_not_fail() {
        for field in [Field::Day { now: 9. }, Field::Ring] {
            for (w, h) in [
                (0., 0.),
                (-5., 100.),
                (100., -5.),
                (1., 1.),
                (11.9, 400.),
                (400., 11.9),
                (f32::NAN, 100.),
                (100., f32::NAN),
                (f32::INFINITY, f32::INFINITY),
            ] {
                assert!(cells(field, w, h, 1.).is_empty(), "{field:?} {w}x{h}");
            }
            // Non-finite time behaves like zero.
            assert_eq!(
                cells(field, 100., 100., f32::NAN),
                cells(field, 100., 100., 0.)
            );
        }
    }

    #[test]
    fn the_result_changes_with_time_and_repeats_for_the_same_time() {
        for field in [Field::Day { now: 9. }, Field::Ring] {
            let a = cells(field, 600., 300., 1.);
            assert_eq!(a, cells(field, 600., 300., 1.));
            assert_ne!(a, cells(field, 600., 300., 4.));
        }
    }

    #[test]
    fn day_columns_never_grow_going_up() {
        for height in [215., 760.] {
            for t in [0., 0.7, 2., 9.1, 33.] {
                for now in [0., 7.2, 11.5, 23.5, 24.] {
                    let cells = cells(Field::Day { now }, W, height, t);
                    for pair in cells.windows(2) {
                        // Cells come column by column, top to bottom.
                        if pair[0].x == pair[1].x
                            || (pair[0].x / DAY_CELL).floor() == (pair[1].x / DAY_CELL).floor()
                        {
                            assert!(pair[0].size <= pair[1].size, "{pair:?} at t={t} h={height}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn snapped_squares_sit_on_device_pixels_and_look_alike() {
        for scale in [1., 1.25, 1.5, 2.] {
            let mut seen: std::collections::HashMap<u32, (f32, f32)> = Default::default();
            for c in cells(Field::Day { now: 11.5 }, W, 760., 2.)
                .into_iter()
                .chain(cells(Field::Ring, 518., 518., 2.))
            {
                let s = snap(&c, scale);
                let whole = |v: f32| ((v * scale).round() - v * scale).abs() < 1e-3;
                assert!(
                    whole(s.x) && whole(s.y) && whole(s.size) && whole(s.border),
                    "{s:?} @{scale}"
                );
                if s.border > 0. {
                    assert!(
                        s.size - 2. * s.border >= 1. / scale - 1e-4,
                        "{s:?} @{scale}"
                    );
                }
                // The same logical size always gives the same size and frame.
                let look = (s.size, s.border);
                assert_eq!(
                    *seen.entry(c.size as u32).or_insert(look),
                    look,
                    "{c:?} @{scale}"
                );
            }
        }
    }

    #[test]
    fn snap_at_scale_one_keeps_the_logical_frame() {
        let c = Cell {
            x: 3.,
            y: 4.,
            size: 10.,
            tone: Tone::Next,
        };
        assert_eq!(
            snap(&c, 1.),
            Snapped {
                x: 3.,
                y: 4.,
                size: 10.,
                border: 3.
            }
        );
        let dot = Cell { size: 1., ..c };
        assert_eq!(snap(&dot, 1.).border, 0.);
        // Nonsense scales fall back to 1.
        assert_eq!(snap(&c, 0.), snap(&c, 1.));
        assert_eq!(snap(&c, f32::NAN), snap(&c, 1.));
    }

    #[test]
    fn holes_start_at_five_pixels_and_leave_a_frame_of_two() {
        for size in 1..=4 {
            assert_eq!(hole(size as f32), 0.);
        }
        for size in 5..=64 {
            let size = size as f32;
            let hole = hole(size);
            if hole > 0. {
                assert!(
                    hole <= size - 4.,
                    "{size} -> {hole}: the frame is under 2 px"
                );
                assert_eq!((size - hole) % 2., 0., "{size} -> {hole}");
            }
        }
        assert_eq!(hole(5.), 1.);
        assert_eq!(hole(10.), 4.);
        assert_eq!(hole(12.), 4.);
    }

    fn painted(s: &Snapped, scale: f32) -> f32 {
        let (size, border) = (s.size * scale, s.border * scale);
        let inner = if border > 0. { size - 2. * border } else { 0. };
        size * size - inner * inner
    }

    #[test]
    fn ink_never_goes_down_as_the_square_grows() {
        for scale in [1., 1.25, 1.5, 2.] {
            let mut last = 0.;
            for size in 1..=16 {
                let c = Cell {
                    x: 0.,
                    y: 0.,
                    size: size as f32,
                    tone: Tone::Next,
                };
                let s = snap(&c, scale);
                let ink = painted(&s, scale);
                assert!(
                    ink >= last - 1e-3,
                    "size {size} @{scale}: {ink} after {last} ({s:?})"
                );
                last = ink;
            }
        }
        // And for every size in device pixels, which is what the rule is made of.
        let mut last = 0.;
        for size in 1..=200 {
            let size = size as f32;
            let ink = size * size - hole(size).powi(2);
            assert!(ink >= last, "{size}: {ink} after {last}");
            last = ink;
        }
    }

    #[test]
    fn a_frame_is_never_thinner_than_two_device_pixels() {
        for scale in [1., 1.25, 1.5, 2.] {
            for size in 1..=16 {
                let c = Cell {
                    x: 0.,
                    y: 0.,
                    size: size as f32,
                    tone: Tone::Next,
                };
                let s = snap(&c, scale);
                if s.border > 0. {
                    assert!(s.border * scale >= 2. - 1e-3, "{size} @{scale}: {s:?}");
                }
            }
        }
    }
}
