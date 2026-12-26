// SPDX-License-Identifier: GPL-3.0-or-later

//! The workspaces opened before, on the welcome: what each row says, that it fits where the
//! window is small, how it is opened and taken off the list with the keyboard and the
//! pointer, and that going from one workspace to another keeps the data of each.

use std::fs;

use open_productivity_core::Preferences;

use super::sync::{SECOND, Spy, launch};
use super::*;
use crate::testing::{machine, open_on};

const NAMES: [&str; 5] = ["First", "Second", "Third", "Fourth", "Fifth"];

/// The folder of a workspace. A long one has a long name and a long folder over it.
fn root_of(tmp: &tempfile::TempDir, name: &str, long: bool) -> PathBuf {
    let ws = tmp.path().join("ws");
    if long {
        ws.join("a-folder-with-a-very-long-name")
            .join(format!("{name}-{}", "n".repeat(50 - name.len())))
    } else {
        ws.join(name)
    }
}

/// The folders of `count` workspaces, made in order: the last is the most recent.
fn make(tmp: &tempfile::TempDir, count: usize, long: bool) -> (Dirs, Vec<PathBuf>) {
    let dirs = dirs(tmp);
    let roots: Vec<PathBuf> = NAMES[..count]
        .iter()
        .map(|name| root_of(tmp, name, long))
        .collect();
    for root in &roots {
        Session::start(dirs.clone(), None).create(root);
    }
    (dirs, roots)
}

/// The welcome of an application that knows `count` workspaces: it starts in the last one
/// and comes back.
fn on_welcome<'a>(
    cx: &'a mut TestAppContext,
    tmp: &tempfile::TempDir,
    locale: &str,
    window: (f32, f32),
    count: usize,
    long: bool,
    spy: &Spy,
) -> (Started<'a>, Vec<PathBuf>) {
    let (dirs, roots) = make(tmp, count, long);
    let mut app = launch(cx, dirs, locale, spy, window);
    if count > 0 {
        assert!(app.in_workspace());
        leave(&mut app);
    }
    assert!(app.on_welcome());
    (app, roots)
}

fn row(i: usize) -> ElementId {
    ("recent", i).into()
}
fn forget(i: usize) -> ElementId {
    ("recent-forget", i).into()
}
fn name_of(i: usize) -> ElementId {
    ("recent-name", i).into()
}
fn path_of(i: usize) -> ElementId {
    ("recent-path", i).into()
}
fn missing_of(i: usize) -> ElementId {
    ("recent-missing", i).into()
}
fn head_of(i: usize) -> ElementId {
    ("recent-path-head", i).into()
}
fn tail_of(i: usize) -> ElementId {
    ("recent-path-tail", i).into()
}

/// Goes back to the welcome, as the button of Home does, which a small window may not show.
fn leave(app: &mut Started) {
    app.view.update(app.cx, |v, cx| v.leave_workspace(cx));
    app.cx.run_until_parked();
    app.frame();
}

/// What is around the rows: the rows themselves may be cut by the list, which scrolls.
const AROUND: [&str; 4] = ["create", "open", "recent-title", "recent-list"];

/// Low and narrow windows, where everything goes one over the other, and the smallest one.
const STACKED: [(f32, f32); 4] = [(600., 500.), (480., 800.), (1200., 520.), SMALL];

/// Turns the wheel over `id`, downwards if `by` is negative.
fn wheel(app: &mut Started, id: &'static str, by: f32) {
    app.cx.update(|win, cx| {
        win.scroll(id, ScrollDelta::Pixels(point(px(0.), px(by))), cx);
    });
    app.frame();
}

fn bounds(app: &mut Started, id: impl Into<ElementId>) -> Bounds<Pixels> {
    let id = id.into();
    app.cx.update(|win, _| win.find(id).bounds())
}

/// Scrolls the welcome with the wheel until `id` is on screen.
fn reveal(app: &mut Started, id: ElementId) {
    for _ in 0..20 {
        let seen = app.cx.update(|win, _| win.find(id.clone()).visible());
        if seen {
            return;
        }
        app.cx.update(|win, cx| {
            win.scroll("welcome", ScrollDelta::Pixels(point(px(0.), px(-120.))), cx)
        });
        app.frame();
    }
    panic!("could not bring {id:?} into view");
}

