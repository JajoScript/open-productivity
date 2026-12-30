// SPDX-License-Identifier: GPL-3.0-or-later

//! Exporting the tasks from the settings: the row, the system dialog, the typed path where
//! there is no dialog, replacing, failing, and that nothing changes in the workspace.

use std::fs;
use std::path::{Path, PathBuf};

use super::sync::{Spy, launch};
use super::*;
use crate::state::cause::Cause;
use crate::state::export::Phase;

const SPANISH: Language = Language::Es;
/// Tall enough to press everything of the row without scrolling, even with a notice over it.
const TALL: (f32, f32) = (1200., 1400.);
const WIDE: (f32, f32) = BIG;

/// A workspace named `name` with `tasks` tasks, on the computer of `tmp`.
fn workspace(tmp: &tempfile::TempDir, name: &str, tasks: usize) {
    let mut session = Session::start(dirs(tmp), None);
    session.create(&tmp.path().join("ws").join(name));
    for n in 0..tasks {
        assert!(session.add_task(&format!("Task {n}")));
    }
}

fn settings<'a>(
    cx: &'a mut TestAppContext,
    tmp: &tempfile::TempDir,
    locale: &str,
    name: &str,
    tasks: usize,
    window: (f32, f32),
) -> Started<'a> {
    workspace(tmp, name, tasks);
    let mut app = start(cx, tmp, locale, None, window_size_of(window));
    app.cx.run_until_parked();
    app.open_settings();
    app
}

/// What the notices say now, those of the top and then the one at the bottom.
fn said(app: &mut Started) -> Vec<String> {
    app.view.read_with(app.cx, |v, _| {
        v.session
            .notices()
            .iter()
            .chain(v.session.toast().map(|toast| &toast.notice))
            .map(|n| n.text(v.session.language()))
            .collect()
    })
}

fn causes(app: &mut Started) -> Vec<Cause> {
    app.view.read_with(app.cx, |v, _| {
        v.session
            .notices()
            .iter()
            .chain(v.session.toast().map(|toast| &toast.notice))
            .map(|n| n.cause.clone())
            .collect()
    })
}

fn phase(app: &mut Started) -> (Phase, bool) {
    app.view
        .read_with(app.cx, |v, _| (v.export.phase, v.export.field))
}

fn typed(app: &mut Started) -> String {
    app.view
        .read_with(app.cx, |v, cx| v.export_input.read(cx).value().to_string())
}

fn type_path(app: &mut Started, path: &Path) {
    type_text(app, &path.display().to_string());
}

/// Replaces what the field has, as a person would after pressing in it.
fn type_text(app: &mut Started, text: &str) {
    let input = app.view.read_with(app.cx, |v, _| v.export_input.clone());
    app.cx.update(|window, cx| {
        input.update(cx, |input, cx| input.focus(window, cx));
        window.press("ctrl-a", cx);
        window.input(text, cx);
    });
    app.frame();
}

fn focused(app: &mut Started, id: &'static str) -> bool {
    app.cx
        .update(|window, _| window.find(id).focused() == Some(true))
}

/// Presses "Export…" and answers the dialog with `path`.
fn export_to(app: &mut Started, path: Option<&Path>) {
    ask(app);
    let path = path.map(Path::to_path_buf);
    app.cx.simulate_new_path_selection(|_| path);
    app.cx.run_until_parked();
    app.frame();
}

/// What pressing "Export…" does, for windows where the button is below the fold.
fn ask(app: &mut Started) {
    app.cx.update(|window, cx| {
        let view = app.view.clone();
        view.update(cx, |v, cx| v.start_export(window, cx));
    });
    app.cx.run_until_parked();
}

/// What pressing "Save" does, for windows where the button is below the fold.
fn save(app: &mut Started) {
    app.cx.update(|window, cx| {
        let view = app.view.clone();
        view.update(cx, |v, cx| v.submit_export(window, cx));
    });
    app.cx.run_until_parked();
    app.frame();
}

/// The dialog could not be opened: the row asks for the path.
fn without_dialog(app: &mut Started) {
    app.view.update(app.cx, |v, cx| {
        v.export.phase = Phase::Dialog;
        cx.notify();
    });
    app.cx.update(|window, cx| {
        let view = app.view.clone();
        view.update(cx, |v, cx| {
            v.export_dialog_answered(Err("no portal".into()), window, cx)
        });
    });
    app.cx.run_until_parked();
    app.frame();
}

