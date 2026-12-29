// SPDX-License-Identifier: GPL-3.0-or-later

//! What the window does while it waits for the slow parts: opening, choosing a version,
//! publishing and closing. The slow parts are given by the test, slow in the clock of the
//! test and counted, so nothing here depends on how fast the machine is.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};

use open_productivity_core::Weekday;

use super::*;
use crate::app::background::Work;
use crate::app::work::{open_job, resolve_job};
use crate::state::cause::Cause;
use crate::testing::{Machine, publish, session_on};

/// The slow parts, and what they were asked to do.
#[derive(Clone, Default)]
pub(super) struct Spy {
    pub(super) open_ms: Arc<AtomicU64>,
    pub(super) resolve_ms: Arc<AtomicU64>,
    pub(super) publish_ms: Arc<AtomicU64>,
    pub(super) export_ms: Arc<AtomicU64>,
    /// The path of each file written, in the order they started.
    pub(super) exports: Arc<Mutex<Vec<PathBuf>>>,
    /// Publications do not do their work, and say so.
    fail: Arc<AtomicBool>,
    /// Publications do not do their work and do not answer.
    only_wait: Arc<AtomicBool>,
    /// The workspace of each publication, in the order they started.
    started: Arc<Mutex<Vec<String>>>,
    in_flight: Arc<AtomicUsize>,
    most_at_once: Arc<AtomicUsize>,
}

impl Spy {
    pub(super) fn set(counter: &Arc<AtomicU64>, time: Duration) {
        counter.store(time.as_millis() as u64, SeqCst);
    }

    pub(super) fn started(&self) -> Vec<String> {
        self.started.lock().unwrap().clone()
    }

    pub(super) fn work(&self) -> Work {
        let spy = self.clone();
        let open = Rc::new(move |cx: &App, request| {
            let wait = Duration::from_millis(spy.open_ms.load(SeqCst));
            let executor = cx.background_executor().clone();
            cx.background_executor().spawn(async move {
                if !wait.is_zero() {
                    executor.timer(wait).await;
                }
                open_job(request)
            })
        });
        let spy = self.clone();
        let resolve = Rc::new(move |cx: &App, request| {
            let wait = Duration::from_millis(spy.resolve_ms.load(SeqCst));
            let executor = cx.background_executor().clone();
            cx.background_executor().spawn(async move {
                if !wait.is_zero() {
                    executor.timer(wait).await;
                }
                resolve_job(request)
            })
        });
        let spy = self.clone();
        let publish = Rc::new(move |cx: &App, job: crate::app::work::PublishJob| {
            spy.started.lock().unwrap().push(job.workspace.name.clone());
            let now = spy.in_flight.fetch_add(1, SeqCst) + 1;
            spy.most_at_once.fetch_max(now, SeqCst);
            let wait = Duration::from_millis(spy.publish_ms.load(SeqCst));
            let (fail, only_wait) = (spy.fail.load(SeqCst), spy.only_wait.load(SeqCst));
            let executor = cx.background_executor().clone();
            let spy = spy.clone();
            cx.background_executor().spawn(async move {
                if !wait.is_zero() {
                    executor.timer(wait).await;
                }
                spy.in_flight.fetch_sub(1, SeqCst);
                if fail {
                    Err("the folder says no".to_string())
                } else if only_wait {
                    Ok(())
                } else {
                    job.run()
                }
            })
        });
        let spy = self.clone();
        let export = Rc::new(move |cx: &App, job: crate::app::work::ExportJob| {
            spy.exports.lock().unwrap().push(job.path.clone());
            let wait = Duration::from_millis(spy.export_ms.load(SeqCst));
            let executor = cx.background_executor().clone();
            cx.background_executor().spawn(async move {
                if !wait.is_zero() {
                    executor.timer(wait).await;
                }
                job.run()
            })
        });
        Work {
            open,
            resolve,
            publish,
            export,
        }
    }
}

