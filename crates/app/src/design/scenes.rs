// SPDX-License-Identifier: GPL-3.0-or-later

//! The four illustrations of an empty list, drawn with squares: how the module works, the sunset
//! after the day's work, the summit of a group that is up to date and Python asleep. A scene is
//! shapes on a small grid and, for each point, the size of its square and its color. Plain data,
//! no window code, and nothing here knows about tasks.

mod dog;
mod raster;

use std::f64::consts::TAU;

use dog::{Options, Pose, place};
use raster::{Canvas, SIGNAL, clamp, clamp_to, ease, ink, rnd, soft};
pub use raster::{Grid, Kind, Rgb};

/// The most fireworks of a celebration: one for each task completed, up to this many.
pub const MAX_FIREWORKS: usize = 6;

/// Seconds a celebration takes before the scene is calm.
pub fn celebration_seconds(fireworks: usize) -> f64 {
    END_BASE + fireworks as f64 * 0.5 + 2.2 + 0.6
}

/// A time well after any celebration, for the scene in calm.
pub const CALM: f64 = 60.;

const END_BASE: f64 = 0.15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    /// Write it, sort it, complete it.
    How,
    /// Today is done: Python watches the sunset.
    Sunset,
    /// A group is done: Python on the summit by the flag.
    Summit,
    /// Nothing for today: Python asleep.
    Nap,
}

impl Scene {
    /// What the picture says to a screen reader.
    pub const fn describes(self) -> (&'static str, &'static str) {
        match self {
            Self::How => (
                "Una tarea se anota, encuentra su día y se completa",
                "A task is written down, finds its day and is completed",
            ),
            Self::Sunset => (
                "Python mira la puesta de sol desde un muelle",
                "Python watches the sunset from a pier",
            ),
            Self::Summit => (
                "Python en la cumbre, junto a una bandera",
                "Python on the summit, next to a flag",
            ),
            Self::Nap => ("Python duerme", "Python sleeps"),
        }
    }
}

/// Draws `scene` on `g` at second `t`. `still` is the last picture, for "Motion: Stopped".
/// `fireworks` is how many go up (0 to [`MAX_FIREWORKS`]).
pub fn draw(g: &mut Grid, scene: Scene, t: f64, still: bool, fireworks: usize) {
    g.clear();
    let n = fireworks.min(MAX_FIREWORKS);
    match scene {
        Scene::How => how(g, t, still),
        Scene::Sunset => sunset(g, t, still, n),
        Scene::Summit => summit(g, t, still, n),
        Scene::Nap => nap(g, t, still),
    }
}

/// Each completed task goes up, bursts and falls.
fn fireworks(g: &mut Grid, t: f64, n: usize, floor: f64, at: &[f64]) {
    let q = g.h as f64 / 92.;
    let (w, h) = (g.w as f64, g.h as f64);
    for i in 0..n {
        let fi = i as f64;
        let t0 = 0.15 + fi * 0.5;
        let x0 = w * at[i % at.len()];
        let top = h * (0.12 + 0.16 * rnd(fi));
        let up = 0.6;
        if t < t0 {
            continue;
        }
        if t < t0 + up {
            let p = ease((t - t0) / up);
            let y = floor + (top - floor) * p;
            for j in 0..9 {
                let j = j as f64;
                g.put(x0 + j.sin() * 0.4, y + j, 1. - j * 0.1, Kind::Signal);
            }
            continue;
        }
        let s = t - t0 - up;
        if s > 2.6 {
            continue;
        }
        for r in 0..3 {
            for j in 0..30 {
                let (fr, fj) = (r as f64, j as f64);
                let a = fj / 30. * TAU + fr * 0.1;
                let sp = [31., 21., 11.][r] * q * (0.9 + 0.2 * rnd(fj + fr * 40. + fi * 99.));
                for b in 0..5 {
                    let u = s - b as f64 * 0.05;
                    if u < 0. {
                        continue;
                    }
                    let d = 1. - (-2.5 * u).exp();
                    let x = x0 + a.cos() * sp * d;
                    let y = top + a.sin() * sp * d + 5. * q * u * u;
                    let v = clamp(1.15 - s * 0.46 - b as f64 * 0.17);
                    if y < floor
                        && v > 0.12
                        && (s < 1.3 || rnd(fj * 7. + fr + (t * 12.).floor()) > 0.3)
                    {
                        let kind = if r == 1 && !g.is_colored(x, y) {
                            Kind::Signal
                        } else {
                            Kind::Ink
                        };
                        g.put(x, y, v, kind);
                    }
                }
            }
        }
    }
}

