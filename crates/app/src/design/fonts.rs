// SPDX-License-Identifier: GPL-3.0-or-later

//! The fonts that ship inside the binary, so the letters are the same on every system.
//! Only the weights the design uses: Archivo 400, 600 and 700, and the display face (Archivo Expanded ExtraBold under its own name).

use std::borrow::Cow;

use gpui_kit::{App, FontFeatures, Global};

/// Body and controls.
pub const BODY: &str = "Archivo";
/// Titles. A renamed copy of Archivo Expanded ExtraBold: Windows would otherwise group it
/// into `BODY` as a width, and GPUI cannot pick a width.
pub const DISPLAY: &str = "Open Productivity Display";

const FILES: [&[u8]; 4] = [
    include_bytes!("../../assets/fonts/Archivo-Regular.ttf"),
    include_bytes!("../../assets/fonts/Archivo-SemiBold.ttf"),
    include_bytes!("../../assets/fonts/Archivo-Bold.ttf"),
    include_bytes!("../../assets/fonts/OpenProductivityDisplay-Regular.ttf"),
];

/// Set once `load` has installed the fonts; the theme only names them when it is present.
struct Loaded;

impl Global for Loaded {}

/// Must run before the first frame. If the fonts cannot be installed the application keeps
/// the system font and says so on stderr.
pub fn load(cx: &mut App) {
    let fonts = FILES.iter().map(|bytes| Cow::Borrowed(*bytes)).collect();
    match cx.text_system().add_fonts(fonts) {
        Ok(()) => cx.set_global(Loaded),
        Err(e) => eprintln!(
            "{}: fonts not loaded, using the system font: {e}",
            crate::text::APP_TITLE
        ),
    }
}

pub fn loaded(cx: &App) -> bool {
    cx.has_global::<Loaded>()
}

/// Fixed-width digits, for times and quantities. The one way to ask for them:
/// `element.font_features(fonts::tnum())`.
pub fn tnum() -> FontFeatures {
    FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)]))
}
