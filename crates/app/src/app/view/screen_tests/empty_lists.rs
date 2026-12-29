// SPDX-License-Identifier: GPL-3.0-or-later

//! The illustrated empty lists: which one each list shows, what it says, the celebration once,
//! "Motion: Still", the window that is not in use, what a screen reader gets, and the sizes.

use std::time::Duration;

use gpui_kit::SharedString;
use open_productivity_core::dates::Date;
use open_productivity_core::{GroupId, Language};

use super::groups::group;
use super::tasks::{add, click, dismiss_notice, key};
use super::*;
use crate::components::scene_view::{Look, SceneView};
use crate::design::scenes::Scene;
use crate::screens::tasks::task_panel::{group_chevron_id, group_row_id};
use crate::state::{Section, TaskList};

/// The injected clock of these tests says Saturday 12 December 2026, 10:42.
const TODAY: Date = Date::constant(2026, 12, 12);

fn day(n: i8) -> Date {
    Date::constant(2026, 12, n)
}

/// Seconds, at the pace of the animation.
const TICK: Duration = Duration::from_millis(84);

/// When something was completed: the day and hour, in the zone of the computer.
fn at(day: i8, hour: i8) -> jiff::ZonedDateTime {
    Moment::new(2026, 12, day, hour, 0, 0).unwrap().zoned()
}

/// A task to seed: title, group, date and when it was completed, if it was.
struct Seed(
    &'static str,
    Option<&'static str>,
    Option<Date>,
    Option<(i8, i8)>,
);

fn seed(tmp: &tempfile::TempDir, tasks: &[Seed]) {
    let mut session = Session::start(dirs(tmp), None);
    session.create(&tmp.path().join("ws").join("Mine"));
    let home = session.add_group("Hogar", None).unwrap();
    let kitchen = session.add_group("Cocina", Some(home)).unwrap();
    session.add_group("Universidad", None).unwrap();
    let groups: Vec<(&str, GroupId)> = vec![("Hogar", home), ("Cocina", kitchen)];
    for Seed(title, in_group, due, done) in tasks {
        let group = in_group.and_then(|name| {
            groups
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, id)| *id)
                .or_else(|| {
                    session
                        .groups()
                        .iter()
                        .find(|g| g.name == name)
                        .map(|g| g.id)
                })
        });
        let id = session.add_task_in(title, group, *due).unwrap();
        if let Some((d, h)) = done {
            session.set_task_completed(&id, true, &at(*d, *h));
        }
    }
    session.dismiss_toast();
}

fn open<'a>(
    cx: &'a mut TestAppContext,
    tmp: &tempfile::TempDir,
    locale: &str,
    window: (f32, f32),
    list: &str,
) -> Started<'a> {
    let mut app = start(cx, tmp, locale, None, window_size(window.0, window.1));
    app.cx.run_until_parked();
    app.frame();
    key(&mut app, list);
    app
}

fn scene(app: &mut Started) -> Option<Entity<SceneView>> {
    app.view.read_with(app.cx, |v, _| v.empty.scene())
}

fn look(app: &mut Started) -> Look {
    let view = scene(app).expect("a scene is on screen");
    view.read_with(app.cx, |scene, _| scene.look())
}

fn moving(app: &mut Started) -> bool {
    let view = scene(app).expect("a scene is on screen");
    view.read_with(app.cx, |scene, _| scene.is_moving())
}

fn seconds(app: &mut Started) -> f64 {
    let view = scene(app).expect("a scene is on screen");
    view.read_with(app.cx, |scene, _| scene.seconds())
}

fn drawn(app: &mut Started) -> u32 {
    let view = scene(app).expect("a scene is on screen");
    view.read_with(app.cx, |scene, _| scene.drawn())
}

/// What the message of the list says: its title and what is under it.
fn said(app: &mut Started) -> String {
    app.label("tasks-empty")
}

