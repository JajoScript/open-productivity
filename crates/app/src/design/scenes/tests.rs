// SPDX-License-Identifier: GPL-3.0-or-later

use super::*;

const SCENES: [Scene; 4] = [Scene::How, Scene::Sunset, Scene::Summit, Scene::Nap];

fn grid(w: usize, h: usize, dark: bool) -> Grid {
    let mut g = Grid::new(w, h);
    g.dark = dark;
    g
}

fn ink_cells(g: &Grid) -> usize {
    g.v.iter().filter(|v| **v > 0.04).count()
}

#[test]
fn every_scene_draws_something_at_every_size_and_time() {
    for scene in SCENES {
        for (w, h) in [(204, 92), (134, 52), (30, 20), (1, 1)] {
            for t in [0., 0.7, 1.5, 4.5, 7.2, 11., 60.] {
                for still in [false, true] {
                    let mut g = grid(w, h, false);
                    draw(&mut g, scene, t, still, 4);
                    assert!(g.v.iter().all(|v| v.is_finite() && *v >= 0.));
                }
            }
        }
        let mut g = grid(204, 92, false);
        draw(&mut g, scene, 2., false, 3);
        assert!(ink_cells(&g) > 1000, "{scene:?} is almost empty");
    }
}

#[test]
fn the_same_time_gives_the_same_picture() {
    for scene in SCENES {
        let (mut a, mut b) = (grid(204, 92, true), grid(204, 92, true));
        draw(&mut a, scene, 3.3, false, 4);
        draw(&mut b, scene, 3.3, false, 4);
        assert_eq!(a.v, b.v);
        assert_eq!(a.k, b.k);
    }
}

#[test]
fn the_still_picture_does_not_move() {
    for scene in SCENES {
        let (mut a, mut b) = (grid(204, 92, false), grid(204, 92, false));
        draw(&mut a, scene, 1., true, 4);
        draw(&mut b, scene, 30., true, 4);
        // Only the sea and the sky of the sunset ripple with the clock, as in the mock-up; the
        // dog and the signal do not.
        if matches!(scene, Scene::Sunset) {
            continue;
        }
        assert_eq!(a.v, b.v, "{scene:?}");
    }
}

#[test]
fn the_celebration_goes_up_and_is_gone_when_calm() {
    let signal = |g: &Grid| {
        g.k.iter()
            .zip(&g.v)
            .filter(|(k, v)| **k == Kind::Signal && **v > 0.04)
            .count()
    };
    let mut during = grid(204, 92, false);
    draw(&mut during, Scene::Summit, 2.4, false, 3);
    let mut calm = grid(204, 92, false);
    draw(&mut calm, Scene::Summit, CALM, false, 3);
    let mut still = grid(204, 92, false);
    draw(&mut still, Scene::Summit, 0., true, 3);
    assert!(signal(&during) > signal(&calm));
    // What is left once calm is the flag, as in the still picture (it waves a little).
    assert!(signal(&calm).abs_diff(signal(&still)) * 50 < signal(&still));
}

#[test]
fn one_firework_for_each_task_with_a_limit() {
    let signal = |n| {
        let mut g = grid(204, 92, false);
        // The summit starts them 0.9 s late; here three of them are bursting.
        draw(&mut g, Scene::Summit, 0.9 + 2.5, false, n);
        g.k.iter().filter(|k| **k == Kind::Signal).count()
    };
    assert!(
        signal(0) < signal(1) && signal(1) < signal(3),
        "{} {} {}",
        signal(0),
        signal(1),
        signal(3)
    );
    assert_eq!(signal(6), signal(40));
    assert_eq!(MAX_FIREWORKS, 6);
}

#[test]
fn how_it_works_says_which_step_is_going_on() {
    let step = |t: f64, still| {
        let mut g = grid(204, 92, false);
        draw(&mut g, Scene::How, t, still, 0);
        g.step
    };
    assert_eq!(step(1., false), 0);
    assert_eq!(step(4., false), 1);
    assert_eq!(step(7., false), 2);
    assert_eq!(step(10., false), 3);
    // Loops.
    assert_eq!(step(11. + 1., false), 0);
    assert_eq!(step(1., true), -1);
}

#[test]
fn squares_never_touch_and_stay_inside_their_point() {
    for unit in 3..=6 {
        for gap in 1..=2 {
            let full = unit - gap;
            for v in [0.04_f32, 0.3, 0.5, 0.99, 1., 3.] {
                for a in 0..4 {
                    for b in 0..4 {
                        assert!(square_size(v, a, b, full) <= full);
                    }
                }
            }
            assert_eq!(square_size(1., 0, 0, full), full);
            assert_eq!(square_size(0.01, 3, 3, full), 0);
        }
    }
}

#[test]
fn painting_fills_squares_in_their_color_and_leaves_the_rest() {
    let mut g = grid(4, 4, false);
    g.put(1., 1., 1., Kind::Signal);
    g.put(2., 2., 1., Kind::Ink);
    let (width, height) = (16, 16);
    let mut rgba = vec![0; width * height * 4];
    let colors = [[1, 1, 1, 255], [2, 2, 2, 255], [3, 3, 3, 255]];
    paint_squares(&g, 4, 1, colors, &mut rgba, width, height);
    let at = |x: usize, y: usize| rgba[(y * width + x) * 4..][..4].to_vec();
    // The signal square: 3 × 3 at the origin of its point, with the gap to the right and below.
    assert_eq!(at(4, 4), [2, 2, 2, 255]);
    assert_eq!(at(6, 6), [2, 2, 2, 255]);
    assert_eq!(at(7, 6), [0, 0, 0, 0]);
    assert_eq!(at(6, 7), [0, 0, 0, 0]);
    assert_eq!(at(8, 8), [1, 1, 1, 255]);
    assert_eq!(at(0, 0), [0, 0, 0, 0]);
}

