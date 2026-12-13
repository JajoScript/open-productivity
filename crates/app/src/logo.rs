// SPDX-License-Identifier: GPL-3.0-or-later

//! The logo of the application: the dark one everywhere, in the PNG that matches the
//! screen so it is never rescaled.

use std::borrow::Cow;

/// The sizes the title bar picks from, in device pixels.
const BAR_SIZES: [u32; 5] = [16, 20, 24, 32, 48];

/// The logo is 16 logical pixels wide in the title bar.
pub const BAR_LOGICAL: f32 = 16.;

/// Where the PNG of `size` is served from.
pub fn path(size: u32) -> String {
    format!("logos/icon-dark_{size}x{size}.png")
}

/// The PNG for a window with this scale factor: the smallest that is not smaller than the
/// logo on screen.
pub fn bar_size(scale: f32) -> u32 {
    let wanted = (BAR_LOGICAL * scale - 0.01).ceil();
    BAR_SIZES
        .into_iter()
        .find(|&s| s as f32 >= wanted)
        .unwrap_or(BAR_SIZES[BAR_SIZES.len() - 1])
}

/// The bytes of the PNG served at `path`, if it is one of the logos.
pub fn load(path: &str) -> Option<Cow<'static, [u8]>> {
    let bytes: &'static [u8] = match path {
        "logos/icon-dark_16x16.png" => include_bytes!("../assets/logos/icon-dark_16x16.png"),
        "logos/icon-dark_20x20.png" => include_bytes!("../assets/logos/icon-dark_20x20.png"),
        "logos/icon-dark_24x24.png" => include_bytes!("../assets/logos/icon-dark_24x24.png"),
        "logos/icon-dark_32x32.png" => include_bytes!("../assets/logos/icon-dark_32x32.png"),
        "logos/icon-dark_48x48.png" => include_bytes!("../assets/logos/icon-dark_48x48.png"),
        _ => return None,
    };
    Some(Cow::Borrowed(bytes))
}

/// The icon of the X11 window.
#[cfg(target_os = "linux")]
pub fn window_icon() -> Option<std::sync::Arc<image::RgbaImage>> {
    let png = include_bytes!("../assets/logos/icon-dark_128x128.png");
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
    fn the_png_follows_the_scale_of_the_window() {
        for (scale, size) in [
            (1., 16),
            (1.25, 20),
            (1.5, 24),
            (2., 32),
            (3., 48),
            (4., 48),
        ] {
            assert_eq!(bar_size(scale), size, "scale {scale}");
        }
    }

    #[test]
    fn each_png_the_bar_can_pick_exists_and_has_the_size_it_says() {
        for size in BAR_SIZES {
            let bytes = load(&path(size)).unwrap_or_else(|| panic!("missing {size}"));
            assert_eq!(png_size(&bytes), (size, size));
        }
        assert!(load("logos/icon-dark_17x17.png").is_none());
    }

    #[test]
    fn the_ico_holds_every_size_as_the_png_of_the_user() {
        let ico = include_bytes!("../assets/logos/open-productivity.ico");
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
