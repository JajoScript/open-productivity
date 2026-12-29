// SPDX-License-Identifier: GPL-3.0-or-later

use super::actions::bind_keys;
use super::*;
use crate::state::Dirs;
use crate::state::Screen;
use crate::state::cause::Cause;
use gpui_kit::base::Root;
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{ScrollDelta, TestAppContext, point, px, size};
use open_productivity_core::Preferences;
use open_productivity_core::{Language, MotionPreference};

fn dirs(tmp: &tempfile::TempDir) -> Dirs {
    Dirs {
        data: tmp.path().join("data"),
        config: tmp.path().join("config"),
    }
}

fn open_view(
    cx: &mut TestAppContext,
    dirs: Dirs,
) -> (gpui_kit::WindowHandle<Root>, gpui_kit::Entity<AppView>) {
    open_view_in(cx, dirs, "es")
}

/// The system locale is always given, so tests do not depend on the machine's.
fn open_view_in(
    cx: &mut TestAppContext,
    dirs: Dirs,
    system_locale: &str,
) -> (gpui_kit::WindowHandle<Root>, gpui_kit::Entity<AppView>) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });
    let mut view = None;
    let handle = cx.open_window(size(px(1100.), px(720.)), |window, cx| {
        let v =
            cx.new(|cx| AppView::new(Session::start(dirs, Some(system_locale.into())), window, cx));
        view = Some(v.clone());
        Root::new(v, window, cx)
    });
    (handle, view.unwrap())
}

#[gpui_kit::test]
fn welcome_shows_both_buttons(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (handle, _view) = open_view(cx, dirs(&tmp));
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("create").visible());
        assert!(window.find("open").visible());
        assert!(window.try_find("change").is_none());
        assert!(window.try_find("notice").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn workspace_view_replaces_welcome_and_can_go_back(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (handle, view) = open_view(cx, dirs(&tmp));
    let root = tmp.path().join("ws").join("Mine");
    cx.update(|cx| {
        view.update(cx, |v, cx| {
            v.apply_choice(true, root.clone(), cx);
            cx.notify();
        })
    });
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("change").visible());
        assert!(window.try_find("create").is_none());
        window.click("change", cx);
        assert!(window.find("create").visible());
    })
    .unwrap();
    cx.update(|cx| assert!(matches!(view.read(cx).session.screen, Screen::Welcome)));
}

#[gpui_kit::test]
fn errors_are_drawn_on_the_welcome_screen(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (handle, view) = open_view(cx, dirs(&tmp));
    cx.update(|cx| {
        view.update(cx, |v, cx| {
            v.apply_choice(false, tmp.path().to_path_buf(), cx);
            cx.notify();
        })
    });
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let notice = window.find("notice");
        assert!(notice.visible());
        assert!(notice.label().unwrap().contains("no es un workspace"));
        assert!(window.find("create").visible());
    })
    .unwrap();
}

fn fail_picker(cx: &mut TestAppContext, view: &gpui_kit::Entity<AppView>, create: bool) {
    cx.update(|cx| {
        view.update(cx, |v, cx| {
            v.picker_failed(create, "portal missing");
            cx.notify();
        })
    });
}

#[gpui_kit::test]
fn path_field_is_hidden_until_the_picker_fails(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (handle, view) = open_view(cx, dirs(&tmp));
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("path").is_none());
    })
    .unwrap();
    fail_picker(cx, &view, true);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("path").visible());
        assert!(window.find("path-submit").visible());
        assert_eq!(
            window.find("notice").label().unwrap(),
            text::cause(Language::Es, &Cause::PickerFailed)
        );
        // The field has the focus as soon as it appears.
        assert_eq!(window.find("path").focused(), Some(true));
    })
    .unwrap();
}