fn end(n: usize) -> f64 {
    END_BASE + n as f64 * 0.5 + 2.2
}

fn sunset(g: &mut Grid, t: f64, still: bool, n: usize) {
    let (w, h) = (g.w as f64, g.h as f64);
    let q = h / 92.;
    let hz = (h * 0.68).round();
    let cx = w * 0.64;
    let radius = h * 0.35;
    let end = end(n);
    let calm = if still {
        1.
    } else {
        ease((t - end * 0.4) / 4.)
    };
    let cy = hz - radius * (0.42 + 0.5 * (1. - calm));
    for y in 0..hz as usize {
        for x in 0..g.w {
            let (fx, fy) = (x as f64, y as f64);
            let d = (fx - cx).hypot(fy - cy);
            if d < radius {
                let u = (fy - cy) / radius;
                let slit = u > 0.05 && (fy - cy.round()) % 6. < 1. + u * 1.6;
                if !slit {
                    g.put(fx, fy, 1., Kind::Signal);
                }
            } else {
                let a = clamp(1. - (d - radius) / (h * 1.05))
                    * (0.2 + 0.22 * ((d * 0.33 / q - t * 0.8).sin() * 0.5 + 0.5));
                if a > 0.08 {
                    g.put(fx, fy, a, Kind::Soft);
                }
            }
        }
    }
    g.layer(|c| {
        for (a, b, l, v) in [
            (0.12, 0.2, 34., 1.1),
            (0.46, 0.1, 24., 0.7),
            (0.9, 0.3, 30., 0.9),
            (0.8, 0.13, 18., 0.6),
        ] {
            let x = ((a * w + if still { 0. } else { t * v }) % (w + 60.)) - 10.;
            c.line(
                soft(0.62),
                2.4 * q,
                &[x, b * h, x + l * q / 2., b * h - 1., x + l * q, b * h],
            );
            c.line(
                soft(0.62),
                2. * q,
                &[
                    x + 8. * q,
                    b * h - 3. * q,
                    x + l * q * 0.5,
                    b * h - 4. * q,
                    x + l * q * 0.72,
                    b * h - 3. * q,
                ],
            );
        }
        let f = if still { 0. } else { t };
        for i in 0..3 {
            let fi = i as f64;
            let x = w * (0.4 + fi * 0.045) + f * 1.6 * calm;
            let y = h * (0.2 + (i % 2) as f64 * 0.05);
            let e = 2.2 + (f * 6. + fi).sin() * 1.3;
            if calm > 0.6 {
                c.line(
                    ink(1.),
                    1.1,
                    &[
                        x - 4. * q,
                        y - e * q,
                        x - 1.5 * q,
                        y - e * q,
                        x,
                        y,
                        x + 1.5 * q,
                        y - e * q,
                        x + 4. * q,
                        y - e * q,
                    ],
                );
            }
        }
    });
    for y in hz as usize..g.h {
        for x in 0..g.w {
            let (fx, fy) = (x as f64, y as f64);
            let r = (fy - hz) / q;
            let p = 1. + r * 0.09;
            let wave = (fx / q * 0.3 / p + t * 0.9 + r * 1.7).sin()
                + (fx / q * 0.11 / p - t * 0.6 + r * 2.3).sin()
                + (r * 2.1 - t * 0.5).sin() * 0.5;
            let mut a = 0.36 + 0.2 * wave + r * 0.008;
            let mut kind = Kind::Ink;
            let half =
                radius * (0.92 - r * 0.012) * (0.45 + 0.55 * (r * 1.25 + t * 0.7).sin().abs());
            if (fx - cx).abs() < half && wave > -0.75 {
                a = 1.;
                kind = Kind::Signal;
            }
            g.put(
                fx,
                fy,
                if r < 1. { 0.9 } else { clamp_to(a, 0.1, 0.92) },
                kind,
            );
        }
    }
    // The pier.
    let px = w * 0.27;
    let by = (hz + 5. * q).round();
    let len = (px + 27. * q).round();
    g.layer(|c| {
        c.rect(ink(0.), 0., by - 1.5, len + 1., 6. * q + 2.);
        let mut a = len - 7. * q;
        while a > 0. {
            c.rect(ink(0.), a - 1., by, 6. * q, h);
            c.rect(ink(1.), a, by, 4. * q, h);
            a -= 32. * q;
        }
        c.rect(ink(1.), 0., by, len, (4. * q).max(3.));
        let mut a = len - 11. * q;
        while a > 0. {
            c.rect(ink(0.35), a.round(), by, 1., (2. * q).max(2.));
            a -= 11. * q;
        }
    });
    for x in 0..len as usize {
        g.put(x as f64, by - 1., 0., Kind::Ink);
    }
    let happy = !still && t < end * 0.82;
    let hop = if happy { (t * 5.5).sin().abs() } else { 0. };
    if !still {
        fireworks(g, t, n, hz, &[0.56, 0.9, 0.7, 0.47]);
    }
    place(
        g,
        if happy { Pose::Stand } else { Pose::Sit },
        px - if happy { 4. } else { 2. } * q,
        by - if happy { hop * 9. * q } else { 0. },
        q * 0.98,
        t,
        Options {
            run: happy,
            air: hop,
            still,
        },
    );
}