fn open_name(app: &mut Started) -> String {
    app.view.read_with(app.cx, |v, _| match &v.session.screen {
        Screen::Workspace(ws) => ws.name.clone(),
        _ => panic!("no workspace is open"),
    })
}

fn listed(app: &mut Started) -> Vec<String> {
    app.view.read_with(app.cx, |v, _| {
        v.session
            .recent_workspaces()
            .iter()
            .map(|r| r.name.clone())
            .collect()
    })
}

fn focused(app: &mut Started, id: impl Into<ElementId>) -> bool {
    let id = id.into();
    app.cx
        .update(|window, _| window.find(id).focused() == Some(true))
}

fn tab_to(app: &mut Started, id: impl Into<ElementId> + Clone) {
    for _ in 0..40 {
        if focused(app, id.clone()) {
            return;
        }
        app.press("tab");
    }
    panic!("Tab never reached the control");
}

// ---------------------------------------------------------------------------------------
// What it says

#[gpui_kit::test]
fn without_recent_workspaces_the_cell_is_as_it_was(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = start(cx, &tmp, "es", None, window_size_of(BIG));
    assert!(!app.present("recent-list"));
    assert!(!app.present("recent-title"));
    assert!(app.present("welcome-side"));
}

#[gpui_kit::test]
fn each_row_has_the_name_the_whole_path_and_a_button_to_take_it_off(cx: &mut TestAppContext) {
    for (locale, l) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, roots) = on_welcome(cx, &tmp, locale, BIG, 3, false, &Spy::default());
        assert_eq!(app.label("recent-title"), text::recent_title(l));
        assert_eq!(app.label("recent-list"), text::recent_list(l));
        // The latest first.
        assert_eq!(listed(&mut app), ["Third", "Second", "First"]);
        for (index, (name, root)) in ["Third", "Second", "First"]
            .iter()
            .zip([2, 1, 0])
            .enumerate()
        {
            let path = roots[root].display().to_string();
            assert_eq!(
                app.label(row(index)),
                text::recent_open(l, name, &path, false, index)
            );
            assert_eq!(app.label(forget(index)), text::recent_forget(l, name));
        }
        app.cx.update(|window, _| {
            let tops: Vec<_> = (0..3).map(|i| window.find(row(i)).bounds().top()).collect();
            assert!(tops.windows(2).all(|pair| pair[0] < pair[1]), "{tops:?}");
            // The name is over the path.
            let name = window.find(name_of(0)).bounds();
            let path = window.find(path_of(0)).bounds();
            assert!(name.bottom() <= path.top() + px(1.));
        });
        app.cx.simulate_accessibility_activation();
        for _ in 0..6 {
            app.pass(Duration::from_millis(84));
        }
        let tree = a11y_tree(&mut app);
        assert_in_tree(&tree, &[text::recent_title(l)], "welcome");
    }
}

#[gpui_kit::test]
fn a_screen_reader_is_given_every_row_and_every_button(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, roots) = on_welcome(cx, &tmp, "en-US", BIG, 2, false, &Spy::default());
    app.cx.simulate_accessibility_activation();
    for _ in 0..6 {
        app.pass(Duration::from_millis(84));
    }
    let l = Language::En;
    let tree = a11y_tree(&mut app);
    // The tree is JSON: the backslashes of a Windows path come escaped.
    let path = |i: usize| roots[i].display().to_string().replace('\\', "\\\\");
    assert_in_tree(
        &tree,
        &[
            &text::recent_open(l, "Second", &path(1), false, 0),
            &text::recent_open(l, "First", &path(0), false, 1),
            &text::recent_forget(l, "Second"),
            &text::recent_forget(l, "First"),
            text::recent_list(l),
        ],
        "recent",
    );
}

// ---------------------------------------------------------------------------------------
// Sizes

