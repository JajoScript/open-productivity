// SPDX-License-Identifier: GPL-3.0-or-later

//! Theme mode and UI font. No window code except `apply_*`, which only needs the app.

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{App, WindowAppearance};
use open_productivity_core::ThemePreference;

/// GPUI's default on Linux is a variable font of which only one weight loads, so bold
/// does not show. These static families do; the first installed one is used.
const LINUX_FONTS: [&str; 4] = ["Noto Sans", "Open Sans", "DejaVu Sans", "Liberation Sans"];

/// `Light` and `Dark` ignore the system; `System` follows its appearance.
pub fn theme_mode(preference: ThemePreference, system: WindowAppearance) -> ThemeMode {
    match preference {
        ThemePreference::Light => ThemeMode::Light,
        ThemePreference::Dark => ThemeMode::Dark,
        ThemePreference::System => system.into(),
    }
}

pub fn pick_font(installed: &[String]) -> Option<&'static str> {
    LINUX_FONTS
        .into_iter()
        .find(|wanted| installed.iter().any(|name| name == wanted))
}

pub fn apply_theme(preference: ThemePreference, system: WindowAppearance, cx: &mut App) {
    Theme::change(theme_mode(preference, system), None, cx);
}

/// Linux only: names the first installed family of `LINUX_FONTS` on the theme.
pub fn init_font(cx: &mut App) {
    if cfg!(target_os = "linux") {
        let installed = cx.text_system().all_font_names();
        apply_font(&installed, cx);
    }
}

fn apply_font(installed: &[String], cx: &mut App) {
    if let Some(family) = pick_font(installed) {
        Theme::update(cx, |theme| theme.font_family = family.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::TestAppContext;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn explicit_themes_ignore_the_system() {
        for system in [WindowAppearance::Light, WindowAppearance::Dark] {
            assert_eq!(theme_mode(ThemePreference::Light, system), ThemeMode::Light);
            assert_eq!(theme_mode(ThemePreference::Dark, system), ThemeMode::Dark);
        }
    }

    #[test]
    fn system_theme_follows_the_appearance() {
        let p = ThemePreference::System;
        assert_eq!(theme_mode(p, WindowAppearance::Light), ThemeMode::Light);
        assert_eq!(
            theme_mode(p, WindowAppearance::VibrantLight),
            ThemeMode::Light
        );
        assert_eq!(theme_mode(p, WindowAppearance::Dark), ThemeMode::Dark);
        assert_eq!(
            theme_mode(p, WindowAppearance::VibrantDark),
            ThemeMode::Dark
        );
    }

    #[test]
    fn font_is_the_first_installed_of_the_list() {
        assert_eq!(
            pick_font(&names(&["Arial", "DejaVu Sans", "Open Sans"])),
            Some("Open Sans")
        );
        assert_eq!(
            pick_font(&names(&["Liberation Sans"])),
            Some("Liberation Sans")
        );
        assert_eq!(
            pick_font(&names(&["Liberation Sans", "Noto Sans", "DejaVu Sans"])),
            Some("Noto Sans")
        );
    }

    #[test]
    fn font_is_none_when_nothing_matches() {
        assert_eq!(pick_font(&names(&["Arial", "Adwaita Sans"])), None);
        assert_eq!(pick_font(&[]), None);
    }

    #[gpui_kit::test]
    fn the_font_survives_theme_changes(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_font(&names(&["DejaVu Sans"]), cx);
            assert_eq!(Theme::global(cx).font_family, "DejaVu Sans");
            for mode in [ThemeMode::Dark, ThemeMode::Light, ThemeMode::Dark] {
                Theme::change(mode, None, cx);
            }
            apply_theme(ThemePreference::Light, WindowAppearance::Dark, cx);
        });
        cx.run_until_parked();
        cx.update(|cx| assert_eq!(Theme::global(cx).font_family, "DejaVu Sans"));
    }

    #[gpui_kit::test]
    fn without_a_matching_font_the_theme_keeps_its_own(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            let before = Theme::global(cx).font_family.clone();
            apply_font(&names(&["Arial"]), cx);
            assert_eq!(Theme::global(cx).font_family, before);
        });
    }
}