fn summit(g: &mut Grid, t: f64, still: bool, n: usize) {
    let (w, h) = (g.w as f64, g.h as f64);
    let q = h / 92.;
    let big_t = if still { 99. } else { t };
    let (peak_x, peak_y) = (w * 0.5, h * 0.66);
    let ridge = |x: f64, px: f64, py: f64, a: f64, b: f64, seed: f64, r: f64| {
        py + if x < px { (px - x) * a } else { (x - px) * b }
            + ((x / q * 0.21 + seed).sin() * 1.5 + (x / q * 0.57 + seed * 3.).sin() * 0.8) * r * q
    };
    for xi in 0..g.w {
        let x = xi as f64;
        let f1 = ridge(x, w * 0.13, h * 0.4, 0.46, 0.5, 2., 1.2).min(ridge(
            x,
            w * 0.9,
            h * 0.34,
            0.5,
            0.6,
            5.,
            1.2,
        ));
        let f2 = ridge(x, w * 0.3, h * 0.62, 0.3, 0.4, 7., 1.).min(ridge(
            x,
            w * 0.76,
            h * 0.58,
            0.36,
            0.34,
            9.,
            1.,
        ));
        let flat = ((x - peak_x).abs() - 36. * q).max(0.);
        let near = peak_y
            + flat * 0.42
            + if flat != 0. {
                ((x / q * 0.3).sin() + (x / q * 0.83).sin()) * q
            } else {
                0.
            };
        for yi in 0..g.h {
            let y = yi as f64;
            if y >= near {
                let u = (x - peak_x) / q - (y - peak_y) / q * 0.55 + (y / q * 0.42).sin() * 4.;
                let crack = (x / q * 0.16 + y / q * 0.34 + (y / q * 0.2).sin() * 1.6).sin() > 0.9;
                let v = if y < near + 1.4 {
                    0.95
                } else if u > 9. {
                    if crack { 0.55 } else { 0.96 }
                } else if crack {
                    0.7
                } else {
                    0.3
                };
                g.put(x, y, v, Kind::Ink);
            } else if y >= f2 {
                g.put(x, y, if y < f2 + 1. { 0.8 } else { 0.52 }, Kind::Soft);
            } else if y >= f1 {
                let snow = y < f1 + (9. + (x / q * 0.8).sin() * 3.) * q && f1 < h * 0.47;
                let v = if y < f1 + 1. {
                    0.7
                } else if snow {
                    0.
                } else {
                    0.3
                };
                g.put(x, y, v, Kind::Soft);
            }
        }
    }
    g.layer(|c| {
        for (a, b, l, v) in [
            (0.08, 0.17, 40., 1.5),
            (0.36, 0.1, 30., 1.),
            (0.72, 0.19, 44., 1.3),
        ] {
            let x = ((a * w + if still { 0. } else { t * v }) % (w + 60.)) - 12.;
            let y = b * h;
            let circles: Vec<(f64, f64, f64)> = [
                (0.2, 0., 4.),
                (0.42, -3., 6.),
                (0.66, -1.4, 5.),
                (0.85, 0., 3.4),
            ]
            .iter()
            .map(|&(dx, dy, r)| (x + dx * l * q, y + dy * q, r * q))
            .collect();
            c.circles(soft(0.5), &circles);
            c.clear_rect(x - 9., y + 2. * q, l * q + 24., 14.);
        }
    });
    let up = if still { 1. } else { ease((big_t - 0.2) / 0.9) };
    let fx = peak_x + 27. * q;
    let pole = 50. * q;
    g.layer(|c| {
        c.line(
            ink(1.),
            1.8 * q.max(0.75),
            &[fx, peak_y + 1., fx, peak_y - pole / 2., fx, peak_y - pole],
        );
        c.oval(ink(1.), fx, peak_y - pole, 1.7 * q, 1.7 * q, 0.);
        let top = peak_y - 21. * q - (pole - 23. * q) * up;
        let wave = |i: f64| {
            if still {
                (i * 0.28).sin() * 1.6
            } else {
                (i * 0.28 - t * 5.).sin() * 2. * (i / 9.).min(1.)
            }
        };
        let mut points = Vec::new();
        for i in 0..=32 {
            let i = i as f64;
            points.push((fx + 1.4 + i * q, top + wave(i) * q));
        }
        points.push((fx + 27. * q, top + (9. + wave(28.)) * q));
        for i in (0..=32).rev() {
            let i = i as f64;
            points.push((fx + 1.4 + i * q, top + (18. + wave(i)) * q));
        }
        c.polygon(SIGNAL, &points);
    });
    let end = end(n) + 0.6;
    let happy = !still && t < end * 0.85;
    let hop = if happy { (t * 5.5).sin().abs() } else { 0. };
    if !still && t > 0.9 {
        fireworks(g, t - 0.9, n, peak_y, &[0.17, 0.9, 0.27, 0.8]);
    }
    place(
        g,
        if happy { Pose::Stand } else { Pose::Sit },
        peak_x - 8. * q,
        peak_y - if happy { hop * 5. * q } else { 0. },
        q * 0.95,
        t,
        Options {
            run: happy,
            air: hop,
            still,
        },
    );
}