#[gpui_kit::test]
fn a_workspace_with_nothing_teaches_in_every_list_and_group(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp, &[]);
        let mut app = open(cx, &tmp, locale, BIG, "ctrl-2");
        for list in ["ctrl-1", "ctrl-2", "ctrl-3", "ctrl-4"] {
            key(&mut app, list);
            assert_eq!(said(&mut app), text::first_task_title(language), "{list}");
            assert_eq!(look(&mut app).scene, Scene::How);
            assert!(app.present("empty-first-task"));
            assert!(app.present("empty-steps"));
        }
        let home = group(&mut app, "Hogar");
        click(&mut app, group_row_id(home));
        assert_eq!(
            look(&mut app).scene,
            Scene::How,
            "a group of an empty workspace"
        );
        assert_eq!(
            app.label("empty-picture"),
            text::scene_description(language, Scene::How)
        );
        for step in 0..3usize {
            assert!(app.present(("empty-step", step)));
        }
    }
}

#[gpui_kit::test]
fn the_button_of_the_first_task_opens_quick_add(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &[]);
    let mut app = open(cx, &tmp, "es", BIG, "ctrl-2");
    assert!(!app.view.read_with(app.cx, |v, _| v.quick.open));
    click(&mut app, "empty-first-task");
    assert!(app.view.read_with(app.cx, |v, _| v.quick.open));
}

#[gpui_kit::test]
fn the_steps_go_round_and_the_one_going_on_is_marked(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &[]);
    let mut app = open(cx, &tmp, "es", BIG, "ctrl-2");
    let mut seen = Vec::new();
    for _ in 0..(12 * 24) {
        app.pass(TICK);
        let step = app.view.read_with(app.cx, |v, _| v.empty.step());
        if seen.last() != Some(&step) {
            seen.push(step);
        }
        // Exactly one bar, or none while the picture fades before the loop starts again.
        let bars = usize::from(app.present("empty-step-now"));
        assert_eq!(bars, usize::from((0..3).contains(&step)), "step {step}");
    }
    // 0, 1, 2, the fade, and 0 again.
    assert!(seen.windows(5).any(|w| w == [0, 1, 2, 3, 0]), "{seen:?}");
}

#[gpui_kit::test]
fn today_completed_says_how_many_were_and_how_many_came_late(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(
        &tmp,
        &[
            Seed("Una", None, Some(TODAY), Some((12, 9))),
            Seed("Dos", None, Some(day(10)), Some((12, 9))),
            Seed("Tres", None, None, Some((12, 8))),
            // Yesterday's does not count today.
            Seed("Ayer", None, None, Some((11, 9))),
            Seed("Luego", Some("Hogar"), Some(day(13)), None),
        ],
    );
    let mut app = open(cx, &tmp, "es", BIG, "ctrl-1");
    assert_eq!(look(&mut app).scene, Scene::Sunset);
    assert_eq!(look(&mut app).fireworks, 3);
    assert_eq!(
        said(&mut app),
        "Listo por hoy. Completaste 3 tareas, y una venía atrasada. Lo demás puede esperar."
    );
    // What comes next, with its day and its group.
    assert_eq!(
        app.label(("empty-next-row", 0usize)),
        "Luego, mañana · Hogar"
    );
    assert!(app.present("tasks-completed-toggle"));
}

#[gpui_kit::test]
fn the_fireworks_are_one_for_each_task_with_a_limit_of_six(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let done: Vec<Seed> = ["a", "b", "c", "d", "e", "f", "g", "h"]
        .into_iter()
        .map(|title| Seed(title, None, None, Some((12, 9))))
        .collect();
    seed(&tmp, &done);
    let mut app = open(cx, &tmp, "es", BIG, "ctrl-1");
    assert_eq!(look(&mut app).fireworks, 6);
    assert!(said(&mut app).contains("8 tareas"));
}

#[gpui_kit::test]
fn another_list_or_group_with_something_of_its_own_done_shows_the_summit(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(
        &tmp,
        &[
            Seed("Lavar", Some("Cocina"), None, Some((12, 9))),
            Seed("Planchar", Some("Cocina"), None, Some((12, 9))),
            Seed("Otra", None, None, None),
        ],
    );
    let mut app = open(cx, &tmp, "es", BIG, "ctrl-2");
    // The group Hogar has nothing pending; what its subgroup completed counts as its own.
    let home = group(&mut app, "Hogar");
    click(&mut app, group_row_id(home));
    assert_eq!(look(&mut app).scene, Scene::Summit);
    assert_eq!(
        said(&mut app),
        "Hogar está al día. Completaste sus 2 tareas de hoy. No queda ninguna pendiente."
    );
    let chevron = group_chevron_id(group(&mut app, "Hogar"));
    click(&mut app, chevron);
    let kitchen = group(&mut app, "Cocina");
    click(&mut app, group_row_id(kitchen));
    assert_eq!(look(&mut app).scene, Scene::Summit);
    // No path line, no "Up next": just the picture and the message.
    assert!(!app.present("empty-next"));
}

