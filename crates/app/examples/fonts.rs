// SPDX-License-Identifier: GPL-3.0-or-later

//! Checks the bundled fonts with the real text system of each platform, without opening a
//! window. It is an example and not a unit test because a unit test only gets the no-op
//! text system, and it has no test harness because the platform loop never returns. It runs with `cargo test`, which treats a normal exit as a pass.

// The crate root is the example file itself, so the module paths are explicit.
#[path = "../src/design/fonts.rs"]
#[allow(dead_code)]
mod fonts;
mod text {
    // `fonts.rs` names the application title in its stderr message.
    pub const APP_TITLE: &str = "Open Productivity";
}

use gpui_kit::{App, Font, FontWeight, Hsla, Pixels, TextRun, WindowTextSystem, font, px};

const SIZE: Pixels = px(40.);

fn face(family: &str, weight: f32) -> Font {
    let mut f = font(family.to_string());
    f.weight = FontWeight(weight);
    f
}

/// Shaped width, the way the text is laid out when drawn (features included).
fn width(cx: &App, font: &Font, text: &str) -> f32 {
    let shaper = WindowTextSystem::new(cx.text_system().clone());
    let run = TextRun {
        len: text.len(),
        font: font.clone(),
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    f32::from(shaper.layout_line(text, SIZE, &[run], None).width)
}

fn check(cx: &mut App) {
    fonts::load(cx);
    assert!(fonts::loaded(cx), "the bundled fonts must install");

    let names = cx.text_system().all_font_names();
    for family in [fonts::BODY, fonts::DISPLAY] {
        assert!(
            names.iter().any(|n| n == family),
            "{family} not listed in {names:?}"
        );
    }

    let system = cx.text_system();
    let regular = system.resolve_font(&face(fonts::BODY, 400.));
    let semibold = system.resolve_font(&face(fonts::BODY, 600.));
    let bold = system.resolve_font(&face(fonts::BODY, 700.));
    let expanded = system.resolve_font(&face(fonts::DISPLAY, 800.));
    let ids = [regular, semibold, bold, expanded];
    for (i, a) in ids.iter().enumerate() {
        for b in &ids[i + 1..] {
            assert_ne!(a, b, "two weights resolved to the same font: {ids:?}");
        }
    }

    // The display face is 125 % wide: the same text must come out clearly wider than Archivo 700.
    let sample = "Open Productivity";
    let narrow = width(cx, &face(fonts::BODY, 700.), sample);
    let wide = width(cx, &face(fonts::DISPLAY, 800.), sample);
    println!(
        "Archivo 700: {narrow:.1} px, Display 800: {wide:.1} px (x{:.3})",
        wide / narrow
    );
    assert!(
        wide > narrow * 1.15,
        "Display 800 is not wider than Archivo 700"
    );

    // The three Archivo weights are three different faces, not one synthesized.
    let w = |weight| width(cx, &face(fonts::BODY, weight), sample);
    println!(
        "Archivo 400/600/700: {:.1} / {:.1} / {:.1} px",
        w(400.),
        w(600.),
        w(700.)
    );
    assert!(w(400.) < w(600.) && w(600.) < w(700.));

    // Tabular digits: every digit takes the same width when asked for, and by default they
    // do not, so the feature is what makes the difference.
    let mut tab = face(fonts::BODY, 400.);
    tab.features = fonts::tnum();
    let widths: Vec<f32> = ('0'..='9')
        .map(|c| width(cx, &tab, &c.to_string()))
        .collect();
    println!("tnum widths: {widths:?}");
    assert!(
        widths.windows(2).all(|p| (p[0] - p[1]).abs() < 0.01),
        "{widths:?}"
    );
    let plain = face(fonts::BODY, 400.);
    let (zero, one) = (width(cx, &plain, "0"), width(cx, &plain, "1"));
    println!("plain widths of 0 and 1: {zero:.2} / {one:.2}");
    assert!(
        (zero - one).abs() > 0.5,
        "digits are already tabular without the feature"
    );
}

fn main() {
    gpui_kit::application().run(|cx| {
        check(cx);
        // Without a window the platform loop does not notice `quit`, so leave directly.
        // A failed assertion panics before this line and fails the run.
        println!("fonts: ok");
        std::process::exit(0);
    });
}
