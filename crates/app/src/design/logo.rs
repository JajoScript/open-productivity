// SPDX-License-Identifier: GPL-3.0-or-later

//! The logo of the application: the one-color SVGs of the title bar, and the icon of the window.

use std::borrow::Cow;

/// The logo is 16 logical pixels wide in the title bar.
pub const BAR_LOGICAL: f32 = 16.;

/// The logo of the title bar, drawn in the ink of the theme: filled on dark, outlined on light.
pub fn bar_path(dark: bool) -> &'static str {
    if dark {
        "logos/logo-filled.svg"
    } else {
        "logos/logo-outlined.svg"
    }
}

/// The bytes of the SVG served at `path`, if it is one of the logos.
pub fn load(path: &str) -> Option<Cow<'static, [u8]>> {
    let bytes: &'static [u8] = match path {
        "logos/logo-filled.svg" => include_bytes!("../../assets/logos/logo-filled.svg"),
        "logos/logo-outlined.svg" => include_bytes!("../../assets/logos/logo-outlined.svg"),
        _ => return None,
    };
    Some(Cow::Borrowed(bytes))
}

/// The icon of the X11 window.
#[cfg(target_os = "linux")]
pub fn window_icon() -> Option<std::sync::Arc<image::RgbaImage>> {
    let png = include_bytes!("../../assets/logos/icon-dark_128x128.png");
    let image = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?;
    Some(std::sync::Arc::new(image.into_rgba8()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png_size(bytes: &[u8]) -> (u32, u32) {
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        let n = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
        (n(16), n(20))
    }

    #[test]
    fn each_bar_logo_is_served_without_the_background() {
        for dark in [true, false] {
            let bytes = load(bar_path(dark)).unwrap_or_else(|| panic!("missing {dark}"));
            let svg = std::str::from_utf8(&bytes).unwrap().to_lowercase();
            assert!(svg.contains("viewbox=\"0 0 256 256\""));
            assert!(svg.contains("<path"));
            for background in ["1e1e1e", "white", "#fff", "clippath", "<rect"] {
                assert!(!svg.contains(background), "{dark}: {background}");
            }
        }
        assert_ne!(bar_path(true), bar_path(false));
        assert!(load("logos/other.svg").is_none());
    }

    #[test]
    fn the_ico_holds_every_size_as_the_png_of_the_user() {
        let ico = include_bytes!("../../assets/logos/open-productivity.ico");
        let word = |at: usize| u16::from_le_bytes([ico[at], ico[at + 1]]) as usize;
        let dword = |at: usize| u32::from_le_bytes(ico[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!((word(0), word(2)), (0, 1));
        let sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256];
        assert_eq!(word(4), sizes.len());
        for (i, size) in sizes.into_iter().enumerate() {
            let entry = 6 + 16 * i;
            // 0 stands for 256 in the directory.
            assert_eq!(ico[entry] as u32, size % 256);
            let (len, at) = (dword(entry + 8), dword(entry + 12));
            let png = &ico[at..at + len];
            assert_eq!(png_size(png), (size, size));
            let original = std::fs::read(format!(
                "{}/assets/logos/icon-dark_{size}x{size}.png",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            assert_eq!(png, original.as_slice(), "{size}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_window_icon_is_the_128_png() {
        let icon = window_icon().unwrap();
        assert_eq!(icon.dimensions(), (128, 128));
    }
}
