// SPDX-License-Identifier: GPL-3.0-or-later

use super::actions::bind_keys;
use super::*;
use crate::state::Dirs;
use gpui_kit::base::Root;
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::test::TestEventExt as _;
use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{ElementId, MouseButton, Role, ScrollDelta, TestAppContext, point, px, size};
use open_productivity_core::Preferences;
use open_productivity_core::{Language, Weekday};

fn dirs(tmp: &tempfile::TempDir) -> Dirs {
    Dirs {
        data: tmp.path().join("data"),
        config: tmp.path().join("config"),
    }
}

fn open(cx: &mut TestAppContext, dirs: Dirs) -> (gpui_kit::WindowHandle<Root>, Entity<AppView>) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });
    let mut view = None;
    let handle = cx.open_window(size(px(1100.), px(720.)), |window, cx| {
        let v = cx.new(|cx| AppView::new(Session::start(dirs, Some("es".into())), window, cx));
        view = Some(v.clone());
        Root::new(v, window, cx)
    });
    (handle, view.unwrap())
}

/// A workspace named "Mine" is the last one, so the app starts inside it.
fn open_in_workspace(
    cx: &mut TestAppContext,
    tmp: &tempfile::TempDir,
) -> (gpui_kit::WindowHandle<Root>, Entity<AppView>) {
    let d = dirs(tmp);
    Session::start(d.clone(), None).create(&tmp.path().join("ws").join("Mine"));
    open(cx, d)
}

fn click_label(window: &mut Window, label: &str, cx: &mut App) {
    let at = window.find_by_label(label).bounds().center();
    window.pointer_down(at, MouseButton::Left, cx);
    window.pointer_up(at, MouseButton::Left, cx);
}

fn settings_open(window: &Window) -> bool {
    window.try_find("settings").is_some()
}

/// Scrolls Settings until `id` is on screen: with three rows in the first group the last
/// group starts below the fold of a 720 px window.
fn reveal(window: &mut Window, id: impl Into<ElementId> + Clone, cx: &mut App) {
    for _ in 0..12 {
        if window.find(id.clone()).visible() {
            return;
        }
        window.scroll(
            "settings",
            ScrollDelta::Pixels(point(px(0.), px(-200.))),
            cx,
        );
    }
    panic!("could not bring the control into view");
}

/// The abbreviation of each day of the sample ("lun", without the number that follows).
fn week_labels(window: &Window) -> Vec<String> {
    (0..7_usize)
        .map(|i| {
            let label = window.find(("week-day", i)).label().unwrap().to_string();
            label
                .rsplit_once(' ')
                .map_or(label.clone(), |(name, _)| name.into())
        })
        .collect()
}

#[gpui_kit::test]
fn the_sidebar_has_only_the_modules(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (handle, _view) = open_in_workspace(cx, &tmp);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("workspace-name").label().unwrap(), "Mine");
        assert_eq!(
            window.find_all_by_role(Role::TreeItem).len(),
            3,
            "no modules that do not exist yet"
        );
        assert_eq!(window.find_by_label("Inicio").selected(), Some(true));
        assert_eq!(window.find_by_label("Tareas").selected(), Some(false));
        for list in ["nav-today", "nav-inbox", "nav-scheduled", "nav-all"] {
            assert!(window.try_find(list).is_none(), "{list} is in the panel");
        }
        assert_eq!(
            window.find_by_label("Configuración").selected(),
            Some(false)
        );
        // Home shows what the workspace view always showed.
        assert!(window.find("change").visible());
        assert!(!settings_open(window));
    })
    .unwrap();
}

