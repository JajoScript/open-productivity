// SPDX-License-Identifier: GPL-3.0-or-later

//! Theme mode and the two themes of the design (light and dark): square, flat and with ink
//! as the only edge. No window code except `apply_*`, which only needs the app.

use std::rc::Rc;

use gpui_kit::component::{Theme, ThemeConfig, ThemeConfigColors, ThemeMode};
use gpui_kit::{App, Hsla, WindowAppearance, rgb};
use open_productivity_core::ThemePreference;

use crate::design::fonts;
use crate::design::scale;

const THEME_NAME_LIGHT: &str = "Open Productivity Light";
const THEME_NAME_DARK: &str = "Open Productivity Dark";

/// Same radius as the corners of a Windows 11 window. Only the window is round: controls and
/// panels stay square. The library applies it only where the app draws its own frame.
pub const WINDOW_RADIUS: usize = 8;

/// The colors of the design for one mode. `signal` and `on_signal` are the same in both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub paper: u32,
    pub sheet: u32,
    pub ink: u32,
    pub ink_soft: u32,
    pub rule: u32,
    pub rule_faint: u32,
    pub past: u32,
    pub error: u32,
    pub signal: u32,
    pub on_signal: u32,
    /// Primary action under the cursor and pressed: a slightly darker signal.
    pub signal_hover: u32,
    pub signal_active: u32,
}

pub const LIGHT: Palette = Palette {
    paper: 0xDFE2E2,
    sheet: 0xEDEFEF,
    ink: 0x14171A,
    ink_soft: 0x4B5256,
    rule: 0x7F8789,
    rule_faint: 0xCBD0D0,
    past: 0x757C7E,
    error: 0xB3131B,
    signal: 0xFF5C1A,
    on_signal: 0x14171A,
    signal_hover: 0xEB5517,
    signal_active: 0xE0521A,
};

pub const DARK: Palette = Palette {
    paper: 0x111315,
    sheet: 0x1A1D20,
    ink: 0xE6E8E8,
    ink_soft: 0xA0A7AB,
    rule: 0x454B50,
    rule_faint: 0x262A2E,
    past: 0x5C6469,
    error: 0xFF8A8A,
    ..LIGHT
};

impl Palette {
    pub fn of(mode: ThemeMode) -> Palette {
        if mode.is_dark() { DARK } else { LIGHT }
    }
}

/// The palette of the theme that is active now: what the colors that `Theme` does not
/// have (`sheet`, `rule`, `rule_faint`, `past`, `signal`) are read from.
pub fn palette(cx: &App) -> Palette {
    Palette::of(Theme::global(cx).mode)
}

/// Whether the theme that is active now is the dark one.
pub fn is_dark(cx: &App) -> bool {
    Theme::global(cx).mode.is_dark()
}