/// The application on a computer's folders, as `main` starts it: the last workspace is
/// reopened in the background.
pub(super) fn launch<'a>(
    cx: &'a mut TestAppContext,
    dirs: Dirs,
    locale: &str,
    spy: &Spy,
    window: (f32, f32),
) -> Started<'a> {
    cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });
    let time = Rc::new(Cell::new(at(10, 42, 30)));
    let source: TimeSource = {
        let time = time.clone();
        Rc::new(move || time.get())
    };
    let work = spy.work();
    let locale = locale.to_string();
    let mut view = None;
    let (_, vcx) = cx.add_window_view(|window, cx| {
        let v = cx.new(|cx| {
            AppView::with_work(Session::new(dirs, Some(locale)), source, work, window, cx)
        });
        view = Some(v.clone());
        Root::new(v, window, cx)
    });
    vcx.simulate_resize(window_size_of(window));
    vcx.update(|window, _| window.activate_window());
    vcx.run_until_parked();
    vcx.update(|window, cx| window.render_frame(cx));
    Started {
        cx: vcx,
        view: view.unwrap(),
        time,
    }
}

impl Started<'_> {
    fn change_day(&mut self, day: Weekday) {
        self.view
            .update(self.cx, |v, cx| v.set_first_weekday(day, cx));
    }

    pub(super) fn choose(&mut self, create: bool, root: &Path) {
        let root = root.to_path_buf();
        self.view
            .update(self.cx, |v, cx| v.apply_choice(create, root, cx));
        self.cx.run_until_parked();
        self.frame();
    }

    /// Lets time pass without drawing: the window may be gone.
    fn wait(&mut self, time: Duration) {
        self.cx.executor().advance_clock(time);
        self.cx.run_until_parked();
    }

    fn windows_open(&mut self) -> usize {
        self.cx.windows().len()
    }

    pub(super) fn weekday(&mut self) -> Weekday {
        self.view
            .read_with(self.cx, |v, _| v.session.first_weekday())
    }

    pub(super) fn on_welcome(&mut self) -> bool {
        self.view
            .read_with(self.cx, |v, _| matches!(v.session.screen, Screen::Welcome))
    }

    pub(super) fn in_workspace(&mut self) -> bool {
        self.view.read_with(self.cx, |v, _| {
            matches!(v.session.screen, Screen::Workspace(_))
        })
    }

    pub(super) fn present(&mut self, id: impl Into<ElementId>) -> bool {
        let id = id.into();
        self.cx.update(|window, _| window.try_find(id).is_some())
    }

    pub(super) fn request_close(&mut self) -> bool {
        let view = self.view.clone();
        self.cx
            .update(|window, cx| view.update(cx, |v, cx| v.request_close(window, cx)))
    }
}

pub(super) const SECOND: Duration = Duration::from_secs(1);

fn dirs_of(machine: &Machine) -> Dirs {
    machine.dirs.clone()
}

/// A workspace named `name` made on a computer of its own, with its folders.
fn workspace_on(tmp: &tempfile::TempDir, name: &str) -> (Dirs, PathBuf) {
    let dirs = Dirs {
        data: tmp.path().join("data"),
        config: tmp.path().join("config"),
    };
    let root = tmp.path().join("ws").join(name);
    Session::start(dirs.clone(), None).create(&root);
    (dirs, root)
}

fn publication_file(root: &Path) -> bool {
    std::fs::read_dir(root.join("data"))
        .unwrap()
        .any(|entry| entry.unwrap().path().extension().is_some_and(|e| e == "db"))
}

// ---------------------------------------------------------------------------------------
// Publishing

#[gpui_kit::test]
fn several_changes_in_a_row_make_one_publication_three_seconds_after_the_last(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let (dirs, root) = workspace_on(&tmp, "Mine");
    let spy = Spy::default();
    let mut app = launch(cx, dirs, "es", &spy, BIG);
    assert!(app.in_workspace());
    app.pass(SECOND * 5);
    assert!(
        spy.started().is_empty(),
        "nothing changed, nothing to publish"
    );

    app.change_day(Weekday::Sunday);
    app.pass(SECOND * 2);
    app.change_day(Weekday::Friday);
    app.pass(SECOND * 2);
    app.change_day(Weekday::Wednesday);
    app.pass(Duration::from_millis(2_900));
    assert!(
        spy.started().is_empty(),
        "not yet: three seconds after the last"
    );
    assert!(!publication_file(&root));
    app.pass(Duration::from_millis(200));
    assert_eq!(spy.started(), ["Mine"]);
    app.pass(SECOND * 10);
    assert_eq!(spy.started().len(), 1, "one for the three changes");
    assert!(publication_file(&root));
    // The copy has what the last change left.
    let again = open_on_dirs(&tmp, &root);
    assert_eq!(first_weekday_of(&again), Weekday::Wednesday);
}