fn nap(g: &mut Grid, t: f64, still: bool) {
    let (w, h) = (g.w as f64, g.h as f64);
    let q = h / 92.;
    let floor = h * 0.86;
    let s = q * 1.62;
    let cx = w * 0.47;
    g.layer(|c| c.oval(soft(0.55), cx, floor, 58. * s, 5.5 * s, 0.));
    place(
        g,
        Pose::Nap,
        cx,
        floor,
        s,
        t,
        Options {
            still,
            ..Options::default()
        },
    );
    g.layer(|c| {
        for i in 0..3 {
            let fi = i as f64;
            let p = if still {
                0.2 + fi * 0.3
            } else {
                (t * 0.13 + fi / 3.) % 1.
            };
            let z = (4. + p * 7.) * q;
            let x = cx + (30. + p * 20. + (p * 7.).sin() * 3.) * s;
            let y = floor - (30. + p * 12.) * s;
            if p > 0.93 || p < 0.04 {
                continue;
            }
            c.join = tiny_skia::LineJoin::Miter;
            c.polyline(
                if p > 0.75 { soft(0.9) } else { ink(1.) },
                (2.1 * q).max(1.3),
                &[(x, y), (x + z, y), (x, y + z), (x + z, y + z)],
            );
        }
    });
}

/// "How it works": the same orange piece is the task in the three steps. `Grid::step` says
/// which one is going on, for the labels under the picture.
fn how(g: &mut Grid, t: f64, still: bool) {
    let (w, h) = (g.w as f64, g.h as f64);
    let third = w / 3.;
    let time = if still { 99. } else { t % 11. };
    let step = if still {
        -1
    } else if time < 3. {
        0
    } else if time < 6.2 {
        1
    } else if time < 9.8 {
        2
    } else {
        3
    };
    g.step = step;
    let q = (third / 68.).min(h / 68.);
    let my = h / 2.;
    let boxr = |c: &mut Canvas, color: Rgb, a: f64, b: f64, bw: f64, bh: f64| {
        c.rect(
            color,
            raster::js_round(a),
            raster::js_round(b),
            raster::js_round(bw),
            raster::js_round(bh),
        );
    };
    let frame = |c: &mut Canvas, a: f64, b: f64, fw: f64, fh: f64, l: f64| {
        let k = ink(1.);
        boxr(c, k, a, b, fw, l);
        boxr(c, k, a, b + fh - l, fw, l);
        boxr(c, k, a, b, l, fh);
        boxr(c, k, a + fw - l, b, l, fh);
    };
    let k = ink(1.);
    g.layer(|c| {
        let l1 = (q * 1.4).round().max(1.);
        // The list, where the task is written.
        {
            let x = third / 2. - 25. * q;
            let y = my - 28. * q;
            let p = if still { 1. } else { clamp((time - 0.3) / 2.1) };
            frame(c, x, y, 50. * q, 56. * q, l1);
            boxr(c, k, x + 6. * q, y + 6. * q, 17. * q, 3. * q);
            for (r, n) in [27., 20., 30.].into_iter().enumerate() {
                let y = y + (15. + r as f64 * 13.) * q;
                let now = r == 2;
                frame(c, x + 6. * q, y, 8. * q, 8. * q, l1);
                boxr(
                    c,
                    if now { SIGNAL } else { ink(0.6) },
                    x + 18. * q,
                    y + 1.5 * q,
                    n * q * if now { p } else { 1. } * 0.9,
                    2.4 * q,
                );
                if !now {
                    boxr(
                        c,
                        ink(0.32),
                        x + 18. * q,
                        y + 5.4 * q,
                        n * q * 0.55,
                        1.6 * q,
                    );
                }
            }
            if step == 0 {
                let a = x + (18. + 27. * p) * q;
                let b = y + 44. * q + (t * 22.).sin() * 1.2 * q;
                c.save();
                c.translate(a, b);
                c.rotate(0.62);
                c.shape(
                    k,
                    &format!("M0 0L{} {}L{} {}Z", -2.8 * q, -6. * q, 2.8 * q, -6. * q),
                );
                boxr(c, ink(0.4), -2.8 * q, -23. * q, 5.6 * q, 17. * q);
                boxr(c, k, -2.8 * q, -23. * q, 1.3, 17. * q);
                boxr(c, k, 1.8 * q, -23. * q, 1.3, 17. * q);
                boxr(c, SIGNAL, -2.8 * q, -27. * q, 5.6 * q, 4. * q);
                c.restore();
            }
        }
        // The board: the task finds its day.
        {
            let x = third * 1.5 - 28. * q;
            let y = my - 28. * q;
            let cw = 14. * q;
            let p = if still {
                1.
            } else if time < 3. {
                0.
            } else {
                clamp((time - 3.1) / 2.3)
            };
            for col in 0..4 {
                let fc = col as f64;
                boxr(
                    c,
                    if col == 1 { SIGNAL } else { ink(0.75) },
                    x + fc * cw + q,
                    y,
                    cw - 2. * q,
                    4. * q,
                );
                if col > 0 {
                    boxr(c, soft(0.9), x + fc * cw, y + 7. * q, 1., 49. * q);
                }
            }
            let cards = [
                (0., 0.),
                (0., 1.),
                (2., 0.),
                (3., 0.),
                (2., 1.),
                (3., 1.),
                (0., 2.),
                (1., 0.),
            ];
            for (i, (col, row)) in cards.into_iter().enumerate() {
                let fi = i as f64;
                let now = i == 7;
                let e = ease((p - fi * 0.06) / 0.5);
                if now && p <= 0.42 && step != 1 {
                    continue;
                }
                let sx = if now {
                    x - 26. * q
                } else {
                    x + rnd(fi + 3.) * 42. * q
                };
                let sy = if now {
                    y + 36. * q
                } else {
                    y + (12. + rnd(fi * 5. + 1.) * 34.) * q
                };
                let a = sx + (x + col * cw + 1.6 * q - sx) * e;
                let b = sy + (y + (9. + row * 12.) * q - sy) * e - (e * 3.14).sin() * 5. * q;
                boxr(
                    c,
                    if now { SIGNAL } else { ink(0.45) },
                    a,
                    b,
                    cw - 3.2 * q,
                    9. * q,
                );
                if !now {
                    boxr(c, k, a, b, cw - 3.2 * q, 1.);
                    boxr(c, k, a, b + 9. * q, cw - 3.2 * q, 1.);
                    boxr(c, k, a + 2. * q, b + 3.4 * q, 6. * q, 1.4 * q);
                }
            }
        }
        // The check: done.
        {
            let cx = third * 2.5;
            let big = 24. * q;
            let p = if still {
                1.
            } else if time < 6.2 {
                0.
            } else {
                clamp((time - 6.3) / 0.6)
            };
            let s = time - 6.9;
            frame(c, cx - big, my - big, big * 2., big * 2., (3. * q).max(2.));
            let pt = [(-13., 1.), (-4., 10.), (14., -11.)];
            let m = p * 2.;
            if p > 0. {
                let at = |a: (f64, f64), b: (f64, f64), u: f64| {
                    (
                        cx + (a.0 + (b.0 - a.0) * u) * q,
                        my + (a.1 + (b.1 - a.1) * u) * q,
                    )
                };
                let mut points = vec![
                    (cx + pt[0].0 * q, my + pt[0].1 * q),
                    at(pt[0], pt[1], m.min(1.)),
                ];
                if m > 1. {
                    points.push(at(pt[1], pt[2], m - 1.));
                }
                let (cap, join) = (c.cap, c.join);
                c.cap = tiny_skia::LineCap::Butt;
                c.join = tiny_skia::LineJoin::Miter;
                c.polyline(SIGNAL, 6. * q, &points);
                c.cap = cap;
                c.join = join;
            }
            if !still && s > 0. && s < 1.3 {
                for i in 0..24 {
                    let a = i as f64 / 24. * TAU;
                    let sq = 1. / a.cos().abs().max(a.sin().abs());
                    let d = big * 1.12 + (1. - (-3. * s).exp()) * 7. * q;
                    let z = (1.3 - s) * 3. * q;
                    boxr(
                        c,
                        if i % 3 != 0 { k } else { SIGNAL },
                        cx + a.cos() * sq * d - z / 2.,
                        my + a.sin() * sq * d - z / 2.,
                        z,
                        z,
                    );
                }
            }
        }
    });
    let f = if step == 3 {
        1. - ease((time - 10.1) / 0.7)
    } else if !still && time < 0.4 {
        ease(time / 0.4)
    } else {
        1.
    };
    if f < 1. {
        for v in &mut g.v {
            *v *= f as f32;
        }
    }
}

