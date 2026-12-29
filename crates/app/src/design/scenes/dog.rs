// SPDX-License-Identifier: GPL-3.0-or-later

//! Python, the beagle: long muzzle, ears that fall, never up (it was taken for a rabbit). In a
//! dark theme the white shines, the back stays in shadow and the outline stays light.

use super::raster::{Canvas, Grid, Rgb, ink};

const SIGNAL: Rgb = super::raster::SIGNAL;

/// The shades of the coat for a light or a dark theme.
struct Coat {
    white: Rgb,
    tan: Rgb,
    black: Rgb,
    edge: Rgb,
    far: Rgb,
    far_white: Rgb,
}

impl Coat {
    fn new(dark: bool) -> Self {
        let d = if dark {
            [1., 0.5, 0.14, 0.92, 0.34, 0.6]
        } else {
            [0.2, 0.6, 1., 0.95, 0.75, 0.5]
        };
        Self {
            white: ink(d[0]),
            tan: ink(d[1]),
            black: ink(d[2]),
            edge: ink(d[3]),
            far: ink(d[4]),
            far_white: ink(d[5]),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pose {
    /// Standing, happy: tail up, trotting on the spot.
    Stand,
    /// Sitting, looking far away.
    Sit,
    /// Lying down with the chin on the paws.
    Nap,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    pub run: bool,
    pub air: f64,
    pub still: bool,
}

#[derive(Default)]
struct Head {
    x: f64,
    y: f64,
    tilt: f64,
    open: bool,
    shut: bool,
    ear: f64,
}

/// Profile head: long muzzle, nose, a patch on the eye and a falling ear. The origin is the nape.
fn head(c: &mut Canvas, k: &Coat, o: Head) {
    c.save();
    c.translate(o.x, o.y);
    c.rotate(o.tilt);
    let skull = "M-7 3C-9 -6 -3 -12 4 -11.5C8 -11 10 -8.5 12 -6L21 -4C24 -3.5 24.5 .5 22 2.5C18 5.5 12 6 7 7C2 9 -5 9 -7 3Z";
    c.outline(k.edge, 2.2, skull);
    c.shape(k.tan, skull);
    if o.open {
        c.shape(k.edge, "M9 5C13 5 18 4 20 3L17 9.5C14 11.5 10 10 9 5Z");
        c.shape(SIGNAL, "M12 6L17.5 5L16.5 10.5C15 13.5 12.5 12 12 6Z");
    }
    c.shape(
        k.white,
        "M6 -11C9 -10 11 -7.5 12.5 -5.5L21 -3.6C23.5 -3 23.5 .2 21.5 1.8C17 4.6 12 5 8 5.4C7 1 9 -3 8 -6Z",
    );
    if !o.open {
        c.line(k.edge, 1.1, &[21.5, 2., 16., 4.6, 11., 3.6]);
    }
    c.oval(k.black, 22., -3., 2.9, 2.4, 0.);
    if o.shut {
        c.line(k.black, 1.5, &[4.5, -3.6, 6.5, -1.6, 8.8, -3.4]);
    } else {
        c.oval(k.black, 6.8, -4.6, 1.7, 2., 0.);
    }
    c.save();
    c.translate(-2.5, -7.5);
    c.rotate(o.ear);
    let ear = "M-3 -1C0 -4 4 -2 4 2C4.5 8 4 13 1 17C-2 20.5 -7 18 -7 13C-7 7 -6 2 -3 -1Z";
    c.outline(k.white, 2., ear);
    c.shape(k.black, ear);
    c.restore();
    c.restore();
}

#[allow(clippy::too_many_arguments)]
fn leg(c: &mut Canvas, k: &Coat, a: f64, b: f64, cc: f64, d: f64, e: f64, f: f64, far: bool) {
    c.line(k.edge, 7., &[a, b, cc, d, e, f]);
    c.line(if far { k.far } else { k.tan }, 5., &[a, b, cc, d, e, f]);
    let mid = (d + f) / 2.;
    c.line(
        if far { k.far_white } else { k.white },
        5.,
        &[(cc + e) / 2., mid, e, mid + 1., e, f],
    );
    c.line(k.edge, 1.4, &[e - 2., f + 2.7, e, f + 2.8, e + 5., f + 2.7]);
}

fn stand(c: &mut Canvas, k: &Coat, t: f64, o: Options) {
    let run = if o.run { 1. } else { 0. };
    let s = (t * 11.).sin() * run;
    let w = (t * 17.).sin() * if o.run { 5. } else { 3. };
    let air = o.air;
    c.line(k.edge, 5.6, &[-18., -26., -28., -31., -27. + w, -45.]);
    c.line(
        k.black,
        3.6,
        &[-18., -26., -28., -31., -27.4 + w * 0.8, -41.],
    );
    c.line(
        k.white,
        3.4,
        &[-27.4 + w * 0.8, -40., -27.2 + w * 0.9, -42., -27. + w, -45.],
    );
    leg(
        c,
        k,
        -11.,
        -16.,
        -16. - air * 3.,
        -10.,
        -11. - s * 4. - air * 4.,
        -3.,
        true,
    );
    leg(
        c,
        k,
        11.,
        -16.,
        12.,
        -10.,
        14. + s * 4. + air * 5.,
        -3.,
        true,
    );
    let b = "M-20 -25C-20 -33 -10 -33 0 -32C7 -32 11 -36 13 -40L23 -34C22 -27 20 -19 14 -14C8 -11 0 -14 -7 -14C-14 -12 -20 -17 -20 -25Z";
    c.outline(k.edge, 2.2, b);
    c.shape(k.tan, b);
    c.shape(
        k.black,
        "M-18 -29C-14 -33 -6 -32.5 0 -32C6 -32 9 -34 11 -37C13 -30 9 -23 2 -22C-6 -20 -13 -21 -18 -29Z",
    );
    c.shape(
        k.white,
        "M22 -34C22 -27 20 -19 14 -14.5C8 -12 2 -14 -4 -14.5C4 -17 13 -20 16 -30Z",
    );
    leg(
        c,
        k,
        -14.,
        -19.,
        -20. - air * 2.,
        -11.,
        -15. + s * 4. - air * 6.,
        -3.,
        false,
    );
    leg(
        c,
        k,
        13.,
        -18.,
        14.,
        -10.,
        13. - s * 4. + air * 7.,
        -3.,
        false,
    );
    head(
        c,
        k,
        Head {
            x: 16.,
            y: -42.,
            tilt: -0.16 + if o.run { (t * 5.5).sin() * 0.07 } else { 0. },
            open: true,
            ear: 0.12 + air * 0.45 + if o.run { (t * 11.).sin() * 0.12 } else { 0. },
            ..Head::default()
        },
    );
}

fn sit(c: &mut Canvas, k: &Coat, t: f64, o: Options) {
    let w = if o.still { 0. } else { (t * 2.6).sin() * 3. };
    let br = if o.still { 0. } else { (t * 1.7).sin() * 0.5 };
    c.line(k.edge, 5.6, &[-14., -4., -25., -2., -29., -11. + w]);
    c.line(k.black, 3.6, &[-14., -4., -25., -2., -28.4, -8. + w]);
    c.line(
        k.white,
        3.4,
        &[-28., -7. + w, -28.6, -9. + w, -29., -11. + w],
    );
    leg(c, k, 9., -24., 13., -12., 14., -3., true);
    let b = format!(
        "M-18 -6C-20 -18 -10 -28 -3 -37L{} -44L17 -38C18 -30 17 -20 13 -10L9 -1L-12 -1C-16 -1 -18 -3 -18 -6Z",
        4. + br
    );
    c.outline(k.edge, 2.2, &b);
    c.shape(k.tan, &b);
    c.shape(
        k.black,
        "M-17 -12C-15 -22 -8 -30 -3 -37L4 -43C8 -36 5 -28 0 -21C-4 -15 -11 -14 -17 -12Z",
    );
    c.shape(
        k.white,
        "M16 -38C18 -30 17 -20 13 -10L8 -3C7 -14 10 -24 9 -35Z",
    );
    c.outline(k.edge, 1.5, "M-13 -13C-4 -19 4 -12 1 -3");
    c.line(k.edge, 6.4, &[-8., -2.6, -2., -3., 4., -2.6]);
    c.line(k.white, 4.2, &[-7., -2.8, -2., -3., 4., -2.8]);
    leg(c, k, 8., -22., 9., -12., 9., -3., false);
    head(
        c,
        k,
        Head {
            x: 9.,
            y: -46. + br * 0.6,
            tilt: if o.still {
                -0.1
            } else {
                -0.1 + (t * 0.8).sin() * 0.05
            },
            ear: 0.06,
            shut: !o.still && t % 5. < 0.25,
            ..Head::default()
        },
    );
}

fn nap(c: &mut Canvas, k: &Coat, t: f64, o: Options) {
    let b = if o.still { 0. } else { (t * 1.5).sin() * 1.1 };
    let tw = if !o.still && t % 6. > 5.2 {
        (t * 34.).sin() * 0.1
    } else {
        0.
    };
    c.line(k.edge, 5.6, &[-30., -5., -43., -5., -44., -2.8]);
    c.line(k.black, 3.6, &[-30., -5., -40., -5., -41., -3.]);
    c.line(k.white, 3.4, &[-41., -3., -43., -3., -45., -2.8]);
    let p = format!(
        "M-35 -8C-36 {} -24 {} -11 {}C0 {} 9 -22 17 -19L20 -2C6 -.5 -20 -.5 -30 -1C-34 -1.5 -35 -4 -35 -8Z",
        -20. - b,
        -25. - b,
        -24. - b,
        -23.5 - b
    );
    c.outline(k.edge, 2.2, &p);
    c.shape(k.tan, &p);
    c.shape(
        k.black,
        &format!(
            "M-33 -15C-29 {} -20 {} -11 {}C0 {} 8 -22 15 -19C11 -12 2 -11 -6 -12C-16 -13 -22 -9 -33 -15Z",
            -23. - b,
            -24.5 - b,
            -24. - b,
            -23.5 - b
        ),
    );
    c.shape(
        k.white,
        "M20 -14L20 -2C8 -1 -4 -1 -14 -1.4C-4 -5 8 -5 13 -14Z",
    );
    c.outline(k.edge, 1.5, "M-29 -12C-20 -17 -11 -11 -14 -3");
    c.line(k.edge, 6.4, &[-25., -2.6, -18., -3., -10., -2.6]);
    c.line(k.white, 4.2, &[-24., -2.8, -18., -3., -10., -2.8]);
    c.line(k.edge, 6.8, &[14., -4., 26., -4., 42., -2.8]);
    c.line(k.white, 4.6, &[14., -4., 26., -4., 42., -2.9]);
    head(
        c,
        k,
        Head {
            x: 20.,
            y: -13. - b * 0.25,
            tilt: 0.06,
            shut: true,
            ear: 0.1 + tw,
            ..Head::default()
        },
    );
}

/// Draws Python in `pose` with its feet at (`x`, `y`), `s` times the size of the drawing.
pub fn place(g: &mut Grid, pose: Pose, x: f64, y: f64, s: f64, t: f64, o: Options) {
    let coat = Coat::new(g.dark);
    g.layer(|c| {
        c.translate(x, y);
        c.scale(s);
        match pose {
            Pose::Stand => stand(c, &coat, t, o),
            Pose::Sit => sit(c, &coat, t, o),
            Pose::Nap => nap(c, &coat, t, o),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_the_dark_the_white_shines_and_the_outline_stays_light() {
        let (light, dark) = (Coat::new(false), Coat::new(true));
        // A lower value is more ink: on a dark paper, ink is what is bright.
        assert_eq!(dark.white, ink(1.));
        assert!(
            light.white.0 > 150,
            "light theme: the white is mostly paper"
        );
        assert!(dark.black.0 > 200, "the back stays in shadow");
        // The outline is nearly full ink in both, so it is dark on light and light on dark.
        assert!(light.edge.0 < 30 && dark.edge.0 < 30);
    }
}