/// How many tasks the file at `path` has: the app has no JSON reader, and the core tests
/// the format. Here the tasks are the ones named "Task n".
fn tasks_in(path: &Path) -> usize {
    fs::read_to_string(path)
        .unwrap()
        .matches("\"title\": \"Task ")
        .count()
}

#[gpui_kit::test]
fn the_last_row_of_this_workspace_exports_and_the_others_stay(cx: &mut TestAppContext) {
    for (locale, l) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = settings(cx, &tmp, locale, "Mine", 0, TALL);
        assert_eq!(app.label("export"), text::export_button(l));
        app.cx.update(|window, _| {
            // After the options that were there, in the group of the workspace.
            let week = window.find(("week-day", 6_usize)).bounds();
            let button = window.find("export").bounds();
            assert!(button.top() > week.bottom());
            let group = window.find("group-workspace").bounds();
            assert!(button.bottom() <= group.bottom());
            for id in ["language-system", "theme-dark", "motion-still"] {
                assert!(window.try_find(id).is_some(), "{id}");
            }
            assert!(window.try_find(("first-day", 0_usize)).is_some());
            assert!(window.try_find("export-field").is_none());
        });
    }
}

#[gpui_kit::test]
fn an_accepted_dialog_writes_the_file_and_says_how_many_and_where(cx: &mut TestAppContext) {
    for (locale, l) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = settings(cx, &tmp, locale, "Mine", 3, TALL);
        let file = tmp.path().join("out").join("tasks.json");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        export_to(&mut app, Some(&file));
        let written = fs::read_to_string(&file).unwrap();
        assert!(written.contains("\"format\": \"open-productivity-tasks\""));
        assert!(written.contains("\"name\": \"Mine\""));
        assert_eq!(tasks_in(&file), 3);
        assert_eq!(
            causes(&mut app),
            vec![Cause::Exported {
                count: 3,
                path: file.clone()
            }]
        );
        let said = said(&mut app).remove(0);
        assert!(said.contains("3"), "{said}");
        assert!(
            said.replace('\u{200B}', "")
                .contains(&file.display().to_string())
        );
        assert_eq!(said.starts_with("Exportadas"), l == Language::Es, "{said}");
        assert_eq!(phase(&mut app), (Phase::Idle, false));
        assert!(focused(&mut app, "export"));
    }
}

#[gpui_kit::test]
fn a_cancelled_dialog_changes_nothing_and_gives_the_focus_back(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = settings(cx, &tmp, "es", "Mine", 1, TALL);
    export_to(&mut app, None);
    assert!(causes(&mut app).is_empty());
    assert_eq!(phase(&mut app), (Phase::Idle, false));
    assert!(focused(&mut app, "export"));
    // And it can be asked again.
    let file = tmp.path().join("again.json");
    export_to(&mut app, Some(&file));
    assert!(file.exists());
}

#[gpui_kit::test]
fn exporting_is_not_a_change_of_the_workspace(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    workspace(&tmp, "Mine", 2);
    let spy = Spy::default();
    let mut app = launch(cx, dirs(&tmp), "es", &spy, TALL);
    app.cx.run_until_parked();
    app.open_settings();
    let clean = app.view.read_with(app.cx, |v, _| v.session.is_dirty());
    app.pass(PUBLISH_DELAY * 3);
    let published = spy.started().len();
    export_to(&mut app, Some(&tmp.path().join("a.json")));
    app.pass(PUBLISH_DELAY * 3);
    app.view
        .read_with(app.cx, |v, _| assert_eq!(v.session.is_dirty(), clean));
    assert_eq!(spy.started().len(), published, "nothing was published");
    assert_eq!(spy.exports.lock().unwrap().len(), 1);
}