#[gpui_kit::test]
fn nothing_done_today_sleeps_and_keeps_the_message_of_its_list(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(
            &tmp,
            &[
                // Done yesterday, and a pending one far away from every list asked here.
                Seed("Ayer", Some("Cocina"), None, Some((11, 9))),
                Seed("Luego", Some("Hogar"), Some(day(20)), None),
            ],
        );
        let mut app = open(cx, &tmp, locale, BIG, "ctrl-1");
        assert_eq!(look(&mut app).scene, Scene::Nap);
        assert_eq!(
            said(&mut app),
            format!(
                "{}. {}",
                text::nothing_today_title(language),
                text::nothing_today_body(language)
            )
        );
        key(&mut app, "ctrl-2");
        assert_eq!(look(&mut app).scene, Scene::Nap);
        assert_eq!(
            said(&mut app),
            format!(
                "{}. {}",
                text::no_tasks_title(language),
                text::no_tasks_body(language)
            )
        );
        let university = group(&mut app, "Universidad");
        click(&mut app, group_row_id(university));
        assert_eq!(
            said(&mut app),
            format!(
                "{}. {}",
                text::no_group_tasks_title(language),
                text::no_group_tasks_body(language)
            )
        );
        // Python sleeps alone: nothing is celebrated or marked.
        assert_eq!(look(&mut app).fireworks, 0);
        assert!(!app.present("empty-next"));
    }
}

#[gpui_kit::test]
fn completing_the_last_task_celebrates_once_and_coming_back_is_calm(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &[Seed("Regar", None, Some(TODAY), None)]);
    let mut app = open(cx, &tmp, "es", BIG, "ctrl-1");
    assert!(scene(&mut app).is_none(), "a list with a task has no scene");
    let box_id = super::tasks::mark(&mut app, "Regar");
    click(&mut app, box_id);
    // The row leaves first; then the scene comes, celebrating from its start.
    app.pass(Duration::from_secs(1));
    let first = look(&mut app);
    assert_eq!(first.scene, Scene::Sunset);
    assert!(first.celebrating);
    assert_eq!(first.fireworks, 1);
    assert!(seconds(&mut app) < 3., "it starts from the beginning");

    // After a while it is the calm scene, still there and still moving.
    app.pass(Duration::from_secs(8));
    assert!(moving(&mut app));
    // Away and back: calm, with nothing of the celebration.
    key(&mut app, "ctrl-2");
    assert!(scene(&mut app).is_none() || look(&mut app).scene != Scene::Sunset);
    key(&mut app, "ctrl-1");
    let again = look(&mut app);
    assert!(!again.celebrating);
    assert!(
        seconds(&mut app) > 30.,
        "starts in calm: {}",
        seconds(&mut app)
    );
}

#[gpui_kit::test]
fn a_list_that_was_already_empty_when_opened_does_not_celebrate(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &[Seed("Hecha", None, None, Some((12, 9)))]);
    let mut app = open(cx, &tmp, "es", BIG, "ctrl-1");
    assert!(!look(&mut app).celebrating);
    assert!(seconds(&mut app) > 30.);
}

#[gpui_kit::test]
fn undoing_or_adding_brings_the_normal_list_back_and_a_new_completion_celebrates(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &[Seed("Regar", None, Some(TODAY), None)]);
    let mut app = open(cx, &tmp, "es", BIG, "ctrl-1");
    let regar = super::tasks::mark(&mut app, "Regar");
    click(&mut app, regar);
    app.pass(Duration::from_secs(2));
    assert!(scene(&mut app).is_some());

    // Ctrl+Z gives the task back: the normal list, and the scene is gone.
    key(&mut app, "ctrl-z");
    app.pass(Duration::from_secs(2));
    assert!(scene(&mut app).is_none());
    assert!(!app.present("tasks-empty"));
    let back = super::tasks::mark(&mut app, "Regar");
    assert!(app.present(back));

    // Complete it again: the celebration is back.
    let regar = super::tasks::mark(&mut app, "Regar");
    click(&mut app, regar);
    app.pass(Duration::from_secs(2));
    assert!(look(&mut app).celebrating);

    // Adding a task also brings the list back.
    add(&mut app, "Podar");
    app.pass(Duration::from_secs(2));
    assert!(scene(&mut app).is_none());
    assert!(!app.present("tasks-empty"));
}