/// The row of every workspace is whole, its path ends in view and nothing is out of reach.
fn assert_list_fits(app: &mut Started, count: usize, window: (f32, f32), what: &str) {
    assert_laid_out(app, "welcome", &ids(&AROUND), window, what);
    app.cx.update(|win, _| {
        let list = win.find("recent-list").bounds();
        assert!(
            win.find("recent-title").bounds().bottom() <= list.top(),
            "{what}: the title is under the list"
        );
        for index in 0..count {
            let row = win.find(row(index)).bounds();
            let forget = win.find(forget(index)).bounds();
            assert!(row.size.height >= px(44.), "{what}: {row:?}");
            assert!(
                row.right() <= forget.left() + px(1.),
                "{what}: {row:?} {forget:?}"
            );
            assert!(
                row.left() >= list.left() - px(1.) && forget.right() <= list.right() + px(1.),
                "{what}: row {index} {row:?} {forget:?} out of {list:?}"
            );
            let name = win.find(name_of(index)).bounds();
            // A folder that is gone says so where the path would be.
            if win.try_find(path_of(index)).is_none() {
                let gone = win.find(missing_of(index)).bounds();
                assert!(
                    gone.right() <= row.right() + px(1.) && name.bottom() <= gone.top() + px(1.),
                    "{what}: {gone:?} {row:?}"
                );
                continue;
            }
            let path = win.find(path_of(index)).bounds();
            let tail = win.find(tail_of(index)).bounds();
            for part in [name, path, tail] {
                assert!(
                    part.left() >= row.left() && part.right() <= row.right() + px(1.),
                    "{what}: row {index}: {part:?} out of {row:?}"
                );
            }
            // The end of the path is the one that is seen whole.
            assert!(tail.right() <= path.right() + px(1.), "{what}: {tail:?}");
            assert!(
                path.size.height < px(24.),
                "{what}: the path is one line, {path:?}"
            );
            assert!(name.bottom() <= path.top() + px(1.), "{what}: row {index}");
        }
    });
    reveal(app, "recent-list".into());
    // A list with room for all its rows leaves the wheel to the page.
    let list = bounds(app, "recent-list");
    if bounds(app, row(count - 1)).bottom() > list.bottom() {
        wheel(app, "recent-list", -100_000.);
        let last = bounds(app, row(count - 1));
        assert!(last.bottom() <= list.bottom() + px(1.), "{what}: {last:?}");
        wheel(app, "recent-list", 100_000.);
    }
}

#[gpui_kit::test]
fn the_list_fits_at_the_three_sizes_in_both_languages_with_one_and_five_rows(
    cx: &mut TestAppContext,
) {
    for locale in ["es", "en-US"] {
        for window in [BIG, MEDIUM, SMALL] {
            for (count, long) in [(1, false), (5, false), (1, true), (5, true)] {
                let tmp = tempfile::tempdir().unwrap();
                let (mut app, _) =
                    on_welcome(cx, &tmp, locale, window, count, long, &Spy::default());
                let what = format!("{locale} {window:?} rows={count} long={long}");
                assert_list_fits(&mut app, count, window, &what);
            }
        }
    }
}

#[gpui_kit::test]
fn a_long_path_is_cut_before_its_last_folder_and_says_all_of_it(cx: &mut TestAppContext) {
    for window in [BIG, SMALL] {
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, roots) = on_welcome(cx, &tmp, "es", window, 1, true, &Spy::default());
        let path = roots[0].display().to_string();
        assert!(app.label(row(0)).contains(&path));
        app.cx.update(|win, _| {
            let (head, tail) = (win.find(head_of(0)).bounds(), win.find(tail_of(0)).bounds());
            // The part that gives way is narrower than its text would be, and the end
            // follows it with no gap.
            assert!(head.size.width > px(0.), "{window:?}");
            assert!((f32::from(tail.left()) - f32::from(head.right())).abs() < 1.5);
            let row = win.find(row(0)).bounds();
            assert!(tail.right() <= row.right(), "{window:?}");
        });
        assert_list_fits(&mut app, 1, window, "one long path");
    }
}

#[gpui_kit::test]
fn the_list_fits_with_a_notice_and_with_the_typed_path(cx: &mut TestAppContext) {
    for locale in ["es", "en-US"] {
        for window in [BIG, MEDIUM, SMALL] {
            let tmp = tempfile::tempdir().unwrap();
            let (mut app, _) = on_welcome(cx, &tmp, locale, window, 5, true, &Spy::default());
            let what = format!("{locale} {window:?}");
            app.view.update(app.cx, |v, cx| {
                v.apply_choice(false, tmp.path().join("nothing-here"), cx);
            });
            app.cx.run_until_parked();
            app.frame();
            assert!(app.present("notice"), "{what}");
            let mut ids = ids(&AROUND);
            ids.push("notice".into());
            assert_laid_out(&mut app, "welcome", &ids, window, &format!("{what} notice"));
            app.view.update(app.cx, |v, cx| {
                v.picker_failed(false, "no portal");
                cx.notify();
            });
            app.cx.run_until_parked();
            app.frame();
            ids.extend(self::ids(&["path", "path-submit"]));
            assert_laid_out(
                &mut app,
                "welcome",
                &ids,
                window,
                &format!("{what} notice and typed path"),
            );
            app.cx.update(|win, _| {
                // What is shown first is above what comes after it.
                let notice = win.find("notice").bounds();
                let path = win.find("path").bounds();
                let title = win.find("recent-title").bounds();
                assert!(notice.bottom() <= path.top(), "{what}");
                assert!(path.bottom() <= title.top(), "{what}");
            });
            assert_list_fits(&mut app, 5, window, &format!("{what} everything"));
        }
    }
}