#[gpui_kit::test]
fn without_a_dialog_the_row_asks_for_a_path_that_is_proposed(cx: &mut TestAppContext) {
    for (locale, l) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        // A name that a folder can have on both systems and that the file does not keep whole.
        let mut app = settings(cx, &tmp, locale, ".Mi casa", 1, TALL);
        without_dialog(&mut app);
        assert_eq!(phase(&mut app), (Phase::Idle, true));
        let word = if l == SPANISH { "tareas" } else { "tasks" };
        let proposed = typed(&mut app);
        assert!(Path::new(&proposed).is_absolute(), "{proposed}");
        assert!(
            proposed.ends_with(&format!("Mi casa-{word}-2026-12-12.json")),
            "{proposed}"
        );
        app.cx.update(|window, _| {
            assert!(window.try_find("export").is_none());
            for id in ["export-path-box", "export-save", "export-cancel"] {
                assert!(window.find(id).visible(), "{id}");
            }
        });
        assert_eq!(app.label("export-save"), text::export_save(l));
        assert_eq!(app.label("export-cancel"), text::export_cancel(l));
        // The field has the keyboard, and nothing was written or said.
        app.cx.update(|window, cx| {
            use gpui_kit::Focusable as _;
            let input = app.view.read(cx).export_input.clone();
            assert!(input.focus_handle(cx).is_focused(window));
        });
        assert!(causes(&mut app).is_empty());
    }
}

#[gpui_kit::test]
fn saving_the_typed_path_writes_it_and_closes_the_field(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = settings(cx, &tmp, "es", "Mine", 2, TALL);
    without_dialog(&mut app);
    let file = tmp.path().join("typed.json");
    type_path(&mut app, &file);
    app.click("export-save");
    app.cx.run_until_parked();
    app.frame();
    assert_eq!(tasks_in(&file), 2);
    assert_eq!(phase(&mut app), (Phase::Idle, false));
    assert!(matches!(
        causes(&mut app)[..],
        [Cause::Exported { count: 2, .. }]
    ));
    assert!(focused(&mut app, "export"));
}

#[gpui_kit::test]
fn enter_saves_and_escape_cancels_from_the_field(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = settings(cx, &tmp, "es", "Mine", 1, TALL);
    without_dialog(&mut app);
    app.press("escape");
    app.frame();
    assert_eq!(phase(&mut app), (Phase::Idle, false));
    assert!(
        focused(&mut app, "export"),
        "the focus is not left in the void"
    );
    assert!(causes(&mut app).is_empty());

    without_dialog(&mut app);
    let file = tmp.path().join("enter.json");
    type_path(&mut app, &file);
    app.press("enter");
    app.cx.run_until_parked();
    app.frame();
    assert!(file.exists());
}

#[gpui_kit::test]
fn the_keyboard_reaches_every_control_of_the_row(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = settings(cx, &tmp, "es", "Mine", 1, TALL);
    tab_to(&mut app, "export");
    app.press("enter");
    app.cx.run_until_parked();
    // The dialog is open: Enter did not open a second one.
    assert_eq!(phase(&mut app), (Phase::Dialog, false));
    app.cx.simulate_new_path_selection(|_| None);
    app.cx.run_until_parked();
    without_dialog(&mut app);
    for id in ["export-save", "export-cancel"] {
        tab_to(&mut app, id);
    }
    app.press("enter");
    app.frame();
    assert_eq!(phase(&mut app), (Phase::Idle, false), "Cancel by Enter");
}

#[gpui_kit::test]
fn a_file_that_exists_is_replaced_only_by_asking_twice(cx: &mut TestAppContext) {
    for (locale, l) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = settings(cx, &tmp, locale, "Mine", 2, TALL);
        without_dialog(&mut app);
        let file = tmp.path().join("old.json");
        fs::write(&file, "old").unwrap();
        type_path(&mut app, &file);
        app.click("export-save");
        app.frame();
        // Told beside the field, and nothing was touched.
        assert_eq!(app.label("export-replace"), text::export_replace_note(l));
        assert_eq!(fs::read_to_string(&file).unwrap(), "old");
        assert_eq!(phase(&mut app), (Phase::Idle, true));
        // Another name is not the one that was told about.
        let other = tmp.path().join("other.json");
        type_path(&mut app, &other);
        assert!(!app.present("export-replace"));
        type_path(&mut app, &file);
        app.click("export-save");
        app.frame();
        assert!(app.present("export-replace"));
        app.click("export-save");
        app.cx.run_until_parked();
        app.frame();
        assert_eq!(tasks_in(&file), 2);
        assert!(!app.present("export-field"));
    }
}

#[gpui_kit::test]
fn what_cannot_be_a_path_is_told_and_what_was_typed_stays(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = settings(cx, &tmp, "es", "Mine", 1, TALL);
    without_dialog(&mut app);
    for (typed_text, cause) in [
        ("   ", Cause::ExportPathEmpty),
        (
            "relative.json",
            Cause::ExportPathNotAbsolute("relative.json".into()),
        ),
        (
            &tmp.path().display().to_string(),
            Cause::ExportIsFolder(tmp.path().to_path_buf()),
        ),
    ] {
        type_text(&mut app, typed_text);
        save(&mut app);
        assert_eq!(causes(&mut app), vec![cause]);
        assert_eq!(phase(&mut app), (Phase::Idle, true));
    }
}