#[gpui_kit::test]
fn typing_a_path_and_pressing_enter_creates_the_workspace(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (handle, view) = open_view(cx, dirs(&tmp));
    let root = tmp.path().join("ws").join("Typed");
    fail_picker(cx, &view, true);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.input(&format!("  {}  ", root.display()), cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| match &view.read(cx).session.screen {
        Screen::Workspace(ws) => assert_eq!(ws.name, "Typed"),
        Screen::Welcome | Screen::Conflict(_) => panic!("expected the workspace"),
    });
    assert!(root.join("workspace.json").exists());
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("path").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_button_acts_like_enter_and_follows_the_last_action(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (handle, view) = open_view(cx, dirs(&tmp));
    let root = tmp.path().join("ws").join("Button");
    fail_picker(cx, &view, true);
    // A second failure from the other button switches the action to "open".
    fail_picker(cx, &view, false);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.input(&root.display().to_string(), cx);
        window.click("path-submit", cx);
    })
    .unwrap();
    cx.run_until_parked();
    // Opening a folder that does not exist is an error, and nothing is created.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(!root.exists());
        assert!(
            window
                .find("notice")
                .label()
                .unwrap()
                .contains("No se encontró")
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_failed_action_keeps_the_typed_text_and_the_field(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (handle, view) = open_view(cx, dirs(&tmp));
    fail_picker(cx, &view, false);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.input("relative/dir", cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let notice = window.find("notice");
        let notice = notice.label().unwrap();
        assert!(notice.contains("no es absoluta"), "{notice}");
        assert_eq!(window.find("path").value(), Some("relative/dir"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_welcome_is_drawn_in_english(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (handle, _view) = open_view_in(cx, dirs(&tmp), "en-US");
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("create").label().unwrap(), "Create workspace");
        assert_eq!(window.find("open").label().unwrap(), "Open workspace");
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_visible_notice_changes_with_the_language(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (handle, view) = open_view_in(cx, dirs(&tmp), "es");
    cx.update(|cx| {
        view.update(cx, |v, cx| {
            v.apply_choice(false, tmp.path().to_path_buf(), cx);
            cx.notify();
        })
    });
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .find("notice")
                .label()
                .unwrap()
                .contains("no es un workspace")
        );
        view.update(cx, |v, cx| v.set_language(Some(Language::En), window, cx));
        window.render_frame(cx);
        assert!(
            window
                .find("notice")
                .label()
                .unwrap()
                .contains("is not a workspace")
        );
        assert_eq!(window.find("create").label().unwrap(), "Create workspace");
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_save_warning_is_visible_with_the_workspace_open(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (handle, view) = open_view(cx, dirs(&tmp));
    let root = tmp.path().join("ws").join("Mine");
    cx.update(|cx| view.update(cx, |v, cx| v.apply_choice(true, root.clone(), cx)));
    cx.run_until_parked();
    // The preferences folder becomes unwritable after the workspace is open.
    std::fs::remove_dir_all(tmp.path().join("config")).unwrap();
    std::fs::write(tmp.path().join("config"), "in the way").unwrap();
    cx.update_window(handle.into(), |_, window, cx| {
        view.update(cx, |v, cx| v.set_sidebar_collapsed(true, cx));
        window.render_frame(cx);
        assert!(window.find("notice").visible());
        // The notice takes its place at the top, so Home scrolls: the button is reached, and
        // the notice stays.
        window.scroll("clock", ScrollDelta::Pixels(point(px(0.), px(-400.))), cx);
        window.render_frame(cx);
        assert!(window.find("change").visible());
        assert!(window.find("notice").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_theme_applies_at_start_and_on_change(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut prefs = Preferences::default();
    prefs.theme = ThemePreference::Dark;
    std::fs::create_dir_all(tmp.path().join("config")).unwrap();
    prefs.save(&tmp.path().join("config")).unwrap();
    let (handle, view) = open_view(cx, dirs(&tmp));
    // Already dark before the first draw.
    cx.update(|cx| assert_eq!(Theme::global(cx).mode, ThemeMode::Dark));
    cx.update_window(handle.into(), |_, window, cx| {
        view.update(cx, |v, cx| v.set_theme(ThemePreference::Light, window, cx));
    })
    .unwrap();
    cx.update(|cx| assert_eq!(Theme::global(cx).mode, ThemeMode::Light));
}

#[gpui_kit::test]
fn the_motion_preference_applies_at_start_on_change_and_is_kept(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut prefs = Preferences::default();
    prefs.motion = MotionPreference::Still;
    std::fs::create_dir_all(tmp.path().join("config")).unwrap();
    prefs.save(&tmp.path().join("config")).unwrap();
    let (_handle, view) = open_view(cx, dirs(&tmp));
    // Already reduced before the first draw.
    cx.update(|cx| assert!(cx.reduce_motion()));
    cx.update(|cx| {
        view.update(cx, |v, cx| v.set_motion(MotionPreference::System, cx));
        assert_eq!(
            Preferences::load(&tmp.path().join("config")).motion,
            MotionPreference::System
        );
        view.update(cx, |v, cx| v.set_motion(MotionPreference::Still, cx));
        assert!(cx.reduce_motion());
        assert_eq!(view.read(cx).session.motion(), MotionPreference::Still);
        assert_eq!(
            Preferences::load(&tmp.path().join("config")).motion,
            MotionPreference::Still
        );
    });
}

#[gpui_kit::test]
fn the_system_theme_is_followed_only_when_chosen(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (handle, view) = open_view(cx, dirs(&tmp));
    fn change(
        cx: &mut TestAppContext,
        handle: gpui_kit::WindowHandle<Root>,
        view: &gpui_kit::Entity<AppView>,
        preference: ThemePreference,
        appearance: WindowAppearance,
    ) {
        cx.update_window(handle.into(), |_, window, cx| {
            view.update(cx, |v, cx| {
                v.set_theme(preference, window, cx);
                v.system_appearance_changed(appearance, cx);
            });
        })
        .unwrap();
    }
    change(
        cx,
        handle,
        &view,
        ThemePreference::System,
        WindowAppearance::Dark,
    );
    cx.update(|cx| assert_eq!(Theme::global(cx).mode, ThemeMode::Dark));
    change(
        cx,
        handle,
        &view,
        ThemePreference::Light,
        WindowAppearance::Dark,
    );
    cx.update(|cx| assert_eq!(Theme::global(cx).mode, ThemeMode::Light));
    change(
        cx,
        handle,
        &view,
        ThemePreference::Dark,
        WindowAppearance::Light,
    );
    cx.update(|cx| assert_eq!(Theme::global(cx).mode, ThemeMode::Dark));
}