fn open_on_dirs(tmp: &tempfile::TempDir, root: &Path) -> Session {
    // Another computer, which recovers what was published.
    let other = crate::testing::machine(&tmp.path().join("other"), "other");
    crate::testing::open_on(&other, root)
}

fn first_weekday_of(session: &Session) -> Weekday {
    session.first_weekday()
}

#[gpui_kit::test]
fn a_change_during_a_publication_gives_one_more_and_never_two_run_at_once(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (dirs, _root) = workspace_on(&tmp, "Mine");
    let spy = Spy::default();
    Spy::set(&spy.publish_ms, SECOND * 5);
    let mut app = launch(cx, dirs, "es", &spy, BIG);
    app.change_day(Weekday::Sunday);
    app.pass(SECOND * 3);
    assert_eq!(spy.started().len(), 1);
    // Changed again while the first still runs, and the three seconds go by.
    app.pass(SECOND);
    app.change_day(Weekday::Friday);
    app.pass(SECOND * 3);
    assert_eq!(spy.started().len(), 1, "it waits for its turn");
    // The first ends at second 8: then the second starts, and ends at 13.
    app.pass(SECOND * 2);
    assert_eq!(spy.started().len(), 2);
    app.pass(SECOND * 10);
    assert_eq!(spy.started().len(), 2);
    assert_eq!(spy.most_at_once.load(SeqCst), 1);
    assert_eq!(spy.in_flight.load(SeqCst), 0);
}

#[gpui_kit::test]
fn changing_workspace_publishes_what_is_pending_and_the_workspaces_keep_their_order(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let (dirs, _first) = workspace_on(&tmp, "First");
    let second = tmp.path().join("ws").join("Second");
    let spy = Spy::default();
    Spy::set(&spy.publish_ms, SECOND * 2);
    let mut app = launch(cx, dirs, "es", &spy, BIG);
    app.change_day(Weekday::Sunday);
    // Leaving does not wait the three seconds.
    app.click("change");
    app.cx.run_until_parked();
    assert_eq!(spy.started(), ["First"]);
    assert!(app.on_welcome());
    app.choose(true, &second);
    assert!(app.in_workspace());
    app.change_day(Weekday::Friday);
    app.click("change");
    app.cx.run_until_parked();
    // The first still runs: the second waits, and starts when the first ends.
    assert_eq!(spy.started(), ["First"]);
    app.pass(SECOND * 2);
    assert_eq!(spy.started(), ["First", "Second"]);
    app.pass(SECOND * 5);
    assert_eq!(spy.most_at_once.load(SeqCst), 1);
}

#[gpui_kit::test]
fn a_failed_publication_warns_without_interrupting_and_a_later_one_clears_it(
    cx: &mut TestAppContext,
) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        let (dirs, _root) = workspace_on(&tmp, "Mine");
        let spy = Spy::default();
        spy.fail.store(true, SeqCst);
        let mut app = launch(cx, dirs, locale, &spy, BIG);
        app.change_day(Weekday::Sunday);
        app.pass(SECOND * 4);
        assert_eq!(spy.started().len(), 1);
        app.cx.update(|window, _| {
            let notice = window.find("notice");
            assert!(notice.visible());
            assert_eq!(
                notice.label().unwrap(),
                text::cause(language, &Cause::PublishFailed)
            );
            // The workspace goes on being used.
            assert!(window.find("change").visible());
        });
        let said = app.label("notice");
        assert!(
            said.contains("Tus datos siguen en este equipo")
                || said.contains("still on this computer")
        );

        spy.fail.store(false, SeqCst);
        app.change_day(Weekday::Monday);
        app.pass(SECOND * 4);
        assert_eq!(spy.started().len(), 2);
        app.cx
            .update(|window, _| assert!(window.try_find("notice").is_none()));
    }
}

#[gpui_kit::test]
fn closing_without_anything_pending_closes_at_once(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (dirs, _root) = workspace_on(&tmp, "Mine");
    let spy = Spy::default();
    let mut app = launch(cx, dirs, "es", &spy, BIG);
    assert!(app.request_close());
    assert!(spy.started().is_empty());
}