#[gpui_kit::test]
fn a_failed_write_says_why_keeps_the_old_file_and_the_typed_path(cx: &mut TestAppContext) {
    for (locale, l) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = settings(cx, &tmp, locale, "Mine", 1, TALL);
        without_dialog(&mut app);
        let file = tmp.path().join("missing-folder").join("x.json");
        type_path(&mut app, &file);
        app.click("export-save");
        app.cx.run_until_parked();
        app.frame();
        assert!(!file.exists());
        let [Cause::ExportFailed(detail)] = &causes(&mut app)[..] else {
            panic!("{:?}", causes(&mut app));
        };
        let said = said(&mut app).remove(0);
        assert!(said.contains(detail.as_str()), "{said}");
        assert!(said.starts_with(match l {
            Language::Es => "No se pudieron exportar",
            Language::En => "Could not export",
        }));
        assert_eq!(typed(&mut app), file.display().to_string());
        assert_eq!(phase(&mut app), (Phase::Idle, true));
        // The same row can be tried again at once, with another path.
        let ok = tmp.path().join("ok.json");
        type_path(&mut app, &ok);
        app.click("export-save");
        app.cx.run_until_parked();
        assert!(ok.exists());
    }
}

#[gpui_kit::test]
fn a_failure_in_the_dialog_flow_leaves_an_older_file_whole(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = settings(cx, &tmp, "es", "Mine", 1, TALL);
    let dir = tmp.path().join("keep");
    fs::create_dir(&dir).unwrap();
    let file = dir.join("f.json");
    export_to(&mut app, Some(&file));
    let first = fs::read_to_string(&file).unwrap();
    // The folder is gone: the write fails and the first file is not the problem.
    fs::remove_dir_all(&dir).unwrap();
    fs::create_dir(&dir).unwrap();
    fs::write(&file, &first).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut readonly = fs::metadata(&dir).unwrap().permissions();
        readonly.set_mode(0o555);
        fs::set_permissions(&dir, readonly.clone()).unwrap();
        // The test may run as root, which can write anyway.
        let can_write = fs::File::create(dir.join("probe")).is_ok();
        if !can_write {
            export_to(&mut app, Some(&file));
            assert!(matches!(causes(&mut app)[..], [Cause::ExportFailed(_)]));
            assert_eq!(fs::read_to_string(&file).unwrap(), first);
        }
        readonly.set_mode(0o755);
        fs::set_permissions(&dir, readonly).unwrap();
    }
}

#[gpui_kit::test]
fn a_second_press_while_writing_does_nothing_and_closing_waits_for_the_file(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    workspace(&tmp, "Mine", 2);
    let spy = Spy::default();
    Spy::set(&spy.export_ms, Duration::from_millis(500));
    let mut app = launch(cx, dirs(&tmp), "es", &spy, TALL);
    app.cx.run_until_parked();
    app.open_settings();
    let file = tmp.path().join("slow.json");
    ask(&mut app);
    app.cx.simulate_new_path_selection(|_| Some(file.clone()));
    app.cx.run_until_parked();
    app.frame();
    assert_eq!(phase(&mut app).0, Phase::Writing);
    // The window answers meanwhile, and a second press is nothing.
    app.click("export");
    app.press("enter");
    app.cx.run_until_parked();
    assert_eq!(spy.exports.lock().unwrap().len(), 1);
    assert!(!file.exists(), "the file is not there until it is whole");
    assert!(!app.request_close(), "closing waits");
    // The window goes when the file is whole, not before.
    app.cx.executor().advance_clock(Duration::from_millis(600));
    app.cx.run_until_parked();
    assert_eq!(tasks_in(&file), 2);
}