#[gpui_kit::test]
fn the_day_changing_stops_counting_what_was_done_yesterday(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &[Seed("Hecha", None, None, Some((12, 9)))]);
    let mut app = open(cx, &tmp, "es", BIG, "ctrl-1");
    assert_eq!(look(&mut app).scene, Scene::Sunset);
    // Past midnight the clock says the 13th.
    app.time.set(Moment::new(2026, 12, 13, 0, 5, 0).unwrap());
    app.pass(Duration::from_secs(61));
    assert_eq!(look(&mut app).scene, Scene::Nap);
    assert!(said(&mut app).starts_with(text::nothing_today_title(Language::Es)));
}

#[gpui_kit::test]
fn the_scene_does_not_move_when_motion_is_still(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &[Seed("Hecha", None, None, Some((12, 9)))]);
    let mut app = open(cx, &tmp, "es", BIG, "ctrl-1");
    app.cx.update(|_, cx| cx.set_reduce_motion(true));
    key(&mut app, "ctrl-2");
    key(&mut app, "ctrl-1");
    assert!(!moving(&mut app), "no timer, no frames");
    let before = (seconds(&mut app), drawn(&mut app));
    app.pass(Duration::from_secs(5));
    assert_eq!((seconds(&mut app), drawn(&mut app)), before);
    // The "How" scene shows its final picture too, with no step marked.
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &[]);
    let mut app = open(cx, &tmp, "es", BIG, "ctrl-2");
    app.cx.update(|_, cx| cx.set_reduce_motion(true));
    key(&mut app, "ctrl-1");
    key(&mut app, "ctrl-2");
    assert!(!moving(&mut app));
    assert!(!app.present("empty-step-now"));
}

#[gpui_kit::test]
fn the_scene_waits_while_the_window_is_not_in_use_or_the_list_is_out_of_view(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &[Seed("Hecha", None, None, Some((12, 9)))]);
    let mut app = open(cx, &tmp, "es", BIG, "ctrl-1");
    assert!(moving(&mut app));
    app.cx.deactivate_window();
    app.pass(TICK);
    assert!(!moving(&mut app), "inactive window");
    let held = seconds(&mut app);
    app.pass(Duration::from_secs(3));
    assert_eq!(seconds(&mut app), held);
    app.cx.update(|window, _| window.activate_window());
    app.pass(TICK);
    assert!(moving(&mut app));

    // The list tells the scene when it is scrolled away from the picture: it stops there, and
    // goes on when it is back. (An empty list has nothing to scroll, so it is told directly.)
    let view = scene(&mut app).unwrap();
    app.cx
        .update(|window, cx| view.update(cx, |v, cx| v.set_visible(false, window, cx)));
    assert!(!moving(&mut app), "out of view");
    let held = seconds(&mut app);
    app.pass(Duration::from_secs(3));
    assert_eq!(seconds(&mut app), held);
    app.cx
        .update(|window, cx| view.update(cx, |v, cx| v.set_visible(true, window, cx)));
    app.pass(TICK);
    assert!(moving(&mut app));
}

#[gpui_kit::test]
fn typing_in_the_field_does_not_draw_the_scene_again(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &[Seed("Hecha", None, None, Some((12, 9)))]);
    let mut app = open(cx, &tmp, "es", BIG, "ctrl-1");
    app.cx.update(|_, cx| cx.set_reduce_motion(true));
    key(&mut app, "ctrl-2");
    key(&mut app, "ctrl-1");
    app.click("task-new");
    let before = drawn(&mut app);
    for letter in "escribiendo algo largo".chars() {
        app.cx
            .update(|window, cx| window.input(&letter.to_string(), cx));
        app.frame();
    }
    assert_eq!(
        drawn(&mut app),
        before,
        "the image is made once and painted again"
    );
}