#[gpui_kit::test]
fn the_length_of_the_list_moves_neither_the_buttons_nor_the_right_side(cx: &mut TestAppContext) {
    for window in [BIG, MEDIUM, SMALL] {
        let mut seen = Vec::new();
        for count in [1, 5] {
            let tmp = tempfile::tempdir().unwrap();
            let (app, _) = on_welcome(cx, &tmp, "es", window, count, true, &Spy::default());
            seen.push(app.cx.update(|win, _| {
                ["create", "open", "python", "logo", "welcome-body"].map(|id| win.find(id).bounds())
            }));
        }
        if window == SMALL {
            // Stacked, the logotype and Python come after the list.
            assert_eq!(seen[0][..2], seen[1][..2], "{window:?}");
        } else {
            assert_eq!(seen[0], seen[1], "{window:?}");
        }
    }
}

#[gpui_kit::test]
fn the_list_scrolls_on_its_own_and_nothing_else_moves(cx: &mut TestAppContext) {
    for window in [(800., 600.), (1200., 600.), (1200., 520.), SMALL] {
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, _) = on_welcome(cx, &tmp, "es", window, 5, true, &Spy::default());
        let still = ["create", "open", "recent-title", "python", "logo"];
        let before = still.map(|id| bounds(&mut app, id));
        let list = bounds(&mut app, "recent-list");
        assert!(
            bounds(&mut app, row(4)).bottom() > list.bottom(),
            "{window:?}: the five rows fit, there is nothing to scroll"
        );
        let first = bounds(&mut app, row(0)).top();
        wheel(&mut app, "recent-list", -120.);
        assert!(bounds(&mut app, row(0)).top() < first, "{window:?}");
        assert_eq!(before, still.map(|id| bounds(&mut app, id)), "{window:?}");
    }
}

#[gpui_kit::test]
fn low_and_narrow_windows_stack_and_show_a_row_without_scrolling(cx: &mut TestAppContext) {
    for locale in ["es", "en-US"] {
        for window in STACKED {
            let tmp = tempfile::tempdir().unwrap();
            let (mut app, _) = on_welcome(cx, &tmp, locale, window, 5, false, &Spy::default());
            let what = format!("{locale} {window:?}");
            let (create, open) = (bounds(&mut app, "create"), bounds(&mut app, "open"));
            assert!(!overlaps(create, open), "{what}");
            let list = bounds(&mut app, "recent-list");
            let first = bounds(&mut app, row(0));
            assert!(
                first.bottom() <= list.bottom() + px(1.) && list.bottom() <= px(window.1),
                "{what}: {first:?} {list:?}"
            );
            // One over the other: actions, list, logotype, Python.
            let logo = bounds(&mut app, "logo");
            assert!(create.bottom() <= list.top(), "{what}");
            assert!(list.bottom() <= logo.top(), "{what}: {list:?} {logo:?}");
            assert!(
                bounds(&mut app, "welcome-body").bottom() <= bounds(&mut app, "python").top(),
                "{what}"
            );
            assert_list_fits(&mut app, 5, window, &what);
            assert_laid_out(
                &mut app,
                "welcome",
                &ids(&["logo", "welcome-body", "python"]),
                window,
                &what,
            );
        }
    }
}