/// The button in the title bar does not go through the window's own request to close, so
/// it has to ask the same thing. Only on Linux: on Windows the button is the system's, and
/// closing goes through the window's own request, which `simulate_close` stands for.
#[cfg(target_os = "linux")]
fn use_the_close_button(app: &mut Started) {
    let window = app.cx.update(|win, _| win.window_handle());
    app.cx.simulate_window_decorations_change(
        window,
        Decorations::Client {
            tiling: Tiling::default(),
        },
    );
    app.frame();
    app.click("close");
}

#[cfg(target_os = "linux")]
#[gpui_kit::test]
fn the_close_button_of_the_title_bar_waits_for_the_publication_too(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (dirs, root) = workspace_on(&tmp, "Mine");
    let spy = Spy::default();
    Spy::set(&spy.publish_ms, SECOND * 2);
    let mut app = launch(cx, dirs, "es", &spy, BIG);
    app.change_day(Weekday::Sunday);
    use_the_close_button(&mut app);
    assert_eq!(spy.started(), ["Mine"]);
    assert_eq!(app.windows_open(), 1);
    app.wait(Duration::from_millis(2_100));
    assert_eq!(app.windows_open(), 0);
    assert!(publication_file(&root));
}

/// What Alt+F4 and the window manager do: the window system asks, and the answer decides.
#[gpui_kit::test]
fn the_window_system_asking_to_close_waits_for_the_publication_too(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (dirs, root) = workspace_on(&tmp, "Mine");
    let spy = Spy::default();
    Spy::set(&spy.publish_ms, SECOND * 2);
    let mut app = launch(cx, dirs, "es", &spy, BIG);
    app.change_day(Weekday::Sunday);
    assert!(!app.cx.simulate_close(), "not yet");
    assert_eq!(spy.started(), ["Mine"]);
    app.wait(Duration::from_millis(1_900));
    assert_eq!(app.windows_open(), 1);
    app.wait(Duration::from_millis(200));
    assert_eq!(app.windows_open(), 0);
    assert!(publication_file(&root));
}

#[gpui_kit::test]
fn the_window_system_asking_to_close_is_answered_at_once_with_nothing_pending(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let (dirs, _root) = workspace_on(&tmp, "Mine");
    let app = launch(cx, dirs, "es", &Spy::default(), BIG);
    assert!(app.cx.simulate_close());
}

#[cfg(target_os = "linux")]
#[gpui_kit::test]
fn the_close_button_closes_at_once_with_nothing_pending(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (dirs, _root) = workspace_on(&tmp, "Mine");
    let mut app = launch(cx, dirs, "es", &Spy::default(), BIG);
    use_the_close_button(&mut app);
    assert_eq!(app.windows_open(), 0);
}

#[gpui_kit::test]
fn closing_on_the_welcome_closes_at_once(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dirs = Dirs {
        data: tmp.path().join("data"),
        config: tmp.path().join("config"),
    };
    let mut app = launch(cx, dirs, "es", &Spy::default(), BIG);
    assert!(app.request_close());
}

#[gpui_kit::test]
fn closing_with_a_change_publishes_it_first_and_then_closes(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (dirs, root) = workspace_on(&tmp, "Mine");
    let spy = Spy::default();
    Spy::set(&spy.publish_ms, SECOND * 2);
    let mut app = launch(cx, dirs, "es", &spy, BIG);
    app.change_day(Weekday::Sunday);
    assert!(!app.request_close(), "waits for the publication");
    assert_eq!(spy.started(), ["Mine"], "without waiting the three seconds");
    assert_eq!(app.windows_open(), 1);
    app.wait(SECOND);
    assert_eq!(app.windows_open(), 1);
    // The end of the publication is noticed within a few hundredths of a second.
    app.wait(Duration::from_millis(1_100));
    assert_eq!(app.windows_open(), 0);
    assert!(publication_file(&root));
}

#[gpui_kit::test]
fn a_folder_that_does_not_answer_does_not_hold_the_window_past_five_seconds(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let (dirs, root) = workspace_on(&tmp, "Mine");
    let spy = Spy::default();
    Spy::set(&spy.publish_ms, SECOND * 3600);
    spy.only_wait.store(true, SeqCst);
    let mut app = launch(cx, dirs.clone(), "es", &spy, BIG);
    app.change_day(Weekday::Sunday);
    assert!(!app.request_close());
    app.wait(Duration::from_millis(4_900));
    assert_eq!(app.windows_open(), 1, "still waiting");
    // A second request while waiting does not start another wait.
    assert!(!app.request_close());
    app.wait(Duration::from_millis(300));
    assert_eq!(app.windows_open(), 0, "closed anyway");
    // What was left is found the next time: it is not in the folder, so it is published then.
    let next = Session::start(dirs, None);
    assert!(next.is_dirty());
    assert!(!publication_file(&root));
}