pub fn color(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// `Light` and `Dark` ignore the system; `System` follows its appearance.
pub fn theme_mode(preference: ThemePreference, system: WindowAppearance) -> ThemeMode {
    match preference {
        ThemePreference::Light => ThemeMode::Light,
        ThemePreference::Dark => ThemeMode::Dark,
        ThemePreference::System => system.into(),
    }
}

fn config(mode: ThemeMode, font_loaded: bool) -> ThemeConfig {
    let p = Palette::of(mode);
    let mut config = ThemeConfig::default();
    config.name = if mode.is_dark() {
        THEME_NAME_DARK
    } else {
        THEME_NAME_LIGHT
    }
    .into();
    config.mode = mode;
    config.is_default = false;
    config.font_size = Some(scale::TEXT);
    if font_loaded {
        config.font_family = Some(fonts::BODY.into());
    }
    config.radius = Some(0);
    config.radius_lg = Some(0);
    config.window_radius = Some(WINDOW_RADIUS);
    config.shadow = Some(false);
    config.colors = colors(p, mode.is_dark());
    config
}

/// Every color of `ThemeConfigColors` is named here, so none falls back to the colors of the
/// original theme. Only one color means something (signal); the rest are neutrals.
fn colors(p: Palette, dark: bool) -> ThemeConfigColors {
    let h = |v: u32| -> gpui_kit::SharedString { format!("#{v:06X}").into() };
    let mut c = ThemeConfigColors::default();
    macro_rules! set {
        ($($field:ident = $value:expr),* $(,)?) => {
            $(c.$field = Some(h($value));)*
        };
    }
    set! {
        background = p.paper, foreground = p.ink,
        // `border` separates cells; the edge of a control is `input` and `ring`, both ink.
        border = p.rule, input = p.ink, ring = p.ink,
        muted = p.rule_faint, muted_foreground = p.ink_soft,
        caret = p.ink, selection = p.rule,
        link = p.ink, link_hover = p.ink, link_active = p.ink,
        // Primary action: signal fill, dark text.
        primary = p.signal, primary_foreground = p.on_signal,
        primary_hover = p.signal_hover, primary_active = p.signal_active,
        button_primary = p.signal, button_primary_foreground = p.on_signal,
        button_primary_hover = p.signal_hover, button_primary_active = p.signal_active,
        // Secondary: sheet, rule-faint under the cursor.
        secondary = p.sheet, secondary_foreground = p.ink,
        secondary_hover = p.rule_faint, secondary_active = p.rule,
        button_secondary = p.sheet, button_secondary_foreground = p.ink,
        button_secondary_hover = p.rule_faint, button_secondary_active = p.rule,
        button = p.sheet, button_foreground = p.ink,
        button_hover = p.rule_faint, button_active = p.rule,
        // Selection and hover rows are inverted: ink fill, paper text.
        accent = p.ink, accent_foreground = p.paper,
        sidebar = p.paper, sidebar_foreground = p.ink, sidebar_border = p.rule,
        sidebar_accent = p.ink, sidebar_accent_foreground = p.paper,
        sidebar_primary = p.ink, sidebar_primary_foreground = p.paper,
        list = p.sheet, list_even = p.sheet, list_head = p.paper, list_hover = p.rule_faint,
        list_active = p.ink, list_active_border = p.ink, list_highlight_foreground = p.ink,
        table = p.sheet, table_even = p.sheet, table_head = p.paper,
        table_head_foreground = p.ink_soft, table_foot = p.paper,
        table_foot_foreground = p.ink_soft, table_hover = p.rule_faint,
        table_active = p.ink, table_active_border = p.ink, table_row_border = p.rule,
        popover = p.sheet, popover_foreground = p.ink,
        group_box = p.sheet, group_box_foreground = p.ink, group_box_title_foreground = p.ink,
        accordion = p.sheet,
        description_list_label = p.rule_faint, description_list_label_foreground = p.ink_soft,
        tab = p.paper, tab_active = p.sheet, tab_active_foreground = p.ink, tab_bar = p.paper,
        tab_bar_segmented = p.rule_faint, tab_foreground = p.ink_soft,
        title_bar = p.paper, title_bar_border = p.rule,
        status_bar = p.paper, status_bar_border = p.rule, window_border = p.rule,
        scrollbar = p.paper, scrollbar_thumb = p.rule, scrollbar_thumb_hover = p.ink_soft,
        progress_bar = p.ink, slider_bar = p.ink, slider_thumb = p.sheet,
        switch = p.rule, switch_thumb = p.sheet, skeleton = p.rule_faint,
        drag_border = p.ink, drop_target = p.rule_faint,
        // Error is the only other hue; the neutral states (success, info, warning) stay ink.
        danger = p.error, danger_foreground = if_dark(dark, p.paper, p.sheet),
        danger_hover = p.error, danger_active = p.error,
        button_danger = p.error, button_danger_foreground = if_dark(dark, p.paper, p.sheet),
        button_danger_hover = p.error, button_danger_active = p.error,
        success = p.ink_soft, success_foreground = p.paper,
        success_hover = p.ink_soft, success_active = p.ink_soft,
        button_success = p.ink_soft, button_success_foreground = p.paper,
        button_success_hover = p.ink_soft, button_success_active = p.ink_soft,
        info = p.ink_soft, info_foreground = p.paper, info_hover = p.ink_soft,
        info_active = p.ink_soft,
        button_info = p.ink_soft, button_info_foreground = p.paper,
        button_info_hover = p.ink_soft, button_info_active = p.ink_soft,
        warning = p.ink_soft, warning_foreground = p.paper, warning_hover = p.ink_soft,
        warning_active = p.ink_soft,
        button_warning = p.ink_soft, button_warning_foreground = p.paper,
        button_warning_hover = p.ink_soft, button_warning_active = p.ink_soft,
        chart_1 = p.ink, chart_2 = p.ink_soft, chart_3 = p.rule, chart_4 = p.past,
        chart_5 = p.signal, chart_bullish = p.ink, chart_bearish = p.error,
        chart_grid = p.rule_faint,
    }
    // The overlay behind a dialog is the one place that needs some transparency.
    c.overlay = Some(if dark { "#00000099" } else { "#14171A80" }.into());
    c
}

fn if_dark(dark: bool, in_dark: u32, in_light: u32) -> u32 {
    if dark { in_dark } else { in_light }
}

/// Installs the two themes of the design, then switches to the one for `mode`.
fn install(mode: ThemeMode, cx: &mut App) {
    let font_loaded = fonts::loaded(cx);
    Theme::update(cx, |theme| {
        theme.light_theme = Rc::new(config(ThemeMode::Light, font_loaded));
        theme.dark_theme = Rc::new(config(ThemeMode::Dark, font_loaded));
    });
    Theme::change(mode, None, cx);
    // `apply_config` keeps list and table selection translucent; here they are solid ink.
    Theme::update(cx, |theme| {
        let ink = color(Palette::of(mode).ink);
        theme.list_active = ink;
        theme.table_active = ink;
        // The base hues cannot be set from a theme file. They only feed library fallbacks and
        // the code highlighter, and none is used: error keeps red, the rest are neutral.
        let p = Palette::of(mode);
        theme.red = color(p.error);
        let (soft, faint) = (color(p.ink_soft), color(p.rule_faint));
        theme.green = soft;
        theme.blue = soft;
        theme.yellow = soft;
        theme.magenta = soft;
        theme.cyan = soft;
        theme.red_light = faint;
        theme.green_light = faint;
        theme.blue_light = faint;
        theme.yellow_light = faint;
        theme.magenta_light = faint;
        theme.cyan_light = faint;
    });
}

pub fn apply_theme(preference: ThemePreference, system: WindowAppearance, cx: &mut App) {
    install(theme_mode(preference, system), cx);
}

/// Used by tests to compare against what the library would have given.
#[cfg(test)]
fn original(mode: ThemeMode) -> std::sync::Arc<gpui_kit::component::ThemeColor> {
    use gpui_kit::component::ThemeColor;
    if mode.is_dark() {
        ThemeColor::dark()
    } else {
        ThemeColor::light()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::TestAppContext;

    fn hex(c: Hsla) -> u32 {
        let c = gpui_kit::Rgba::from(c);
        let b = |v: f32| (v * 255.).round() as u32;
        b(c.r) << 16 | b(c.g) << 8 | b(c.b)
    }

    fn luminance(hex: u32) -> f64 {
        let channel = |shift: u32| {
            let v = ((hex >> shift) & 0xFF) as f64 / 255.;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
    }

    fn contrast(a: u32, b: u32) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    fn setup(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            fonts::load(cx);
        });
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
    fn text_has_4_5_to_1_on_every_surface_it_sits_on() {
        for p in [LIGHT, DARK] {
            for text in [p.ink, p.ink_soft, p.error] {
                for surface in [p.paper, p.sheet] {
                    assert!(
                        contrast(text, surface) >= 4.5,
                        "{text:06X} on {surface:06X}: {:.2}",
                        contrast(text, surface)
                    );
                }
            }
            // Inverted selection and the dark text on signal, in every state.
            assert!(contrast(p.paper, p.ink) >= 4.5);
            for signal in [p.signal, p.signal_hover, p.signal_active] {
                assert!(
                    contrast(p.on_signal, signal) >= 4.5,
                    "{signal:06X}: {:.2}",
                    contrast(p.on_signal, signal)
                );
            }
        }
        // The text of the error button.
        assert!(contrast(LIGHT.sheet, LIGHT.error) >= 4.5);
        assert!(contrast(DARK.paper, DARK.error) >= 4.5);
    }

    #[test]
    fn control_edges_and_focus_have_3_to_1() {
        for p in [LIGHT, DARK] {
            for surface in [p.paper, p.sheet] {
                assert!(contrast(p.ink, surface) >= 3.);
            }
        }
    }

    #[test]
    fn neither_config_leaves_a_color_to_the_original_theme() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let dump = format!("{:#?}", config(mode, true).colors);
            // The base hues are private to the library; `install` sets them afterwards.
            let unset: Vec<_> = dump
                .lines()
                .filter(|l| l.ends_with(": None,"))
                .filter(|l| {
                    let name = l.trim_start().trim_end_matches(": None,");
                    !["red", "green", "blue", "yellow", "magenta", "cyan"]
                        .iter()
                        .any(|h| name == *h || name == format!("{h}_light"))
                })
                .collect();
            assert!(unset.is_empty(), "{mode:?} leaves colors unset: {unset:?}");
        }
    }

    #[gpui_kit::test]
    fn the_applied_theme_is_square_flat_and_in_ink(cx: &mut TestAppContext) {
        setup(cx);
        for (mode, appearance, palette) in [
            (ThemePreference::Light, WindowAppearance::Dark, LIGHT),
            (ThemePreference::Dark, WindowAppearance::Light, DARK),
        ] {
            cx.update(|cx| {
                apply_theme(mode, appearance, cx);
                let theme = Theme::global(cx);
                assert_eq!(theme.radius, gpui_kit::px(0.));
                assert_eq!(theme.radius_lg, gpui_kit::px(0.));
                assert_eq!(theme.window_radius, gpui_kit::px(8.));
                assert!(!theme.shadow);
                assert_eq!(theme.font_family, fonts::BODY);
                assert_eq!(hex(theme.background), palette.paper);
                assert_eq!(hex(theme.foreground), palette.ink);
                assert_eq!(hex(theme.primary), palette.signal);
                assert_eq!(hex(theme.primary_foreground), palette.on_signal);
                assert_eq!(hex(theme.ring), palette.ink);
                assert_eq!(hex(theme.input), palette.ink);
                assert_eq!(hex(theme.accent), palette.ink);
                assert_eq!(hex(theme.accent_foreground), palette.paper);
                // Solid, not the translucent 0.2 the library applies.
                assert_eq!(hex(theme.list_active), palette.ink);
                assert_eq!(theme.list_active.a, 1.);
                assert_eq!(theme.table_active.a, 1.);
                assert_eq!(super::palette(cx), palette);
            });
        }
    }

    #[gpui_kit::test]
    fn no_color_is_left_from_the_original_theme(cx: &mut TestAppContext) {
        setup(cx);
        for (preference, mode) in [
            (ThemePreference::Light, ThemeMode::Light),
            (ThemePreference::Dark, ThemeMode::Dark),
        ] {
            cx.update(|cx| {
                apply_theme(preference, WindowAppearance::Light, cx);
                let ours = format!("{:#?}", Theme::global(cx).colors);
                let theirs = format!("{:#?}", *original(mode));
                let (o, t) = (colors_by_field(&ours), colors_by_field(&theirs));
                let left: Vec<_> = o
                    .iter()
                    .filter(|(name, value)| t.iter().any(|(n, v)| n == name && v == value))
                    .map(|(name, _)| name.clone())
                    .collect();
                assert!(
                    left.is_empty(),
                    "{mode:?} keeps the original color of {left:?}"
                );
            });
        }
    }

    /// `name -> channels` for every top-level field of a pretty-printed `ThemeColor`.
    fn colors_by_field(dump: &str) -> Vec<(String, String)> {
        let mut fields: Vec<(String, String)> = Vec::new();
        for line in dump.lines().skip(1) {
            if !line.starts_with("    ") {
                continue;
            }
            if let Some(rest) = line.strip_prefix("    ") {
                if !rest.starts_with(' ') && rest.contains(": ") {
                    let (name, _) = rest.split_once(": ").unwrap();
                    fields.push((name.to_string(), String::new()));
                } else if let Some(last) = fields.last_mut() {
                    last.1.push_str(rest.trim());
                }
            }
        }
        fields
    }

    #[gpui_kit::test]
    fn the_theme_survives_changes_of_mode_and_system(cx: &mut TestAppContext) {
        setup(cx);
        cx.update(|cx| {
            for (preference, appearance, palette) in [
                (ThemePreference::Dark, WindowAppearance::Light, DARK),
                (ThemePreference::Light, WindowAppearance::Dark, LIGHT),
                (ThemePreference::System, WindowAppearance::Dark, DARK),
                (ThemePreference::System, WindowAppearance::Light, LIGHT),
                (ThemePreference::System, WindowAppearance::VibrantDark, DARK),
            ] {
                apply_theme(preference, appearance, cx);
                let theme = Theme::global(cx);
                assert_eq!(hex(theme.background), palette.paper, "{preference:?}");
                assert_eq!(theme.radius, gpui_kit::px(0.));
                assert!(!theme.shadow);
                assert_eq!(theme.font_family, fonts::BODY);
            }
            // Changing the mode straight through the library also keeps the design.
            Theme::change(ThemeMode::Dark, None, cx);
            assert_eq!(hex(Theme::global(cx).background), DARK.paper);
            assert_eq!(Theme::global(cx).radius, gpui_kit::px(0.));
        });
    }

    #[gpui_kit::test]
    fn without_the_fonts_the_theme_keeps_the_system_font(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            let before = Theme::global(cx).font_family.clone();
            apply_theme(ThemePreference::Light, WindowAppearance::Light, cx);
            assert_eq!(Theme::global(cx).font_family, before);
        });
    }

    #[gpui_kit::test]
    fn the_fonts_are_registered_and_named_by_the_theme(cx: &mut TestAppContext) {
        setup(cx);
        cx.update(|cx| {
            // The no-op text system of the tests does not shape text; the shaping itself
            // is checked in `examples/fonts.rs`. Here: the install ran and the names match.
            assert!(fonts::loaded(cx));
            assert_eq!(fonts::BODY, "Archivo");
            assert_eq!(fonts::DISPLAY, "Open Productivity Display");
        });
    }
}