#[gpui_kit::test]
fn leaving_the_workspace_mid_export_drops_the_row_but_not_the_news(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    workspace(&tmp, "Mine", 1);
    let spy = Spy::default();
    Spy::set(&spy.export_ms, Duration::from_millis(500));
    let mut app = launch(cx, dirs(&tmp), "es", &spy, TALL);
    app.cx.run_until_parked();
    app.open_settings();
    let file = tmp.path().join("left.json");
    ask(&mut app);
    app.cx.simulate_new_path_selection(|_| Some(file.clone()));
    app.cx.run_until_parked();
    app.view.update(app.cx, |v, cx| v.leave_workspace(cx));
    app.frame();
    assert_eq!(phase(&mut app).0, Phase::Idle, "the new place starts clean");
    app.pass(Duration::from_millis(600));
    // The file is whole, with the workspace it was asked in, and the person is told.
    assert!(
        fs::read_to_string(&file)
            .unwrap()
            .contains("\"name\": \"Mine\"")
    );
    app.view.read_with(app.cx, |v, _| {
        assert_eq!(
            v.session.notices().len(),
            1,
            "the one at the bottom is not drawn here"
        )
    });
    assert!(matches!(
        causes(&mut app)[..],
        [Cause::Exported { count: 1, .. }]
    ));
}

#[gpui_kit::test]
fn the_dialog_answer_of_another_workspace_is_not_used(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = settings(cx, &tmp, "es", "Mine", 1, TALL);
    ask(&mut app);
    app.view.update(app.cx, |v, cx| v.leave_workspace(cx));
    app.frame();
    let file = tmp.path().join("late.json");
    app.cx.simulate_new_path_selection(|_| Some(file.clone()));
    app.cx.run_until_parked();
    assert!(!file.exists());
}

#[gpui_kit::test]
fn the_row_fits_at_the_three_sizes_with_the_button_and_with_the_field(cx: &mut TestAppContext) {
    for locale in ["es", "en-US"] {
        for window in [WIDE, MEDIUM, SMALL] {
            let tmp = tempfile::tempdir().unwrap();
            let mut app = settings(cx, &tmp, locale, "Mine", 1, window);
            let what = format!("export {locale} {window:?}");
            assert_laid_out(&mut app, "settings", &ids(&["export"]), window, &what);
            without_dialog(&mut app);
            let file = tmp.path().join("there.json");
            fs::write(&file, "old").unwrap();
            type_path(&mut app, &file);
            save(&mut app);
            let names = ids(&[
                "export-path-box",
                "export-save",
                "export-cancel",
                "export-replace",
            ]);
            assert_laid_out(&mut app, "settings", &names, window, &what);
            // The note is whole: it is not cut to a line or pushed out of the row.
            app.cx.update(|win, _| {
                let note = win.find("export-replace").bounds();
                let group = win.find("group-workspace").bounds();
                assert!(note.bottom() <= group.bottom() + px(1.), "{what}");
            });
        }
    }
}

#[gpui_kit::test]
fn a_failure_and_a_success_are_never_said_together(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = settings(cx, &tmp, "es", "Mine", 1, TALL);
    let good = tmp.path().join("good.json");
    let bad = tmp.path().join("missing").join("bad.json");
    for _ in 0..2 {
        export_to(&mut app, Some(&bad));
        assert!(matches!(causes(&mut app)[..], [Cause::ExportFailed(_)]));
        export_to(&mut app, Some(&good));
        assert!(matches!(causes(&mut app)[..], [Cause::Exported { .. }]));
    }
}

#[gpui_kit::test]
fn the_notice_of_the_export_is_whole_at_the_smallest_window(cx: &mut TestAppContext) {
    for locale in ["es", "en-US"] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = settings(cx, &tmp, locale, "Mine", 1, SMALL);
        let deep = tmp
            .path()
            .join("a-long-folder-name")
            .join("another-long-folder-name");
        fs::create_dir_all(&deep).unwrap();
        export_to(
            &mut app,
            Some(&deep.join("a-quite-long-file-name-for-the-tasks-2026-12-29.json")),
        );
        app.cx.update(|win, cx| {
            win.draw(cx).clear(cx);
            let notice = win.find("toast").bounds();
            assert!(
                notice.left() >= px(0.)
                    && notice.right() <= px(SMALL.0)
                    && notice.top() >= px(0.)
                    && notice.bottom() <= px(SMALL.1),
                "{notice:?}"
            );
        });
    }
}

#[test]
fn the_dialog_opens_in_documents_if_there_is_one() {
    let tmp = tempfile::tempdir().unwrap();
    let docs = tmp.path().join("Documents");
    fs::create_dir(&docs).unwrap();
    assert_eq!(
        crate::state::export::export_folder(Some(docs.clone()), Some(PathBuf::from("/"))),
        Some(docs)
    );
}