#[gpui_kit::test]
fn side_by_side_the_logotype_and_python_are_right_of_the_list(cx: &mut TestAppContext) {
    for window in [BIG, MEDIUM] {
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, _) = on_welcome(cx, &tmp, "es", window, 4, false, &Spy::default());
        let left = bounds(&mut app, "welcome");
        assert!((f32::from(left.size.width) - (window.0 * 0.48).round()).abs() < 1.);
        for id in ["logo", "welcome-body", "python"] {
            let b = bounds(&mut app, id);
            assert!(
                b.left() >= left.right() && b.right() <= px(window.0),
                "{id}: {b:?}"
            );
            assert!(b.bottom() <= px(window.1), "{id}: {b:?}");
        }
        assert!(bounds(&mut app, "welcome-body").bottom() <= bounds(&mut app, "python").top());
    }
}

#[gpui_kit::test]
fn the_title_of_the_list_says_how_many_workspaces_it_has(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, _) = on_welcome(cx, &tmp, "es", BIG, 2, false, &Spy::default());
    assert_eq!(app.label("recent-count"), "2 workspaces");
    app.click(forget(0));
    app.frame();
    assert_eq!(app.label("recent-count"), "1 workspace");
}

/// In a low window the list goes under the buttons: it shows without scrolling the page.
#[gpui_kit::test]
fn the_first_row_is_seen_without_scrolling(cx: &mut TestAppContext) {
    for window in [BIG, MEDIUM, SMALL] {
        let tmp = tempfile::tempdir().unwrap();
        let (app, _) = on_welcome(cx, &tmp, "es", window, 5, false, &Spy::default());
        app.cx.update(|win, _| {
            let row = win.find(row(0)).bounds();
            assert!(row.bottom() <= px(window.1), "{window:?}: {row:?}");
            let logo = win.find("logo").bounds();
            let body = win.find("welcome-body").bounds();
            assert!(logo.bottom() <= body.top(), "{window:?}: {logo:?} {body:?}");
        });
    }
}

// ---------------------------------------------------------------------------------------
// Opening

#[gpui_kit::test]
fn a_row_opens_its_workspace_with_the_pointer_enter_and_space(cx: &mut TestAppContext) {
    for how in ["pointer", "enter", "space"] {
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, _) = on_welcome(cx, &tmp, "es", BIG, 3, false, &Spy::default());
        assert_eq!(listed(&mut app), ["Third", "Second", "First"]);
        match how {
            "pointer" => {
                reveal(&mut app, row(2));
                app.click(row(2));
            }
            key => {
                tab_to(&mut app, row(2));
                app.press(key);
            }
        }
        app.cx.run_until_parked();
        app.frame();
        assert!(app.in_workspace(), "{how}");
        assert_eq!(open_name(&mut app), "First", "{how}");
        // It is the latest now, and what is kept for the next start.
        assert_eq!(listed(&mut app), ["First", "Third", "Second"], "{how}");
        let saved = Preferences::load(&dirs(&tmp).config);
        assert_eq!(saved.last_workspace, Some(root_of(&tmp, "First", false)));
        assert_eq!(saved.recent_workspaces().len(), 3);
    }
}

#[gpui_kit::test]
fn tab_goes_row_by_row_and_each_button_is_a_stop(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, _) = on_welcome(cx, &tmp, "es", BIG, 2, false, &Spy::default());
    tab_to(&mut app, row(0));
    app.press("tab");
    assert!(focused(&mut app, forget(0)));
    app.press("tab");
    assert!(focused(&mut app, row(1)));
    app.press("tab");
    assert!(focused(&mut app, forget(1)));
    app.press("shift-tab");
    app.press("shift-tab");
    app.frame();
    assert!(focused(&mut app, forget(0)));
    app.press("shift-tab");
    app.frame();
    assert!(focused(&mut app, row(0)));
    // The keyboard shows where it is.
    app.cx
        .update(|window, _| assert!(window.within(row(0)).try_find("focus-line").is_some()));
}

#[gpui_kit::test]
fn a_folder_that_is_gone_warns_keeps_its_row_and_can_be_taken_off(cx: &mut TestAppContext) {
    for locale in ["es", "en-US"] {
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, roots) = on_welcome(cx, &tmp, locale, BIG, 3, false, &Spy::default());
        fs::remove_dir_all(&roots[1]).unwrap();
        // Nobody looked for it when the list was drawn.
        assert_eq!(listed(&mut app), ["Third", "Second", "First"]);
        assert!(!app.present("notice"));

        app.click(row(1));
        app.cx.run_until_parked();
        app.frame();
        assert!(app.on_welcome());
        assert!(app.present("notice"));
        let said = app.label("notice");
        assert!(said.contains(&roots[1].display().to_string()), "{said}");
        assert_eq!(listed(&mut app), ["Third", "Second", "First"]);
        assert!(app.present(row(1)));
        assert_list_fits(&mut app, 3, BIG, "folder gone");

        // It can be taken off by hand, and the others stay.
        app.click(forget(1));
        app.frame();
        assert_eq!(listed(&mut app), ["Third", "First"]);
        let saved = Preferences::load(&dirs(&tmp).config);
        assert_eq!(saved.recent_workspaces().len(), 2);
    }
}

