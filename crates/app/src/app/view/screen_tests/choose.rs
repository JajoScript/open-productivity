// SPDX-License-Identifier: GPL-3.0-or-later

//! The screen that asks which version to keep: what it says, what each control does, and
//! that it fits at every size with few versions and with many.

use open_productivity_core::{Preferences, Weekday};

use super::sync::{SECOND, Spy, launch};
use super::*;
use crate::testing::{Machine, diverged, machine, many_diverged};

/// The app on the computer `a` of `diverged`, which asks about its own version and b's.
fn asked_two<'a>(
    cx: &'a mut TestAppContext,
    tmp: &tempfile::TempDir,
    locale: &str,
    window: (f32, f32),
    spy: &Spy,
) -> (Started<'a>, Machine, Machine, PathBuf) {
    let (a, b, root) = diverged(tmp.path());
    let app = launch(cx, a.dirs.clone(), locale, spy, window);
    (app, a, b, root)
}

/// The app on a computer that never had the workspace, asked about `names`' versions.
fn asked_many<'a>(
    cx: &'a mut TestAppContext,
    tmp: &tempfile::TempDir,
    locale: &str,
    window: (f32, f32),
    names: &[&str],
    spy: &Spy,
) -> Started<'a> {
    let (_machines, root) = many_diverged(tmp.path(), names);
    let new = machine(tmp.path(), "newcomer");
    let mut app = launch(cx, new.dirs.clone(), locale, spy, window);
    app.choose(false, &root);
    app
}

fn shown_versions(app: &mut Started) -> Vec<open_productivity_core::Version> {
    app.view.read_with(app.cx, |v, _| match &v.session.screen {
        Screen::Conflict(screen) => screen.versions.clone(),
        _ => panic!("the conflict is not on screen"),
    })
}

#[gpui_kit::test]
fn the_conflict_says_what_happened_and_offers_each_version_and_a_way_out(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, _a, _b, _root) = asked_two(cx, &tmp, locale, BIG, &Spy::default());
        assert_eq!(app.label("conflict-title"), text::conflict_title(language));
        let versions = shown_versions(&mut app);
        assert_eq!(versions.len(), 2);
        app.cx.update(|window, _| {
            assert!(window.find("conflict-body").visible());
            // Not the workspace, not the welcome, not waiting.
            for gone in ["create", "nav-home", "change", "opening", "resolving"] {
                assert!(window.try_find(gone).is_none(), "{gone}");
            }
        });
        for (index, version) in versions.iter().enumerate() {
            assert_eq!(app.label(("version-name", index)), version.device.name);
            app.cx.update(|window, _| {
                // "This computer" marks the local version and no other.
                assert_eq!(
                    window.try_find(("version-here", index)).is_some(),
                    version.local
                );
                // The button names the computer, and none is chosen or focused.
                let button = window.find(("use-version", index));
                assert_eq!(
                    button.label().unwrap(),
                    text::use_version_of(language, &version.device.name, version.local)
                );
                assert_ne!(button.focused(), Some(true));
                assert_ne!(button.disabled(), Some(true));
                assert_ne!(button.checked(), Some(true));
            });
            let when = app.label(("version-when", index));
            assert!(when.starts_with(match language {
                Language::Es => "Último cambio: ",
                Language::En => "Last change: ",
            }));
        }
        assert_eq!(app.label("cancel-conflict"), text::cancel(language));
        // Nothing was loaded yet.
        assert_eq!(app.weekday(), Weekday::Monday);
    }
}

#[gpui_kit::test]
fn a_version_is_chosen_with_the_keyboard_and_the_workspace_opens(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, a, _b, root) = asked_two(cx, &tmp, "es", BIG, &Spy::default());
    let versions = shown_versions(&mut app);
    let other = versions.iter().position(|v| !v.local).unwrap();
    tab_to(&mut app, ("use-version", other));
    app.press("enter");
    app.cx.run_until_parked();
    app.frame();
    assert!(app.in_workspace());
    app.cx.update(|window, _| {
        assert_eq!(window.find("workspace-name").label().unwrap(), "Shared");
        assert!(window.try_find("conflict-title").is_none());
    });
    assert_eq!(app.weekday(), Weekday::Thursday);
    assert_eq!(Preferences::load(&a.dirs.config).last_workspace, Some(root));
}

#[gpui_kit::test]
fn the_local_version_can_be_chosen_with_the_pointer(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, _a, _b, _root) = asked_two(cx, &tmp, "en-US", BIG, &Spy::default());
    let versions = shown_versions(&mut app);
    let local = versions.iter().position(|v| v.local).unwrap();
    app.click(("use-version", local));
    app.cx.run_until_parked();
    app.frame();
    assert!(app.in_workspace());
    assert_eq!(app.weekday(), Weekday::Wednesday);
}