#[gpui_kit::test]
fn the_images_are_let_go_and_the_memory_does_not_grow(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &[Seed("Hecha", None, None, Some((12, 9)))]);
    let mut app = open(cx, &tmp, "es", BIG, "ctrl-1");
    for _ in 0..(12 * 6) {
        app.pass(TICK);
    }
    let view = scene(&mut app).unwrap();
    let (made, alive) = view.read_with(app.cx, |scene, _| scene.images());
    assert!(made > 40, "it kept moving: {made}");
    assert!(alive <= 2, "{alive} of {made} images alive");
}

#[gpui_kit::test]
fn a_screen_reader_gets_the_message_once_and_the_picture_has_a_short_description(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &[Seed("Hecha", None, None, Some((12, 9)))]);
    let mut app = open(cx, &tmp, "es", BIG, "ctrl-1");
    let said_now = app
        .view
        .read_with(app.cx, |v, _| v.announcement.to_string());
    assert_eq!(said_now, said(&mut app));
    assert_eq!(
        app.label("empty-picture"),
        "Python mira la puesta de sol desde un muelle"
    );
    // Frames go by and nothing is announced again.
    for _ in 0..10 {
        app.view
            .update(app.cx, |v, _| v.announcement = SharedString::default());
        app.pass(TICK);
        let after = app
            .view
            .read_with(app.cx, |v, _| v.announcement.to_string());
        assert_eq!(after, "", "announced again");
    }
}

#[gpui_kit::test]
fn the_message_and_the_button_are_seen_at_every_size_and_with_the_detail_open(
    cx: &mut TestAppContext,
) {
    for window in [BIG, SMALL] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp, &[]);
        let mut app = open(cx, &tmp, "es", window, "ctrl-2");
        app.pass(TICK);
        app.pass(TICK);
        let (w, h) = window;
        let inside = |app: &mut Started, id: &str| {
            app.cx.update(|window, _| {
                let b = window.find(id.to_string()).bounds();
                b.left() >= px(0.) && b.top() >= px(0.) && b.right() <= px(w) && b.bottom() <= px(h)
            })
        };
        assert!(
            inside(&mut app, "empty-first-task"),
            "{window:?}: the button"
        );
        assert!(inside(&mut app, "empty-steps"), "{window:?}: the steps");
    }
}

#[gpui_kit::test]
fn with_little_height_the_picture_shrinks_and_then_goes_but_not_the_message(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &[Seed("Hecha", None, None, Some((12, 9)))]);
    let mut heights = Vec::new();
    for height in [900., 760., 640., 560., 480.] {
        let mut app = open(cx, &tmp, "es", (1200., height), "ctrl-1");
        app.pass(TICK);
        app.pass(TICK);
        let picture = app.cx.update(|window, _| {
            window
                .try_find("empty-picture")
                .map(|p| f32::from(p.bounds().size.height))
        });
        heights.push(picture);
        // Whatever the picture does, the message and the row of the completed stay in the window.
        let (message, completed) = app.cx.update(|window, _| {
            (
                f32::from(window.find("tasks-empty").bounds().bottom()),
                f32::from(window.find("tasks-completed-toggle").bounds().bottom()),
            )
        });
        assert!(
            message <= height && completed <= height,
            "{height}: {message} {completed}"
        );
    }
    // 368 and the border at best, never more, shrinking and finally gone.
    assert!(heights.iter().flatten().all(|h| *h <= 369.));
    assert!(heights[0].unwrap() >= heights[2].unwrap());
    assert!(
        heights
            .windows(2)
            .all(|w| w[0].unwrap_or(0.) >= w[1].unwrap_or(0.))
    );
    assert!(heights.last().unwrap().is_none(), "{heights:?}");
}

#[gpui_kit::test]
fn the_completed_stay_reachable_under_the_scene(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp, &[Seed("Hecha", None, None, Some((12, 9)))]);
    let mut app = open(cx, &tmp, "es", BIG, "ctrl-1");
    dismiss_notice(&mut app);
    click(&mut app, "tasks-completed-toggle");
    super::tasks::scroll_to_end(&mut app);
    assert!(app.view.read_with(app.cx, |v, _| v.completed_open));
    let id = super::tasks::row(&mut app, "Hecha");
    assert!(app.present(id));
    assert!(matches!(
        app.view.read_with(app.cx, |v, _| v.session.section),
        Section::Tasks(TaskList::Today)
    ));
}