// ---------------------------------------------------------------------------------------
// Taking one off

#[gpui_kit::test]
fn taking_one_off_with_the_pointer_keeps_the_folder_and_the_others(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, roots) = on_welcome(cx, &tmp, "es", BIG, 3, false, &Spy::default());
    app.click(forget(1));
    app.frame();
    assert_eq!(listed(&mut app), ["Third", "First"]);
    assert!(
        roots.iter().all(|root| root.join("workspace.json").exists()
            || root.read_dir().unwrap().next().is_some())
    );
    assert!(roots[1].exists());
    let saved = Preferences::load(&dirs(&tmp).config);
    let names: Vec<_> = saved.recent_workspaces().iter().map(|r| &r.name).collect();
    assert_eq!(names, ["Third", "First"]);
    // The row that was below takes its place, and the screen still fits.
    assert!(app.label(row(1)).contains("First"));
    assert!(!app.present(row(2)));
    assert_list_fits(&mut app, 2, BIG, "after");
}

#[gpui_kit::test]
fn taking_one_off_with_the_keyboard_moves_the_focus_to_a_neighbour(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, _) = on_welcome(cx, &tmp, "es", BIG, 3, false, &Spy::default());

    // In the middle: the row that takes its place.
    tab_to(&mut app, forget(1));
    app.press("enter");
    app.frame();
    assert_eq!(listed(&mut app), ["Third", "First"]);
    assert!(focused(&mut app, row(1)));
    assert!(app.label(row(1)).contains("First"));

    // The last one: the one before it.
    tab_to(&mut app, forget(1));
    app.press("space");
    app.frame();
    assert_eq!(listed(&mut app), ["Third"]);
    assert!(focused(&mut app, row(0)));

    // The only one: Create workspace, and the list is gone.
    tab_to(&mut app, forget(0));
    app.press("enter");
    app.frame();
    assert!(listed(&mut app).is_empty());
    assert!(focused(&mut app, "create"));
    assert!(!app.present("recent-list"));
    assert!(!app.present("recent-title"));
    // Still the welcome, with its buttons.
    assert_laid_out(&mut app, "welcome", &ids(&["create", "open"]), BIG, "empty");
}

#[gpui_kit::test]
fn the_first_row_taken_off_gives_the_focus_to_the_next(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, _) = on_welcome(cx, &tmp, "en-US", BIG, 2, false, &Spy::default());
    tab_to(&mut app, forget(0));
    app.press("enter");
    app.frame();
    assert_eq!(listed(&mut app), ["First"]);
    assert!(focused(&mut app, row(0)));
    // Where the focus went is not claimed again by the next frames.
    app.press("tab");
    app.frame();
    assert!(focused(&mut app, forget(0)));
}

#[gpui_kit::test]
fn what_was_taken_off_is_kept_after_restarting_and_the_one_that_opens_goes_on_top(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, _) = on_welcome(cx, &tmp, "es", BIG, 3, false, &Spy::default());
    app.click(forget(1));
    app.frame();
    assert_eq!(listed(&mut app), ["Third", "First"]);
    drop(app);

    // The last workspace is opened again at the start and stays on top.
    let mut again = launch(cx, dirs(&tmp), "es", &Spy::default(), BIG);
    assert!(again.in_workspace());
    assert_eq!(listed(&mut again), ["Third", "First"]);
}

// ---------------------------------------------------------------------------------------
// Going from one workspace to another