#[gpui_kit::test]
fn while_the_version_loads_nothing_can_be_pressed_and_it_says_so(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let spy = Spy::default();
    Spy::set(&spy.resolve_ms, SECOND * 2);
    let (mut app, _a, _b, _root) = asked_two(cx, &tmp, "es", BIG, &spy);
    app.click(("use-version", 0_usize));
    app.cx.run_until_parked();
    app.frame();
    app.cx.update(|window, _| {
        assert_eq!(
            window.find("resolving").label().unwrap(),
            text::resolving(Language::Es)
        );
        for id in [
            ElementId::from(("use-version", 0_usize)),
            ElementId::from(("use-version", 1_usize)),
            ElementId::from("cancel-conflict"),
        ] {
            assert_eq!(window.find(id.clone()).disabled(), Some(true), "{id:?}");
        }
    });
    // Pressing them does nothing.
    app.click(("use-version", 1_usize));
    app.click("cancel-conflict");
    app.cx.run_until_parked();
    assert!(!app.on_welcome() && !app.in_workspace());
    app.pass(SECOND * 2);
    assert!(app.in_workspace());
}

#[gpui_kit::test]
fn cancelling_goes_back_to_the_welcome_and_changes_nothing(cx: &mut TestAppContext) {
    for with_keyboard in [false, true] {
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, a, _b, root) = asked_two(cx, &tmp, "es", BIG, &Spy::default());
        let before = shown_versions(&mut app);
        if with_keyboard {
            tab_to(&mut app, "cancel-conflict");
            app.press("space");
        } else {
            app.click("cancel-conflict");
        }
        app.frame();
        assert!(app.on_welcome() && app.present("create"));
        assert!(!app.present("notice"));
        // The same question later, with the same versions, and nothing backed up.
        app.choose(false, &root);
        assert_eq!(shown_versions(&mut app), before);
        let backups = a.dirs.data.join("workspaces");
        for entry in std::fs::read_dir(backups).unwrap() {
            assert!(!entry.unwrap().path().join("backups").exists());
        }
    }
}

#[gpui_kit::test]
fn the_notice_of_an_ignored_copy_is_on_the_conflict_screen(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        let (a, _b, root) = diverged(tmp.path());
        let stray = machine(tmp.path(), "stray").device.id;
        std::fs::write(root.join("data").join(format!("{stray}.db")), b"nope").unwrap();
        let mut app = launch(cx, a.dirs.clone(), locale, &Spy::default(), BIG);
        assert_eq!(app.label("conflict-title"), text::conflict_title(language));
        let notice = app.label("notice");
        assert!(notice.contains(&format!("data/{stray}.db")), "{notice}");
        app.cx
            .update(|window, _| assert!(window.find("notice").visible()));
    }
}

// ---------------------------------------------------------------------------------------
// Sizes

fn tab_to(app: &mut Started, id: impl Into<ElementId> + Clone) {
    for _ in 0..40 {
        if app.cx.update(|window, _| window.find(id.clone()).focused()) == Some(true) {
            return;
        }
        app.press("tab");
    }
    panic!("Tab never reached the control");
}

/// Names that are long, and one with no spaces at all.
fn long_names() -> Vec<String> {
    vec![
        "Estación de trabajo del estudio de arquitectura".to_string(),
        "X".repeat(60),
        "Portátil".to_string(),
        "Un nombre de equipo largo con varias palabras que no cabe en una sola línea".to_string(),
        "d".to_string(),
        "Y".repeat(90),
    ]
}