#[gpui_kit::test]
fn a_publication_that_failed_is_tried_once_more_when_the_workspace_is_left(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let (dirs, root) = workspace_on(&tmp, "Mine");
    let spy = Spy::default();
    spy.fail.store(true, SeqCst);
    let mut app = launch(cx, dirs, "es", &spy, BIG);
    app.change_day(Weekday::Sunday);
    app.pass(SECOND * 4);
    assert_eq!(spy.started().len(), 1);
    assert!(!publication_file(&root));

    // The folder answers again, and nothing changed since: leaving still tries.
    spy.fail.store(false, SeqCst);
    app.click("change");
    app.pass(SECOND);
    assert_eq!(spy.started().len(), 2);
    assert!(publication_file(&root));
    assert!(app.on_welcome());
}

#[gpui_kit::test]
fn a_publication_that_failed_is_tried_once_more_when_closing(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (dirs, root) = workspace_on(&tmp, "Mine");
    let spy = Spy::default();
    spy.fail.store(true, SeqCst);
    let mut app = launch(cx, dirs, "es", &spy, BIG);
    app.change_day(Weekday::Sunday);
    app.pass(SECOND * 4);
    assert_eq!(spy.started().len(), 1);

    spy.fail.store(false, SeqCst);
    Spy::set(&spy.publish_ms, SECOND * 2);
    assert!(!app.request_close(), "waits for the new attempt");
    assert_eq!(spy.started().len(), 2);
    app.wait(SECOND * 3);
    assert_eq!(app.windows_open(), 0);
    assert!(publication_file(&root));
}

#[gpui_kit::test]
fn the_second_attempt_is_the_last_and_closing_waits_at_most_five_seconds(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (dirs, _root) = workspace_on(&tmp, "Mine");
    let spy = Spy::default();
    spy.fail.store(true, SeqCst);
    let mut app = launch(cx, dirs, "es", &spy, BIG);
    app.change_day(Weekday::Sunday);
    app.pass(SECOND * 4);
    // Leaving tries again and fails again.
    app.click("change");
    app.pass(SECOND);
    assert_eq!(spy.started().len(), 2);
    // Closing does not try a third time.
    assert!(app.request_close());
    assert_eq!(spy.started().len(), 2);
}

#[gpui_kit::test]
fn a_second_attempt_that_does_not_answer_holds_the_window_five_seconds_at_most(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let (dirs, _root) = workspace_on(&tmp, "Mine");
    let spy = Spy::default();
    spy.fail.store(true, SeqCst);
    let mut app = launch(cx, dirs, "es", &spy, BIG);
    app.change_day(Weekday::Sunday);
    app.pass(SECOND * 4);
    spy.fail.store(false, SeqCst);
    spy.only_wait.store(true, SeqCst);
    Spy::set(&spy.publish_ms, SECOND * 3600);
    assert!(!app.request_close());
    app.wait(Duration::from_millis(4_900));
    assert_eq!(app.windows_open(), 1);
    app.wait(Duration::from_millis(300));
    assert_eq!(app.windows_open(), 0);
}

// ---------------------------------------------------------------------------------------
// Opening

#[gpui_kit::test]
fn a_slow_opening_says_so_after_400_ms_and_can_be_cancelled(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        let (dirs, root) = workspace_on(&tmp, "My Folder");
        std::fs::remove_dir_all(&dirs.config).unwrap();
        let spy = Spy::default();
        let mut app = launch(cx, dirs, locale, &spy, BIG);
        Spy::set(&spy.open_ms, SECOND * 3);
        app.choose(false, &root);
        // The grid, empty: nothing to read and no buttons yet.
        assert!(!app.present("opening") && !app.present("create"));
        app.pass(Duration::from_millis(300));
        assert!(!app.present("opening"));
        app.pass(Duration::from_millis(150));
        assert_eq!(app.label("opening"), text::opening(language, "My Folder"));
        assert_eq!(app.label("cancel-open"), text::cancel(language));
        app.click("cancel-open");
        app.frame();
        assert!(app.on_welcome() && app.present("create"));
        // The late result does not come back.
        app.pass(SECOND * 5);
        assert!(app.on_welcome());
        assert!(!app.present("opening"));
    }
}