#[gpui_kit::test]
fn each_workspace_keeps_its_data_when_going_back_and_forth_even_with_a_publication_pending(
    cx: &mut TestAppContext,
) {
    for publish_ms in [0, 2_000] {
        let tmp = tempfile::tempdir().unwrap();
        let spy = Spy::default();
        Spy::set(&spy.publish_ms, Duration::from_millis(publish_ms));
        let (mut app, roots) = on_welcome(cx, &tmp, "es", BIG, 2, false, &spy);
        let (first, second) = (roots[0].clone(), roots[1].clone());
        let what = format!("publication of {publish_ms} ms");

        // The second one is the last: it is open at the start, and gets Sunday.
        app.click(row(0));
        app.cx.run_until_parked();
        assert_eq!(open_name(&mut app), "Second", "{what}");
        app.view.update(app.cx, |v, cx| {
            v.set_first_weekday(Weekday::Sunday, cx);
        });
        leave(&mut app);

        // The first one gets Friday and leaves at once too.
        app.click(row(1));
        app.cx.run_until_parked();
        assert_eq!(open_name(&mut app), "First", "{what}");
        app.view.update(app.cx, |v, cx| {
            v.set_first_weekday(Weekday::Friday, cx);
        });
        leave(&mut app);

        // Back to the second while its publication may still be running.
        app.click(row(1));
        app.cx.run_until_parked();
        assert_eq!(open_name(&mut app), "Second", "{what}");
        assert_eq!(app.weekday(), Weekday::Sunday, "{what}");
        leave(&mut app);
        app.click(row(1));
        app.cx.run_until_parked();
        assert_eq!(open_name(&mut app), "First", "{what}");
        assert_eq!(app.weekday(), Weekday::Friday, "{what}");

        // Once everything ran, what is in each folder is what each one has.
        leave(&mut app);
        app.pass(SECOND * 10);
        let other = machine(tmp.path(), "other");
        assert_eq!(
            open_on(&other, &second).first_weekday(),
            Weekday::Sunday,
            "{what}"
        );
        assert_eq!(
            open_on(&other, &first).first_weekday(),
            Weekday::Friday,
            "{what}"
        );
    }
}

#[gpui_kit::test]
fn the_keyboard_scrolls_the_page_to_every_row_and_button_it_reaches(cx: &mut TestAppContext) {
    for window in [BIG, MEDIUM, SMALL, (600., 500.), (1200., 520.)] {
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, _) = on_welcome(cx, &tmp, "es", window, 5, true, &Spy::default());
        let height = px(window.1);
        let mut reached = Vec::new();
        for index in 0..5 {
            for id in [row(index), forget(index)] {
                tab_to(&mut app, id.clone());
                app.frame();
                let b = app.cx.update(|win, _| win.find(id.clone()).bounds());
                assert!(
                    b.top() >= px(layout::TITLE_BAR - 1.) && b.bottom() <= height + px(1.),
                    "{window:?}: {id:?} has the focus but is out of view: {b:?}"
                );
                let list = bounds(&mut app, "recent-list");
                assert!(
                    b.top() >= list.top() - px(1.) && b.bottom() <= list.bottom() + px(1.),
                    "{window:?}: {id:?} {b:?} is outside the list {list:?}"
                );
                reached.push(id);
            }
        }
        assert_eq!(reached.len(), 10);
        // And back up to the buttons.
        for _ in 0..12 {
            app.press("shift-tab");
        }
        app.frame();
        let b = app.cx.update(|win, _| win.find("create").bounds());
        assert!(
            b.top() >= px(0.) && b.bottom() <= height,
            "{window:?}: {b:?}"
        );
    }
}

// ---------------------------------------------------------------------------------------
// The numbered rows

/// Whether the fill of the row is painted: a quad of `fill` over the whole of `id`.
fn filled(app: &mut Started, id: ElementId, fill: u32) -> bool {
    app.cx.update(|win, _| {
        let row = win.find(id).bounds();
        let scale = win.scale_factor();
        win.painted_quads().iter().any(|quad| {
            quad.background == theme::color(fill).into()
                && (quad.bounds.size.width.0 - f32::from(row.size.width) * scale).abs() < 1.
                && (quad.bounds.origin.y.0 - f32::from(row.top()) * scale).abs() < 1.
        })
    })
}