#[gpui_kit::test]
fn clicks_move_between_home_and_settings(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (handle, _view) = open_in_workspace(cx, &tmp);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        click_label(window, "Configuración", cx);
        assert!(settings_open(window));
        assert!(window.try_find("change").is_none());
        assert_eq!(window.find_by_label("Configuración").selected(), Some(true));
        assert_eq!(window.find_by_label("Inicio").selected(), Some(false));
        click_label(window, "Inicio", cx);
        assert!(!settings_open(window));
        assert!(window.find("change").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_sidebar_collapses_with_the_button_and_with_ctrl_b(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (handle, view) = open_in_workspace(cx, &tmp);
    let collapsed =
        |cx: &mut TestAppContext| cx.update(|cx| view.read(cx).session.sidebar_collapsed());
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("workspace-name").bounds().size.width > px(100.));
        click_label(window, "Contraer barra lateral", cx);
    })
    .unwrap();
    assert!(collapsed(cx));
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        // The name shrinks to its initial; its full name stays as the label.
        assert_eq!(window.find("workspace-name").label().unwrap(), "Mine");
        assert!(window.find("workspace-name").bounds().size.width < px(60.));
        assert!(window.try_find_by_label("Expandir barra lateral").is_some());
        // Collapsed, the items are still there, by name for assistive technology.
        assert!(window.try_find_by_label("Inicio").is_some());
        window.press("ctrl-b", cx);
    })
    .unwrap();
    assert!(!collapsed(cx));
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find_by_label("Contraer barra lateral").is_some());
        window.press("ctrl-b", cx);
    })
    .unwrap();
    assert!(collapsed(cx));
    // Kept for the next start.
    assert!(Preferences::load(&tmp.path().join("config")).sidebar_collapsed);
}

#[gpui_kit::test]
fn ctrl_comma_opens_settings_without_a_previous_click(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (handle, view) = open_in_workspace(cx, &tmp);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.focused(cx).is_none());
        window.press("ctrl-,", cx);
        assert!(settings_open(window));
    })
    .unwrap();
    cx.update(|cx| assert_eq!(view.read(cx).session.section, Section::Settings));
}

#[gpui_kit::test]
fn the_shortcuts_do_nothing_on_the_welcome_screen(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (handle, view) = open(cx, dirs(&tmp));
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.press("ctrl-b", cx);
        window.press("ctrl-,", cx);
        assert!(window.find("create").visible());
    })
    .unwrap();
    cx.update(|cx| {
        let session = &view.read(cx).session;
        assert!(!session.sidebar_collapsed());
        assert_eq!(session.section, Section::Home);
    });
    assert!(!tmp.path().join("config").exists());
}

#[gpui_kit::test]
fn the_shortcuts_work_while_a_control_has_the_focus(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (handle, view) = open_in_workspace(cx, &tmp);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.press("ctrl-,", cx);
        window.press("tab", cx);
        assert!(window.focused(cx).is_some());
        window.press("ctrl-b", cx);
    })
    .unwrap();
    cx.update(|cx| assert!(view.read(cx).session.sidebar_collapsed()));
}

#[gpui_kit::test]
fn the_settings_are_in_two_groups_and_change_the_language_at_once(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (handle, view) = open_in_workspace(cx, &tmp);
    cx.update_window(handle.into(), |_, window, cx| {
        window.press("ctrl-,", cx);
        assert!(window.find("group-device").visible());
        assert!(window.find("group-workspace").visible());
        assert!(
            window
                .within("group-device")
                .try_find("language-en")
                .is_some()
        );
        assert!(
            window
                .within("group-device")
                .try_find("theme-dark")
                .is_some()
        );
        assert!(
            window
                .within("group-workspace")
                .try_find(("first-day", 0_usize))
                .is_some()
        );
        click_label(window, "English", cx);
        window.render_frame(cx);
        assert!(window.try_find_by_label("Home").is_some());
        assert!(window.try_find_by_label("Settings").is_some());
        assert!(window.try_find_by_label("Inicio").is_none());
        assert_eq!(window.find("language-en").checked(), Some(true));
        click_label(window, "Español", cx);
        window.render_frame(cx);
        assert!(window.try_find_by_label("Inicio").is_some());
    })
    .unwrap();
    cx.update(|cx| assert_eq!(view.read(cx).session.saved_language(), Some(Language::Es)));
}