#[gpui_kit::test]
fn cancelling_a_slow_opening_and_opening_another_leaves_the_second(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (dirs, first) = workspace_on(&tmp, "First");
    let second = tmp.path().join("ws").join("Second");
    Session::start(dirs.clone(), None).create(&second);
    std::fs::remove_dir_all(&dirs.config).unwrap();
    let spy = Spy::default();
    let mut app = launch(cx, dirs, "es", &spy, BIG);
    Spy::set(&spy.open_ms, SECOND * 3);
    app.choose(false, &first);
    app.pass(Duration::from_millis(500));
    app.click("cancel-open");
    // The second is slow too, and the first one's time passes in the middle of it.
    app.choose(false, &second);
    app.pass(Duration::from_millis(2_900));
    assert!(!app.in_workspace(), "the second is not ready");
    app.pass(SECOND);
    assert!(app.in_workspace());
    app.cx
        .update(|window, _| assert_eq!(window.find("workspace-name").label().unwrap(), "Second"));
    app.pass(SECOND * 5);
    app.cx
        .update(|window, _| assert_eq!(window.find("workspace-name").label().unwrap(), "Second"));
}

#[gpui_kit::test]
fn starting_does_not_wait_for_the_last_workspace(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let (dirs, _root) = workspace_on(&tmp, "Slow Folder");
    let spy = Spy::default();
    Spy::set(&spy.open_ms, SECOND * 2);
    let mut app = launch(cx, dirs, "es", &spy, BIG);
    // The window is up with the empty grid, and then says what it waits for.
    assert!(!app.in_workspace() && !app.present("create"));
    app.pass(Duration::from_millis(450));
    assert_eq!(
        app.label("opening"),
        text::opening(Language::Es, "Slow Folder")
    );
    app.pass(SECOND * 2);
    assert!(app.in_workspace());
    assert!(!app.present("opening"));
}

#[gpui_kit::test]
fn an_opening_that_fails_comes_back_to_the_welcome_with_its_notice(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dirs = Dirs {
        data: tmp.path().join("data"),
        config: tmp.path().join("config"),
    };
    let spy = Spy::default();
    let mut app = launch(cx, dirs, "es", &spy, BIG);
    Spy::set(&spy.open_ms, SECOND);
    app.choose(false, &tmp.path().join("missing"));
    app.pass(SECOND);
    assert!(app.on_welcome());
    assert!(app.label("notice").contains("No se encontró la carpeta"));
    assert!(app.present("create"));
}

// ---------------------------------------------------------------------------------------
// The notices that come with opening

#[gpui_kit::test]
fn what_was_loaded_and_a_copy_that_was_ignored_are_both_on_screen(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        let (a, b) = (
            crate::testing::machine(tmp.path(), "a"),
            crate::testing::machine(tmp.path(), "b"),
        );
        let root = tmp.path().join("ws").join("Shared");
        let mut at_a = session_on(&a);
        at_a.create(&root);
        at_a.set_first_weekday(Weekday::Saturday);
        publish(&mut at_a);
        let stray = crate::testing::machine(tmp.path(), "stray").device.id;
        std::fs::write(
            root.join("data").join(format!("{stray}.db")),
            b"not a database",
        )
        .unwrap();
        let spy = Spy::default();
        let mut app = launch(cx, dirs_of(&b), locale, &spy, BIG);
        app.choose(false, &root);
        app.cx.update(|window, _| {
            let loaded = window.find("notice");
            let ignored = window.find(("notice", 1_usize));
            assert!(loaded.visible() && ignored.visible());
            assert!(loaded.label().unwrap().starts_with(match language {
                Language::Es => "Se cargaron los cambios de a, del ",
                Language::En => "Loaded the changes from a, made on ",
            }));
            assert!(
                ignored
                    .label()
                    .unwrap()
                    .contains(&format!("data/{stray}.db"))
            );
            // One over the other, none on top of the other.
            assert!(loaded.bounds().bottom() <= ignored.bounds().top());
        });
        assert_eq!(app.weekday(), Weekday::Saturday);
    }
}