/// Dither thresholds: the same square size is not the same everywhere, so the edges of a
/// shape do not show steps.
const BAYER: [u8; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];

/// The side, in device pixels, of the square of point (`a`, `b`) at density `v`, or 0 for none.
/// `full` is the biggest square.
pub fn square_size(v: f32, a: usize, b: usize, full: usize) -> usize {
    if v < 0.04 {
        return 0;
    }
    let full_f = full as f32;
    let bayer = BAYER[(b & 3) * 4 + (a & 3)] as f32;
    ((v.clamp(0., 1.) * full_f + (bayer + 0.5) / 16.).floor()).min(full_f) as usize
}

/// Fills `rgba` (`width` × `height` device pixels, 4 bytes per pixel) with the squares of `g`,
/// each point `unit` pixels apart and the biggest square `unit - gap`. `colors` are the bytes of
/// the ink, the signal and the soft tone, in the order of the pixels. The rest stays as it was.
pub fn paint_squares(
    g: &Grid,
    unit: usize,
    gap: usize,
    colors: [[u8; 4]; 3],
    rgba: &mut [u8],
    width: usize,
    height: usize,
) {
    let full = unit.saturating_sub(gap).max(1);
    for b in 0..g.h {
        for a in 0..g.w {
            let i = b * g.w + a;
            let size = square_size(g.v[i], a, b, full);
            if size == 0 {
                continue;
            }
            let offset = (full - size) / 2;
            let (x0, y0) = (a * unit + offset, b * unit + offset);
            let color = colors[g.k[i] as usize];
            for y in y0..(y0 + size).min(height) {
                let row = &mut rgba
                    [(y * width + x0.min(width)) * 4..(y * width + (x0 + size).min(width)) * 4];
                for pixel in row.chunks_exact_mut(4) {
                    pixel.copy_from_slice(&color);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