/// The head and the foot stay where they are, the versions scroll between them, and every
/// version, whole, can be brought into view.
fn assert_conflict_fits(app: &mut Started, count: usize, window: (f32, f32), what: &str) {
    let (width, height) = (px(window.0), px(window.1));
    app.cx.update(|win, cx| {
        win.draw(cx).clear(cx);
        let viewport = win.find("versions").bounds();
        let title = win.find("conflict-title").bounds();
        let body = win.find("conflict-body").bounds();
        let cancel = win.find("cancel-conflict").bounds();
        for (name, b) in [("title", title), ("body", body), ("cancel", cancel)] {
            assert!(
                b.left() >= px(-0.5) && b.right() <= width + px(0.5),
                "{what}: {name} {b:?}"
            );
            assert!(b.size.height > px(0.), "{what}: {name} is empty");
        }
        assert!(
            body.bottom() <= viewport.top() + px(1.),
            "{what}: head over the list"
        );
        assert!(
            cancel.top() >= viewport.bottom() - px(1.),
            "{what}: foot under the list"
        );
        assert!(
            cancel.bottom() <= height + px(0.5),
            "{what}: way out cut off"
        );
        assert!(
            viewport.size.height >= px(110.),
            "{what}: no room for a version: {viewport:?}"
        );

        for index in 0..count {
            // From the top, down until the button is inside the list.
            win.scroll(
                "versions",
                ScrollDelta::Pixels(point(px(0.), px(100_000.))),
                cx,
            );
            win.draw(cx).clear(cx);
            let mut reached = None;
            for _ in 0..120 {
                let button = win.find(("use-version", index)).bounds();
                let row = win.find(("version", index)).bounds();
                if row.top() >= viewport.top() - px(0.5)
                    && row.bottom() <= viewport.bottom() + px(0.5)
                    || button.top() >= viewport.top() - px(0.5)
                        && button.bottom() <= viewport.bottom() + px(0.5)
                {
                    reached = Some((button, row));
                    break;
                }
                win.scroll("versions", ScrollDelta::Pixels(point(px(0.), px(-40.))), cx);
                win.draw(cx).clear(cx);
            }
            let (button, _row) =
                reached.unwrap_or_else(|| panic!("{what}: version {index} cannot be reached"));
            let name = win.find(("version-name", index)).bounds();
            let when = win.find(("version-when", index)).bounds();
            for (n, b) in [("name", name), ("when", when), ("button", button)] {
                assert!(
                    b.left() >= px(-0.5) && b.right() <= width + px(0.5),
                    "{what}: version {index} {n} sticks out: {b:?}"
                );
                assert!(
                    b.size.height > px(0.),
                    "{what}: version {index} {n} is empty"
                );
            }
            assert!(
                !overlaps(name, button),
                "{what}: {index}: name on the button"
            );
            assert!(
                !overlaps(when, button),
                "{what}: {index}: date on the button"
            );
            assert!(!overlaps(name, when), "{what}: {index}: name on the date");
            assert!(button.size.width >= px(100.));
        }
    });
}

#[gpui_kit::test]
fn the_conflict_fits_at_the_three_sizes_in_both_languages_with_two_versions(
    cx: &mut TestAppContext,
) {
    for (locale, _) in [("es", Language::Es), ("en-US", Language::En)] {
        for window in [BIG, MEDIUM, SMALL] {
            let tmp = tempfile::tempdir().unwrap();
            let (mut app, _a, _b, _root) = asked_two(cx, &tmp, locale, window, &Spy::default());
            assert_conflict_fits(
                &mut app,
                2,
                window,
                &format!("2 versions {locale} {window:?}"),
            );
        }
    }
}

#[gpui_kit::test]
fn the_conflict_fits_with_six_versions_and_long_names(cx: &mut TestAppContext) {
    let names = long_names();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    for (locale, _) in [("es", Language::Es), ("en-US", Language::En)] {
        for window in [BIG, MEDIUM, SMALL] {
            let tmp = tempfile::tempdir().unwrap();
            let mut app = asked_many(cx, &tmp, locale, window, &names, &Spy::default());
            assert_eq!(shown_versions(&mut app).len(), 6);
            assert_conflict_fits(
                &mut app,
                6,
                window,
                &format!("6 versions {locale} {window:?}"),
            );
        }
    }
}

#[gpui_kit::test]
fn the_keyboard_reaches_every_version_and_shows_it(cx: &mut TestAppContext) {
    let names = long_names();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let tmp = tempfile::tempdir().unwrap();
    let mut app = asked_many(cx, &tmp, "es", SMALL, &names, &Spy::default());
    for index in 0..6_usize {
        tab_to(&mut app, ("use-version", index));
        app.frame();
        app.cx.update(|win, _| {
            let viewport = win.find("versions").bounds();
            let button = win.find(("use-version", index)).bounds();
            assert!(
                button.top() >= viewport.top() - px(0.5)
                    && button.bottom() <= viewport.bottom() + px(0.5),
                "version {index} has the focus but is not in view: {button:?} in {viewport:?}"
            );
        });
    }
    // The way out comes after the versions, and going back shows the first one again.
    tab_to(&mut app, "cancel-conflict");
    for _ in 0..6 {
        app.press("shift-tab");
    }
    app.frame();
    app.cx.update(|win, _| {
        let viewport = win.find("versions").bounds();
        let button = win.find(("use-version", 0_usize)).bounds();
        assert_eq!(win.find(("use-version", 0_usize)).focused(), Some(true));
        assert!(
            button.top() >= viewport.top() - px(0.5),
            "{button:?} in {viewport:?}"
        );
    });
}