#[gpui_kit::test]
fn a_row_is_inverted_with_the_focus_and_under_the_cursor(cx: &mut TestAppContext) {
    for (preference, palette) in [
        (ThemePreference::Light, theme::LIGHT),
        (ThemePreference::Dark, theme::DARK),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, _) = on_welcome(cx, &tmp, "es", BIG, 3, false, &Spy::default());
        app.cx.update(|window, cx| {
            app.view
                .update(cx, |v, cx| v.set_theme(preference, window, cx));
        });
        app.frame();
        assert!(!filled(&mut app, row(0), palette.ink), "{preference:?}");

        tab_to(&mut app, row(0));
        app.frame();
        assert!(filled(&mut app, row(0), palette.ink), "{preference:?}");
        assert!(!filled(&mut app, row(1), palette.ink), "{preference:?}");

        app.cx.update(|win, cx| win.hover(row(1), cx));
        app.cx.run_until_parked();
        app.frame();
        assert!(filled(&mut app, row(1), palette.ink), "{preference:?}");
    }
}

#[gpui_kit::test]
fn each_row_has_its_number_and_its_shortcut_at_the_two_ends(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (app, _) = on_welcome(cx, &tmp, "es", BIG, 5, false, &Spy::default());
    app.cx.update(|win, _| {
        for index in 0..5 {
            let row = win.find(row(index)).bounds();
            let number = win.find(("recent-number", index)).bounds();
            let name = win.find(name_of(index)).bounds();
            let key = win.find(("recent-key", index)).bounds();
            assert!(number.left() >= row.left() && number.right() <= name.left());
            assert!(name.right() <= key.left() && key.right() <= row.right());
        }
    });
}

#[gpui_kit::test]
fn ctrl_and_a_number_opens_the_workspace_of_that_row(cx: &mut TestAppContext) {
    for (index, name) in ["Fifth", "Fourth", "Third", "Second", "First"]
        .iter()
        .enumerate()
    {
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, _) = on_welcome(cx, &tmp, "es", BIG, 5, false, &Spy::default());
        app.press(&format!("ctrl-{}", index + 1));
        app.cx.run_until_parked();
        app.frame();
        assert_eq!(open_name(&mut app), *name);
    }
}

#[gpui_kit::test]
fn a_number_without_a_row_does_nothing_and_neither_do_they_away_from_the_welcome(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, _) = on_welcome(cx, &tmp, "es", BIG, 2, false, &Spy::default());
    app.press("ctrl-3");
    app.cx.run_until_parked();
    app.frame();
    assert!(app.on_welcome());
    assert!(!app.present("notice"));

    app.press("ctrl-1");
    app.cx.run_until_parked();
    app.frame();
    assert_eq!(open_name(&mut app), "Second");
    app.press("ctrl-2");
    app.cx.run_until_parked();
    app.frame();
    assert_eq!(open_name(&mut app), "Second");
}

#[gpui_kit::test]
fn a_folder_that_is_gone_is_said_once_it_was_looked_for(cx: &mut TestAppContext) {
    for (locale, l) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, roots) = on_welcome(cx, &tmp, locale, BIG, 2, false, &Spy::default());
        fs::remove_dir_all(&roots[0]).unwrap();
        app.click(row(0));
        app.cx.run_until_parked();
        leave(&mut app);
        // Back on the welcome: the path is drawn while nobody has answered yet.
        app.view.update(app.cx, |v, cx| {
            v.forget_recent_checks();
            cx.notify();
        });
        app.cx.update(|win, cx| win.draw(cx).clear(cx));
        assert!(app.present(path_of(1)), "{locale}");
        app.cx.run_until_parked();
        app.frame();
        assert!(!app.present(path_of(1)), "{locale}");
        assert!(app.present(missing_of(1)), "{locale}");
        assert!(app.present(path_of(0)), "{locale}");
        let path = roots[0].display().to_string();
        assert_eq!(
            app.label(row(1)),
            text::recent_open(l, "First", &path, true, 1)
        );
        assert_list_fits(&mut app, 2, BIG, "gone");

        app.click(forget(1));
        app.frame();
        assert_eq!(listed(&mut app), ["Second"], "{locale}");
    }
}

#[gpui_kit::test]
fn the_shortcut_of_a_folder_that_is_gone_warns_as_the_click_does(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, roots) = on_welcome(cx, &tmp, "es", BIG, 2, false, &Spy::default());
    fs::remove_dir_all(&roots[0]).unwrap();
    app.press("ctrl-2");
    app.cx.run_until_parked();
    app.frame();
    app.cx.run_until_parked();
    app.frame();
    assert!(app.on_welcome());
    assert!(
        app.label("notice")
            .contains(&roots[0].display().to_string())
    );
    assert!(app.present(missing_of(1)));
    assert_eq!(listed(&mut app), ["Second", "First"]);
}