#[test]
fn a_picture_wider_than_the_image_is_cropped_not_a_panic() {
    let mut g = grid(10, 10, false);
    draw(&mut g, Scene::Nap, 0., true, 0);
    let (width, height) = (23, 17);
    let mut rgba = vec![0; width * height * 4];
    paint_squares(&g, 4, 1, [[9; 4]; 3], &mut rgba, width, height);
}

/// Where the pictures of the scenes go, to compare them with the approved mock-up.
const PREVIEW_DIR: &str =
    "/home/jajo/code/project-open-productivity/.orchestrate/version-0-2/20-ref/app";

/// The scene at its size in the window, as the application paints it at scale 1.
fn picture(
    scene: Scene,
    t: f64,
    still: bool,
    dark: bool,
    size: (u32, u32),
    unit: usize,
) -> tiny_skia::Pixmap {
    use crate::design::theme::{DARK, LIGHT};
    let p = if dark { DARK } else { LIGHT };
    let bytes = |c: u32| [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255];
    let (w, h) = (size.0 as usize, size.1 as usize);
    let mut g = grid(w.div_ceil(unit), h / unit, dark);
    draw(&mut g, scene, t, still, 4);
    let mut rgba = vec![0u8; w * h * 4];
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.copy_from_slice(&bytes(p.paper));
    }
    paint_squares(
        &g,
        unit,
        1,
        [bytes(p.ink), bytes(p.signal), bytes(p.past)],
        &mut rgba,
        w,
        h,
    );
    let mut pixmap = tiny_skia::Pixmap::new(size.0, size.1).unwrap();
    pixmap.data_mut().copy_from_slice(&rgba);
    pixmap
}

/// Writes a picture of each scene, light and dark, at the moments of the mock-up's captures.
/// `cargo test --release -p open-productivity-app preview_pictures -- --ignored`
#[test]
#[ignore = "writes files; for comparing with the mock-up"]
fn preview_pictures() {
    let dir = std::path::Path::new(PREVIEW_DIR);
    std::fs::create_dir_all(dir).unwrap();
    // name, scene, seconds, still, wide size, narrow size.
    let cases = [
        ("primera", Scene::How, 1.5, false, (814, 272), (534, 174)),
        ("primera2", Scene::How, 4.5, false, (814, 272), (534, 174)),
        ("primera3", Scene::How, 7.2, false, (814, 272), (534, 174)),
        ("hoy1", Scene::Sunset, 1.8, false, (814, 368), (534, 210)),
        ("hoy2", Scene::Sunset, 8., false, (814, 368), (534, 210)),
        ("hoy3", Scene::Sunset, 0., true, (814, 368), (534, 210)),
        ("grupo", Scene::Summit, 2.4, false, (814, 368), (534, 210)),
        ("grupo2", Scene::Summit, 0., true, (814, 368), (534, 210)),
        ("nada", Scene::Nap, 2., false, (814, 368), (534, 210)),
    ];
    for (name, scene, t, still, wide, narrow) in cases {
        for dark in [false, true] {
            for (suffix, size, unit) in [("", wide, 4), ("-min", narrow, 3)] {
                let theme = if dark { "oscuro" } else { "claro" };
                let file = dir.join(format!("{name}{suffix}-{theme}.png"));
                picture(scene, t, still, dark, size, unit)
                    .save_png(file)
                    .unwrap();
            }
        }
    }
}

/// What a frame costs: computing the scene and filling the image, at 100 % and at 150 %.
/// `cargo test --release -p open-productivity-app cost_of_a_frame -- --ignored --nocapture`
#[test]
#[ignore = "measures time; only meaningful optimized"]
fn cost_of_a_frame() {
    use std::time::Instant;
    for (name, scale, w, h, unit, gap) in [
        ("wide 100%", 1., 814, 368, 4, 1),
        ("wide 125%", 1.25, 1018, 460, 5, 1),
        ("wide 150%", 1.5, 1221, 552, 6, 2),
        ("narrow 100%", 1., 534, 210, 3, 1),
    ] {
        for scene in SCENES {
            let mut g = grid(w / unit + 1, h / unit, false);
            let frames = 120;
            let (mut compute, mut fill) = (0., 0.);
            let mut squares = 0;
            for i in 0..frames {
                let t = i as f64 / 12.;
                let start = Instant::now();
                draw(&mut g, scene, t, false, 4);
                compute += start.elapsed().as_secs_f64();
                let start = Instant::now();
                let mut rgba = vec![0u8; w * h * 4];
                paint_squares(&g, unit, gap, [[1; 4], [2; 4], [3; 4]], &mut rgba, w, h);
                fill += start.elapsed().as_secs_f64();
                squares =
                    g.v.iter()
                        .enumerate()
                        .filter(|(i, v)| square_size(**v, i % g.w, i / g.w, unit - gap) > 0)
                        .count();
            }
            println!(
                "{name:12} {scene:?}: {:>6.2} ms compute + {:>5.2} ms fill = {:>6.2} ms per frame; {squares} squares of {} points (scale {scale})",
                compute / frames as f64 * 1e3,
                fill / frames as f64 * 1e3,
                (compute + fill) / frames as f64 * 1e3,
                g.w * g.h,
            );
        }
    }
}