#[gpui_kit::test]
fn theme_and_first_day_apply_at_once_and_are_kept(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (handle, _view) = open_in_workspace(cx, &tmp);
    cx.update_window(handle.into(), |_, window, cx| {
        window.press("ctrl-,", cx);
        assert_eq!(window.find("theme-system").checked(), Some(true));
        window.click("theme-dark", cx);
        assert_eq!(window.find("theme-dark").checked(), Some(true));
        assert_eq!(window.find("theme-system").checked(), Some(false));
        assert_eq!(
            week_labels(window),
            ["lun", "mar", "mié", "jue", "vie", "sáb", "dom"]
        );
        reveal(window, ("first-day", 6_usize), cx);
        window.click(("first-day", 6_usize), cx);
        assert_eq!(
            week_labels(window),
            ["dom", "lun", "mar", "mié", "jue", "vie", "sáb"]
        );
        reveal(window, ("first-day", 2_usize), cx);
        window.click(("first-day", 2_usize), cx);
        assert_eq!(
            week_labels(window),
            ["mié", "jue", "vie", "sáb", "dom", "lun", "mar"]
        );
        assert_eq!(window.find(("first-day", 2_usize)).checked(), Some(true));
    })
    .unwrap();
    cx.update(|cx| assert_eq!(Theme::global(cx).mode, ThemeMode::Dark));

    // A new session over the same folders finds all of it.
    let session = Session::start(dirs(&tmp), Some("es".into()));
    assert_eq!(session.theme(), ThemePreference::Dark);
    assert_eq!(session.first_weekday(), Weekday::Wednesday);
}

#[gpui_kit::test]
fn language_is_kept_for_the_next_session(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (handle, _view) = open_in_workspace(cx, &tmp);
    cx.update_window(handle.into(), |_, window, cx| {
        window.press("ctrl-,", cx);
        window.click("language-en", cx);
        assert_eq!(window.find("language-system").checked(), Some(false));
    })
    .unwrap();
    let session = Session::start(dirs(&tmp), Some("es".into()));
    assert_eq!(session.language(), Language::En);
}

#[gpui_kit::test]
fn the_first_day_follows_the_workspace_that_is_opened(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (handle, view) = open_in_workspace(cx, &tmp);
    let other = tmp.path().join("ws").join("Other");
    cx.update_window(handle.into(), |_, window, cx| {
        window.press("ctrl-,", cx);
        reveal(window, ("first-day", 6_usize), cx);
        window.click(("first-day", 6_usize), cx);
        click_label(window, "Inicio", cx);
        window.click("change", cx);
    })
    .unwrap();
    cx.update(|cx| {
        view.update(cx, |v, cx| {
            v.apply_choice(true, other.clone(), cx);
            cx.notify();
        })
    });
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        // Back on Home of the new workspace, which still starts on Monday.
        assert!(!settings_open(window));
        window.press("ctrl-,", cx);
        assert_eq!(window.find(("first-day", 0_usize)).checked(), Some(true));
        assert_eq!(week_labels(window)[0], "lun");
        window.press("ctrl-,", cx);
        click_label(window, "Inicio", cx);
        window.click("change", cx);
    })
    .unwrap();
    cx.update(|cx| {
        view.update(cx, |v, cx| {
            v.apply_choice(false, tmp.path().join("ws").join("Mine"), cx);
            cx.notify();
        })
    });
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.press("ctrl-,", cx);
        assert_eq!(week_labels(window)[0], "dom");
    })
    .unwrap();
}

fn tab_to(window: &mut Window, id: impl Into<ElementId> + Clone, cx: &mut App) {
    for _ in 0..40 {
        if window.find(id.clone()).focused() == Some(true) {
            return;
        }
        window.press("tab", cx);
    }
    panic!("Tab never reached the control");
}

#[gpui_kit::test]
fn the_sidebar_works_with_the_keyboard(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (handle, view) = open_in_workspace(cx, &tmp);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        // The toggle comes first, then the sections in order.
        tab_to(window, "nav-settings", cx);
        window.press("enter", cx);
        assert!(settings_open(window));
        assert_eq!(window.find_by_label("Configuración").selected(), Some(true));
        // The button of the commands is between the sections and the settings.
        window.press("shift-tab", cx);
        assert_eq!(window.find("nav-commands").focused(), Some(true));
        window.press("shift-tab", cx);
        window.press("enter", cx);
        assert!(window.try_find("tasks").is_some());
        assert_eq!(window.find("nav-tasks").selected(), Some(true));
        assert_eq!(
            window.find("nav-today").selected(),
            Some(true),
            "Today the first time"
        );
        window.press("shift-tab", cx);
        window.press("enter", cx);
        assert!(window.try_find("tasks").is_none());
        assert!(!settings_open(window));
        // The toggle button, with Enter and with Space.
        tab_to(window, "collapse", cx);
        window.press("enter", cx);
        assert!(window.try_find_by_label("Expandir barra lateral").is_some());
        window.press("space", cx);
        assert!(window.try_find_by_label("Contraer barra lateral").is_some());
    })
    .unwrap();
    cx.update(|cx| assert!(!view.read(cx).session.sidebar_collapsed()));
}

#[gpui_kit::test]
fn every_option_works_with_the_keyboard(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (handle, view) = open_in_workspace(cx, &tmp);
    cx.update_window(handle.into(), |_, window, cx| {
        window.press("ctrl-,", cx);
        tab_to(window, "language-en", cx);
        window.press("enter", cx);
        assert_eq!(window.find("language-en").checked(), Some(true));
        tab_to(window, "theme-dark", cx);
        window.press("space", cx);
        assert_eq!(window.find("theme-dark").checked(), Some(true));
        // Only the chosen option is a tab stop; the arrows move within the group.
        tab_to(window, ("first-day", 0_usize), cx);
        window.press("right", cx);
        window.press("right", cx);
        window.press("right", cx);
        window.press("space", cx);
        assert_eq!(window.find(("first-day", 3_usize)).checked(), Some(true));
        assert_eq!(week_labels(window)[0], "Thu");
        window.press("right", cx);
        window.press("right", cx);
        window.press("enter", cx);
        assert_eq!(week_labels(window)[0], "Sat");
    })
    .unwrap();
    cx.update(|cx| {
        let session = &view.read(cx).session;
        assert_eq!(session.saved_language(), Some(Language::En));
        assert_eq!(session.theme(), ThemePreference::Dark);
        assert_eq!(session.first_weekday(), Weekday::Saturday);
    });
}

#[gpui_kit::test]
fn notices_are_shown_in_both_sections_above_the_content(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (handle, view) = open_in_workspace(cx, &tmp);
    // The preferences folder becomes unwritable after the workspace is open.
    std::fs::remove_dir_all(tmp.path().join("config")).unwrap();
    std::fs::write(tmp.path().join("config"), "in the way").unwrap();
    cx.update(|cx| view.update(cx, |v, cx| v.set_sidebar_collapsed(true, cx)));
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let home = window.find("notice");
        assert!(home.visible());
        assert!(home.bounds().origin.y < window.find("change").bounds().origin.y);
        window.press("ctrl-,", cx);
        let settings = window.find("notice");
        assert!(settings.visible());
        assert!(settings.bounds().origin.y < window.find("group-device").bounds().origin.y);
    })
    .unwrap();
}

#[gpui_kit::test]
fn settings_scroll_when_the_window_is_low(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (handle, _view) = open_in_workspace(cx, &tmp);
    cx.update_window(handle.into(), |_, window, cx| {
        window.press("ctrl-,", cx);
    })
    .unwrap();
    cx.simulate_window_resize(handle.into(), size(px(900.), px(360.)));
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let before = window.find(("week-day", 6_usize)).bounds().origin.y;
        assert!(before > px(360.), "the last row starts below the window");
        window.scroll(
            "settings",
            ScrollDelta::Pixels(point(px(0.), px(-600.))),
            cx,
        );
        let after = window.find(("week-day", 6_usize)).bounds().origin.y;
        assert!(after < before, "{after:?} < {before:?}");
    })
    .unwrap();
}
