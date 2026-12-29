// SPDX-License-Identifier: GPL-3.0-or-later

//! What each screen shows, at the sizes and in the languages it has to work in, and how its
//! own controls behave. The tests that came before the redesign (what the sidebar and the
//! settings do) are in the parent module.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::base::Root;
use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{
    Bounds, Decorations, ElementId, Entity, Pixels, ScrollDelta, Size, TestAppContext, Tiling,
    VisualTestContext, Window, point, px, size,
};
use open_productivity_core::{Language, MotionPreference, ThemePreference};

use super::actions::bind_keys;
use super::publish::PUBLISH_DELAY;
use super::*;
use crate::app::title_bar;
use crate::design::cells::{Field, day_axis_x};
use crate::design::theme::color;
use crate::state::Dirs;
use crate::state::Screen;
use gpui_kit::component::StyledExt as _;
use open_productivity_core::Weekday;

fn at(hour: i8, minute: i8, second: i8) -> Moment {
    Moment::new(2026, 12, 12, hour, minute, second).unwrap()
}

fn dirs(tmp: &tempfile::TempDir) -> Dirs {
    Dirs {
        data: tmp.path().join("data"),
        config: tmp.path().join("config"),
    }
}

/// A window with the application in it, active, with a frame drawn. The time is whatever the
/// returned cell holds; a test moves the clock by changing it and advancing the executor.
struct Started<'a> {
    cx: &'a mut VisualTestContext,
    view: Entity<AppView>,
    time: Rc<Cell<Moment>>,
}

fn start<'a>(
    cx: &'a mut TestAppContext,
    tmp: &tempfile::TempDir,
    locale: &str,
    workspace: Option<&str>,
    window: Size<Pixels>,
) -> Started<'a> {
    cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });
    let dirs = dirs(tmp);
    if let Some(name) = workspace {
        Session::start(dirs.clone(), None).create(&tmp.path().join("ws").join(name));
    }
    let time = Rc::new(Cell::new(at(10, 42, 30)));
    let source: TimeSource = {
        let time = time.clone();
        Rc::new(move || time.get())
    };
    let mut view = None;
    let locale = locale.to_string();
    let (_, vcx) = cx.add_window_view(|window, cx| {
        let v =
            cx.new(|cx| AppView::with_time(Session::start(dirs, Some(locale)), source, window, cx));
        view = Some(v.clone());
        Root::new(v, window, cx)
    });
    vcx.simulate_resize(window);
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
    /// Draws what changed. Unlike `render_frame`, it keeps the caches.
    fn frame(&mut self) {
        self.cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    /// Lets `time` pass on the executor's clock, then draws.
    fn pass(&mut self, time: Duration) {
        self.cx.executor().advance_clock(time);
        self.cx.run_until_parked();
        self.frame();
    }

    fn label(&mut self, id: impl Into<ElementId>) -> String {
        let id = id.into();
        self.cx
            .update(|window, _| window.find(id).label().unwrap().to_string())
    }

    fn press(&mut self, key: &str) {
        self.cx.update(|window, cx| window.press(key, cx));
    }

    fn click(&mut self, id: impl Into<ElementId>) {
        let id = id.into();
        self.cx.update(|window, cx| window.click(id, cx));
    }

    fn open_settings(&mut self) {
        self.press("ctrl-,");
        self.frame();
    }

    fn is_moving(&mut self) -> bool {
        let field = self.view.read_with(self.cx, |v, _| v.field.clone());
        field.read_with(self.cx, |f, _| f.is_moving())
    }

    fn seconds(&mut self) -> f32 {
        let field = self.view.read_with(self.cx, |v, _| v.field.clone());
        field.read_with(self.cx, |f, _| f.seconds())
    }
}

fn window_size(w: f32, h: f32) -> Size<Pixels> {
    size(px(w), px(h))
}

const BIG: (f32, f32) = (1200., 760.);
const MEDIUM: (f32, f32) = (800., 600.);
const SMALL: (f32, f32) = (720., 480.);

// ---------------------------------------------------------------------------------------
// What each screen has, in both languages

#[gpui_kit::test]
fn the_welcome_has_the_logotype_python_the_sentence_and_the_actions(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = start(cx, &tmp, locale, None, window_size(BIG.0, BIG.1));
        // The title of the screen is the name of the logotype.
        assert_eq!(app.label("logo"), text::welcome_title(language));
        assert_eq!(app.label("python"), text::python_label(language));
        assert_eq!(app.label("create"), text::create_workspace(language));
        assert_eq!(app.label("open"), text::open_workspace(language));
        app.cx.update(|window, _| {
            assert!(window.find("welcome-body").visible());
            // No sidebar, no notice, no typed path until something asks for them.
            assert!(window.try_find("nav-home").is_none());
            assert!(window.try_find("notice").is_none());
            assert!(window.try_find("path").is_none());
        });
        // The whole welcome is one scrolling area with the actions at the bottom.
        app.cx.update(|window, _| {
            let create = window.find("create").bounds();
            let open = window.find("open").bounds();
            assert!(create.size.height == px(40.) && open.size.height == px(40.));
            assert!(open.left() > create.right());
            assert!(create.bottom() <= px(760.));
        });
    }
}

#[gpui_kit::test]
fn home_shows_the_clock_the_date_the_day_and_the_workspace(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        let app = start(cx, &tmp, locale, Some("Mine"), window_size(BIG.0, BIG.1));
        let root = tmp.path().join("ws").join("Mine");
        let now = at(10, 42, 30);
        app.cx.update(|window, _| {
            assert_eq!(
                window.within("clock").find("lettering").label().unwrap(),
                "10:42"
            );
            assert_eq!(
                window.find("date").label().unwrap(),
                now.date_text(language)
            );
            assert_eq!(
                window.find("day-field").label().unwrap(),
                text::day_field_label(language)
            );
            assert_eq!(
                window.find("workspace-path").label().unwrap(),
                root.display().to_string()
            );
            assert_eq!(
                window.find("change").label().unwrap(),
                text::change_workspace(language)
            );
            assert_eq!(window.find("workspace-name").label().unwrap(), "Mine");
            // No activities, no "Now", "Later" or "No time": there is no data for them.
            assert!(window.try_find_by_label("Terminar").is_none());
            assert!(window.try_find("create").is_none());
        });
    }
}

#[gpui_kit::test]
fn the_hours_sit_on_the_columns_of_the_field(cx: &mut TestAppContext) {
    for window_size in [BIG, MEDIUM, SMALL] {
        let tmp = tempfile::tempdir().unwrap();
        let app = start(cx, &tmp, "es", Some("Mine"), window_size_of(window_size));
        app.cx.update(|window, _| {
            let field = window.find("day-field").bounds();
            let width = f32::from(field.size.width);
            for hour in home::AXIS_HOURS {
                let label = window.find(("hour", usize::from(hour))).bounds();
                let expected = f32::from(field.left()) + day_axis_x(width, f32::from(hour));
                assert!(
                    (f32::from(label.left()) - expected).abs() < 0.5,
                    "{hour}: {:?} vs {expected}",
                    label.left()
                );
                assert!(label.right() <= field.right() + px(1.), "{hour} is inside");
            }
        });
    }
}

fn window_size_of((w, h): (f32, f32)) -> Size<Pixels> {
    window_size(w, h)
}

#[gpui_kit::test]
fn settings_have_every_option_in_both_languages_and_the_real_week(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = start(cx, &tmp, locale, Some("Mine"), window_size_of(BIG));
        app.open_settings();
        app.cx.update(|window, _| {
            assert!(window.find("settings-title").bounds().size.height >= px(30.));
            for (id, name) in [
                ("language-system", text::system_option(language)),
                ("language-es", "Español"),
                ("language-en", "English"),
                ("theme-system", text::system_option(language)),
                ("theme-light", text::theme_light(language)),
                ("theme-dark", text::theme_dark(language)),
                ("motion-system", text::system_option(language)),
                ("motion-still", text::motion_still(language)),
            ] {
                assert_eq!(window.find(id).label().unwrap(), name, "{id}");
            }
            // The groups say which setting lives where.
            assert!(
                window
                    .within("group-device")
                    .try_find("motion-still")
                    .is_some()
            );
            assert!(
                window
                    .within("group-workspace")
                    .try_find(("week-day", 0_usize))
                    .is_some()
            );
            // The week of Saturday 12 December 2026, from Monday, with today marked.
            let days: Vec<_> = (0..7_usize)
                .map(|i| window.find(("week-day", i)).label().unwrap().to_string())
                .collect();
            let short = |day| text::weekday_short(language, day);
            let expected: Vec<_> = Weekday::ALL
                .iter()
                .zip(7..14)
                .map(|(day, number)| format!("{} {number}", short(*day)))
                .collect();
            assert_eq!(days, expected);
            for i in 0..7_usize {
                let today = window
                    .find(("week-day", i))
                    .description()
                    .map(|d| d.to_string());
                assert_eq!(today.is_some(), i == 5, "{i}: {today:?}");
            }
            assert_eq!(
                window.find(("week-day", 5_usize)).description().unwrap(),
                text::today(language)
            );
            // Seven options for the first day, the whole name for a screen reader.
            for (i, day) in Weekday::ALL.iter().enumerate() {
                assert_eq!(
                    window.find(("first-day", i)).label().unwrap(),
                    text::weekday_name(language, *day)
                );
            }
        });
    }
}

#[gpui_kit::test]
fn the_motion_option_starts_on_system_and_is_kept(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = start(cx, &tmp, "es", Some("Mine"), window_size_of(BIG));
    app.open_settings();
    app.cx.update(|window, _| {
        assert_eq!(window.find("motion-system").checked(), Some(true));
        assert_eq!(window.find("motion-still").checked(), Some(false));
    });
    app.click("motion-still");
    app.cx.update(|window, _| {
        assert_eq!(window.find("motion-still").checked(), Some(true));
        assert_eq!(window.find("motion-system").checked(), Some(false));
    });
    app.view.read_with(app.cx, |v, _| {
        assert_eq!(v.session.motion(), MotionPreference::Still)
    });
    assert_eq!(
        open_productivity_core::Preferences::load(&tmp.path().join("config")).motion,
        MotionPreference::Still
    );
}

// ---------------------------------------------------------------------------------------
// The clock and the field

fn minute_of(app: &mut Started) -> String {
    app.cx.update(|window, _| {
        window
            .within("clock")
            .find("lettering")
            .label()
            .unwrap()
            .to_string()
    })
}

#[gpui_kit::test]
fn the_clock_follows_the_time_it_is_given_one_minute_at_a_time(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = start(cx, &tmp, "es", Some("Mine"), window_size_of(BIG));
    assert_eq!(minute_of(&mut app), "10:42");
    let clock = app
        .view
        .read_with(app.cx, |v, cx| v.clock.read(cx).render_counter());
    let renders = clock.get();

    // Within the minute nothing changes and nothing is drawn again.
    app.time.set(at(10, 42, 59));
    app.pass(Duration::from_secs(20));
    assert_eq!(minute_of(&mut app), "10:42");
    assert_eq!(clock.get(), renders);

    // At the minute it does. The timer was set for the 30 s that were left.
    app.time.set(at(10, 43, 0));
    app.pass(Duration::from_secs(40));
    assert_eq!(minute_of(&mut app), "10:43");
    assert!(clock.get() > renders);
    let renders = clock.get();

    // The field takes the new time.
    let now = app
        .view
        .read_with(app.cx, |v, cx| match v.field.read(cx).field() {
            Field::Day { now } => now,
            Field::Python { .. } => panic!("Home shows the day"),
        });
    assert!((now - (10. + 43. / 60.)).abs() < 1e-3, "{now}");

    // Another minute, then the day turns at midnight.
    app.time.set(Moment::new(2026, 12, 12, 23, 59, 40).unwrap());
    app.pass(Duration::from_secs(60));
    assert_eq!(minute_of(&mut app), "23:59");
    let before = app.label("date");
    assert!(before.contains("12"), "{before}");
    app.time.set(Moment::new(2026, 12, 13, 0, 0, 0).unwrap());
    app.pass(Duration::from_secs(60));
    assert_eq!(minute_of(&mut app), "00:00");
    let after = app.label("date");
    assert!(after.contains("13") && after.contains("Domingo"), "{after}");
    assert!(clock.get() > renders);
}

#[gpui_kit::test]
fn the_clock_catches_up_when_the_window_comes_back(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = start(cx, &tmp, "es", Some("Mine"), window_size_of(BIG));
    app.cx.deactivate_window();
    // The computer slept: the time moved a long way and the timer did not.
    app.time.set(at(14, 5, 0));
    app.frame();
    assert_eq!(minute_of(&mut app), "10:42");
    app.cx.update(|window, _| window.activate_window());
    app.cx.run_until_parked();
    app.frame();
    assert_eq!(minute_of(&mut app), "14:05");
}

#[gpui_kit::test]
fn the_field_moves_on_home_and_the_welcome_but_not_in_settings(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = start(cx, &tmp, "es", Some("Mine"), window_size_of(BIG));
    assert!(app.is_moving(), "Home moves");
    let before = app.seconds();
    app.pass(Duration::from_secs(1));
    assert!(app.seconds() > before + 0.5);

    app.open_settings();
    assert!(!app.is_moving(), "Settings has no field to move");
    let still = app.seconds();
    app.pass(Duration::from_secs(5));
    assert_eq!(app.seconds(), still);

    app.press("ctrl-,");
    app.click("nav-home");
    assert!(app.is_moving(), "back on Home it moves again");

    app.click("change");
    app.frame();
    assert!(app.is_moving(), "the welcome has Python");
    let kind = app.view.read_with(app.cx, |v, cx| v.field.read(cx).field());
    assert_eq!(kind, Field::Python { dark: false });
}

#[gpui_kit::test]
fn the_motion_option_stops_the_field_and_system_lets_it_go_on(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = start(cx, &tmp, "es", Some("Mine"), window_size_of(BIG));
    assert!(app.is_moving());
    app.open_settings();
    app.click("motion-still");
    app.click("nav-home");
    app.frame();
    assert!(!app.is_moving(), "'Still' keeps it still on Home");
    let frozen = app.seconds();
    app.pass(Duration::from_secs(5));
    assert_eq!(app.seconds(), frozen);

    // Back to "System": the field goes on from where it was.
    app.open_settings();
    app.click("motion-system");
    app.click("nav-home");
    app.frame();
    assert!(app.is_moving());
    app.pass(Duration::from_secs(1));
    assert!(app.seconds() > frozen + 0.5);

    // And it still stops when the window is left.
    app.cx.deactivate_window();
    assert!(!app.is_moving(), "moving in a window that is not in use");
}

#[gpui_kit::test]
fn the_still_preference_also_holds_on_the_welcome(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut prefs = open_productivity_core::Preferences::default();
    prefs.motion = MotionPreference::Still;
    std::fs::create_dir_all(tmp.path().join("config")).unwrap();
    prefs.save(&tmp.path().join("config")).unwrap();
    let mut app = start(cx, &tmp, "es", None, window_size_of(BIG));
    assert!(!app.is_moving());
    // Still, it shows a whole frame and not an empty one.
    app.cx
        .update(|window, _| assert!(window.find("python").visible()));
}

#[gpui_kit::test]
fn the_field_takes_the_colors_of_the_theme_at_once(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = start(cx, &tmp, "es", Some("Mine"), window_size_of(BIG));
    let tones = |app: &mut Started| app.view.read_with(app.cx, |v, cx| v.field.read(cx).tones());
    let light = tones(&mut app);
    assert_eq!(light.next, color(theme::LIGHT.ink));
    assert_eq!(light.now, color(theme::LIGHT.signal));
    assert_eq!(light.past, color(theme::LIGHT.past));
    app.view.update_in(app.cx, |v, window, cx| {
        v.set_theme(ThemePreference::Dark, window, cx)
    });
    app.frame();
    let dark = tones(&mut app);
    assert_eq!(dark.next, color(theme::DARK.ink));
    assert_eq!(dark.past, color(theme::DARK.past));
    assert_eq!(dark.now, light.now, "signal is the same in both themes");
}

#[gpui_kit::test]
fn the_welcome_shows_the_python_of_each_theme_and_changes_with_it(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = start(cx, &tmp, "es", None, window_size_of(BIG));
    let kind = |app: &mut Started| app.view.read_with(app.cx, |v, cx| v.field.read(cx).field());
    assert_eq!(kind(&mut app), Field::Python { dark: false });
    app.view.update_in(app.cx, |v, window, cx| {
        v.set_theme(ThemePreference::Dark, window, cx)
    });
    app.frame();
    assert_eq!(kind(&mut app), Field::Python { dark: true });
    app.view.update_in(app.cx, |v, window, cx| {
        v.set_theme(ThemePreference::Light, window, cx)
    });
    app.frame();
    assert_eq!(kind(&mut app), Field::Python { dark: false });
}

#[gpui_kit::test]
fn the_title_bar_logo_is_outlined_on_light_filled_on_dark_and_follows_the_theme(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = start(cx, &tmp, "es", None, window_size_of(BIG));
    let shown = |app: &mut Started| app.cx.update(|_, cx| title_bar::bar_logo(cx));
    for (preference, path) in [
        (ThemePreference::Light, "logos/logo-outlined.svg"),
        (ThemePreference::Dark, "logos/logo-filled.svg"),
        (ThemePreference::Light, "logos/logo-outlined.svg"),
    ] {
        app.view
            .update_in(app.cx, |v, window, cx| v.set_theme(preference, window, cx));
        app.frame();
        assert_eq!(shown(&mut app), path);
    }
}

// ---------------------------------------------------------------------------------------
// The caches: the field advancing must not draw the rest again

#[gpui_kit::test]
fn the_field_advancing_does_not_build_the_cached_parts_again(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let app = start(cx, &tmp, "es", Some("Mine"), window_size_of(BIG));
    let (sidebar, clock, axis, field) = app.view.read_with(app.cx, |v, cx| {
        (
            v.sidebar.read(cx).render_counter(),
            v.clock.read(cx).render_counter(),
            v.axis.read(cx).render_counter(),
            v.field.read(cx).paint_counter(),
        )
    });
    // `render_frame` refreshes everything and would defeat the caches.
    app.cx.update(|window, cx| window.draw(cx).clear(cx));
    let before = (sidebar.get(), clock.get(), axis.get(), field.get());
    for _ in 0..24 {
        app.cx.executor().advance_clock(Duration::from_millis(84));
        app.cx.run_until_parked();
        app.cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    assert!(field.get() >= before.3 + 20, "the field was painted again");
    assert_eq!(
        (sidebar.get(), clock.get(), axis.get()),
        (before.0, before.1, before.2)
    );
}

#[gpui_kit::test]
fn python_advancing_does_not_build_the_logotype_again(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let app = start(cx, &tmp, "es", None, window_size_of(BIG));
    let (logo, field) = app.view.read_with(app.cx, |v, cx| {
        (
            v.logo.read(cx).render_counter(),
            v.field.read(cx).paint_counter(),
        )
    });
    app.cx.update(|window, cx| window.draw(cx).clear(cx));
    let before = (logo.get(), field.get());
    for _ in 0..24 {
        app.cx.executor().advance_clock(Duration::from_millis(84));
        app.cx.run_until_parked();
        app.cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    assert!(field.get() >= before.1 + 20);
    assert_eq!(logo.get(), before.0);
}

// ---------------------------------------------------------------------------------------
// Own controls: focus, keyboard, pointer

fn tab_to(app: &mut Started, id: impl Into<ElementId> + Clone) {
    for _ in 0..40 {
        let focused = app
            .cx
            .update(|window, _| window.find(id.clone()).focused() == Some(true));
        if focused {
            return;
        }
        app.press("tab");
    }
    panic!("Tab never reached the control");
}

fn has_focus_line(app: &mut Started, id: &'static str) -> bool {
    app.cx
        .update(|window, _| window.within(id).try_find("focus-line").is_some())
}

#[gpui_kit::test]
fn the_focus_line_shows_for_the_keyboard_and_not_for_the_pointer(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = start(cx, &tmp, "es", Some("Mine"), window_size_of(BIG));
    app.frame();
    tab_to(&mut app, "change");
    app.frame();
    assert!(has_focus_line(&mut app, "change"), "an action, by Tab");
    app.press("tab");
    app.frame();
    assert!(
        !has_focus_line(&mut app, "change"),
        "it moves with the focus"
    );

    // The sidebar items and the toggle draw it too.
    tab_to(&mut app, "nav-settings");
    app.frame();
    assert!(has_focus_line(&mut app, "nav-settings"));
    tab_to(&mut app, "collapse");
    app.frame();
    assert!(has_focus_line(&mut app, "collapse"));

    // A click gives the focus without the line.
    app.open_settings();
    app.click("theme-dark");
    app.frame();
    assert!(!has_focus_line(&mut app, "theme-dark"));
    // The next key press shows it where the focus is.
    tab_to(&mut app, ("first-day", 0_usize));
    app.frame();
    app.cx.update(|window, _| {
        assert!(
            window
                .within(("first-day", 0_usize))
                .try_find("focus-line")
                .is_some()
        )
    });
}

#[gpui_kit::test]
fn the_typed_path_has_the_border_of_a_field_with_the_focus(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = start(cx, &tmp, "es", None, window_size_of(BIG));
    app.view.update(app.cx, |view, cx| {
        view.manual = Some(true);
        cx.notify();
    });
    app.frame();
    // The text sits at the same place with either border.
    let inside = |app: &mut Started| {
        app.cx.update(|window, _| {
            let edge = window.find("path-box").bounds();
            window.find("path").bounds().left() - edge.left()
        })
    };
    let before = inside(&mut app);
    app.click("path");
    app.frame();
    assert_eq!(inside(&mut app), before);
}

#[gpui_kit::test]
fn an_action_answers_enter_and_space_and_the_pointer(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    for key in ["enter", "space"] {
        let mut app = start(cx, &tmp, "es", Some("Mine"), window_size_of(BIG));
        tab_to(&mut app, "change");
        app.press(key);
        app.frame();
        app.cx
            .update(|window, _| assert!(window.find("create").visible(), "{key}"));
        // Open it again for the next round.
        app.view.update(app.cx, |v, cx| {
            v.apply_choice(false, tmp.path().join("ws").join("Mine"), cx);
            cx.notify();
        });
        app.cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn the_segments_move_with_the_arrows_only_where_one_is_chosen(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = start(cx, &tmp, "es", Some("Mine"), window_size_of(BIG));
    app.open_settings();
    // The first day is a group with one tab stop: the chosen day.
    tab_to(&mut app, ("first-day", 0_usize));
    app.press("left");
    app.cx.update(|window, _| {
        assert_eq!(window.find(("first-day", 6_usize)).focused(), Some(true));
        // Focus moved, nothing was chosen.
        assert_eq!(window.find(("first-day", 0_usize)).checked(), Some(true));
        assert_eq!(window.find(("first-day", 6_usize)).checked(), Some(false));
    });
    app.press("right");
    app.cx
        .update(|window, _| assert_eq!(window.find(("first-day", 0_usize)).focused(), Some(true)));
    app.press("space");
    app.press("right");
    app.press("enter");
    app.cx
        .update(|window, _| assert_eq!(window.find(("first-day", 1_usize)).checked(), Some(true)));
}

#[gpui_kit::test]
fn the_folder_buttons_wait_while_the_system_picker_is_open(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = start(cx, &tmp, "es", None, window_size_of(BIG));
    app.cx.update(|window, _| {
        assert_ne!(window.find("create").disabled(), Some(true));
    });
    app.click("create");
    app.cx.run_until_parked();
    app.frame();
    app.cx.update(|window, _| {
        assert_eq!(window.find("create").disabled(), Some(true));
        assert_eq!(window.find("open").disabled(), Some(true));
    });
    // Pressing a disabled action does nothing, whatever way it is pressed.
    app.click("open");
    app.cx.run_until_parked();
    // Answering the dialog opens the workspace and frees the buttons.
    let root = tmp.path().join("ws").join("Picked");
    app.cx
        .simulate_path_prompt_response(|_| Some(vec![root.clone()]));
    app.cx.run_until_parked();
    app.frame();
    app.view.read_with(app.cx, |v, _| {
        assert!(!v.picking);
        assert!(matches!(v.session.screen, Screen::Workspace(_)));
    });
    assert!(root.join("workspace.json").exists());
}

// ---------------------------------------------------------------------------------------
// Sizes: nothing is cut, nothing is on top of anything else

fn rect(window: &Window, id: &ElementId) -> Bounds<Pixels> {
    window.find(id.clone()).bounds()
}

fn overlaps(a: Bounds<Pixels>, b: Bounds<Pixels>) -> bool {
    let tolerance = px(0.75);
    a.left() < b.right() - tolerance
        && b.left() < a.right() - tolerance
        && a.top() < b.bottom() - tolerance
        && b.top() < a.bottom() - tolerance
}

/// Checks the controls `ids` of the screen that scrolls in `area`, in a window of `window`.
fn assert_laid_out(
    app: &mut Started,
    area: &str,
    ids: &[ElementId],
    window: (f32, f32),
    what: &str,
) {
    let (width, height) = (px(window.0), px(window.1));
    let ids = ids.to_vec();
    let area = area.to_string();
    app.cx.update(|win, cx| {
        win.draw(cx).clear(cx);
        let found: Vec<_> = ids.iter().map(|id| (id, rect(win, id))).collect();
        for (id, b) in &found {
            assert!(
                b.left() >= px(-0.5) && b.right() <= width + px(0.5),
                "{what}: {id:?} sticks out sideways: {b:?}"
            );
            assert!(
                b.size.width > px(0.) && b.size.height > px(0.),
                "{what}: {id:?} is empty"
            );
        }
        for (i, (a_id, a)) in found.iter().enumerate() {
            for (b_id, b) in &found[i + 1..] {
                assert!(
                    !overlaps(*a, *b),
                    "{what}: {a_id:?} {a:?} is on top of {b_id:?} {b:?}"
                );
            }
        }
        // What is below the fold must be reachable by scrolling.
        let hidden: Vec<_> = found
            .iter()
            .filter(|(_, b)| b.bottom() > height + px(0.5))
            .map(|(id, _)| (*id).clone())
            .collect();
        if !hidden.is_empty() {
            for id in &hidden {
                let scroll = |win: &mut Window, cx: &mut App, by: f32| {
                    win.scroll(area.clone(), ScrollDelta::Pixels(point(px(0.), px(by))), cx);
                    win.draw(cx).clear(cx);
                };
                scroll(win, cx, 100_000.);
                let mut b = rect(win, id);
                for _ in 0..80 {
                    if b.bottom() <= height + px(0.5) {
                        break;
                    }
                    scroll(win, cx, -60.);
                    b = rect(win, id);
                }
                assert!(
                    b.bottom() <= height + px(0.5) && b.top() >= px(0.),
                    "{what}: {id:?} cannot be reached by scrolling: {b:?}"
                );
            }
        }
    });
}

fn ids(names: &[&'static str]) -> Vec<ElementId> {
    names.iter().map(|n| (*n).into()).collect()
}

#[gpui_kit::test]
fn the_welcome_fits_at_the_three_sizes_in_both_languages(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        for window in [BIG, MEDIUM, SMALL] {
            let tmp = tempfile::tempdir().unwrap();
            let mut app = start(cx, &tmp, locale, None, window_size_of(window));
            let what = format!("welcome {locale} {window:?}");
            assert_laid_out(
                &mut app,
                "welcome",
                &ids(&["create", "open"]),
                window,
                &what,
            );

            // The text stays inside its cell, over the line that closes the top row.
            let lay = layout::welcome(window.0, window.1 - layout::TITLE_BAR);
            app.cx.update(|win, _| {
                let body = win.find("welcome-body").bounds();
                let logo = win.find("logo").bounds();
                let top = px(layout::TITLE_BAR + lay.top_h);
                assert!(
                    body.bottom() <= top,
                    "{what}: sentence {body:?} under {top:?}"
                );
                assert!(
                    body.top() >= logo.bottom() - px(1.),
                    "{what}: sentence over logo"
                );
                assert!(logo.right() <= px(lay.left_w), "{what}: logo {logo:?}");
                assert!(logo.size.height > px(20.));
                assert!(win.find("python").bounds().right() <= px(window.0));
            });

            // The error and the typed path appear next to the actions, and nothing moves.
            let before = app.cx.update(|win, _| {
                (
                    win.find("create").bounds(),
                    win.find("logo").bounds(),
                    win.find("python").bounds(),
                )
            });
            app.view.update(app.cx, |v, cx| {
                v.apply_choice(false, tmp.path().to_path_buf(), cx);
                v.picker_failed(true, "no portal");
                cx.notify();
            });
            app.cx.run_until_parked();
            app.frame();
            let after = app.cx.update(|win, _| {
                (
                    win.find("create").bounds(),
                    win.find("logo").bounds(),
                    win.find("python").bounds(),
                )
            });
            let cells = app.cx.update(|win, _| {
                (
                    win.find("welcome-actions").bounds(),
                    win.find("welcome-side").bounds(),
                )
            });
            assert_eq!(
                before, after,
                "{what}: showing the field moved something {cells:?}"
            );
            assert_laid_out(
                &mut app,
                "welcome",
                &ids(&["create", "open", "path", "path-submit", "notice"]),
                window,
                &format!("{what} with the typed path"),
            );
            let _ = language;
        }
    }
}

#[gpui_kit::test]
fn home_fits_at_the_three_sizes_expanded_and_collapsed_in_both_languages(cx: &mut TestAppContext) {
    for (locale, _) in [("es", Language::Es), ("en-US", Language::En)] {
        for window in [BIG, MEDIUM, SMALL] {
            for collapsed in [false, true] {
                let tmp = tempfile::tempdir().unwrap();
                let mut app = start(cx, &tmp, locale, Some("Mine"), window_size_of(window));
                app.view
                    .update(app.cx, |v, cx| v.set_sidebar_collapsed(collapsed, cx));
                app.frame();
                let what = format!("home {locale} {window:?} collapsed={collapsed}");
                assert_laid_out(
                    &mut app,
                    "home",
                    &ids(&[
                        "collapse",
                        "nav-home",
                        "nav-settings",
                        "change",
                        "day-field",
                        "clock",
                    ]),
                    window,
                    &what,
                );
                let (w, h) = layout::content(window.0, window.1, collapsed);
                let lay = layout::home(w, h);
                app.cx.update(|win, _| {
                    let field = win.find("day-field").bounds();
                    assert!(
                        (f32::from(field.size.width) - lay.field_w).abs() < 1.,
                        "{what}"
                    );
                    assert!(field.size.height >= px(100.), "{what}: {field:?}");
                    let clock = win.within("clock").find("lettering").bounds();
                    let cell = win.find("clock").bounds();
                    assert!(
                        clock.right() <= cell.right() + px(1.),
                        "{what}: {clock:?} in {cell:?}"
                    );
                });
            }
        }
    }
}

#[gpui_kit::test]
fn a_long_path_is_broken_and_not_cut(cx: &mut TestAppContext) {
    for window in [BIG, SMALL] {
        let tmp = tempfile::tempdir().unwrap();
        let long = "a-folder-with-a-very-long-name-".repeat(5);
        let name = format!("{long}workspace");
        let mut app = start(cx, &tmp, "es", Some(&name), window_size_of(window));
        app.cx.update(|win, _| {
            let path = win.find("workspace-path").bounds();
            let cell = win.find("workspace").bounds();
            let button = win.find("change").bounds();
            assert!(
                path.right() <= cell.right(),
                "{window:?}: {path:?} in {cell:?}"
            );
            assert!(path.left() >= cell.left(), "{window:?}");
            // Beside the button, or over it where the strip is stacked: never under it.
            assert!(
                path.right() <= button.left() || path.bottom() <= button.top(),
                "{window:?}: {path:?} vs {button:?}"
            );
            // More than one line: it was broken.
            assert!(path.size.height > px(20.), "{window:?}: {:?}", path.size);
            assert!(cell.right() <= px(window.0));
        });
        assert_laid_out(&mut app, "home", &ids(&["change"]), window, "long path");
    }
}

#[gpui_kit::test]
fn settings_fit_at_the_three_sizes_expanded_and_collapsed_in_both_languages(
    cx: &mut TestAppContext,
) {
    let mut names: Vec<ElementId> = ids(&[
        "collapse",
        "nav-home",
        "nav-settings",
        "language-system",
        "language-es",
        "language-en",
        "theme-system",
        "theme-light",
        "theme-dark",
        "motion-system",
        "motion-still",
    ]);
    names.extend((0..7_usize).map(|i| ElementId::from(("first-day", i))));
    for (locale, _) in [("es", Language::Es), ("en-US", Language::En)] {
        for window in [BIG, MEDIUM, SMALL] {
            for collapsed in [false, true] {
                let tmp = tempfile::tempdir().unwrap();
                let mut app = start(cx, &tmp, locale, Some("Mine"), window_size_of(window));
                app.view
                    .update(app.cx, |v, cx| v.set_sidebar_collapsed(collapsed, cx));
                app.open_settings();
                let what = format!("settings {locale} {window:?} collapsed={collapsed}");
                assert_laid_out(&mut app, "settings", &names, window, &what);
                // The sample of the week keeps its seven cells side by side.
                app.cx.update(|win, _| {
                    let cells: Vec<_> = (0..7_usize)
                        .map(|i| win.find(("week-day", i)).bounds())
                        .collect();
                    for pair in cells.windows(2) {
                        assert!(pair[0].right() <= pair[1].left() + px(1.), "{what}");
                    }
                    assert!(cells[6].right() <= px(window.0), "{what}");
                });
            }
        }
    }
}

#[gpui_kit::test]
fn the_settings_grid_fills_what_the_rows_leave(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    // A window tall enough for everything: what is left over is grid, down to the bottom.
    let mut app = start(cx, &tmp, "es", Some("Mine"), window_size(1200., 1800.));
    app.open_settings();
    app.cx.update(|win, _| {
        let grid = win.find("settings-grid").bounds();
        assert!(grid.size.height > px(100.), "{grid:?}");
        assert!((f32::from(grid.bottom()) - 1800.).abs() < 1., "{grid:?}");
    });
}

// ---------------------------------------------------------------------------------------
// Corrections after using the application on Windows

/// What a screen reader is given, as the platform sees it.
fn a11y_tree(app: &mut Started) -> String {
    app.cx
        .update(|window, _| window.debug_a11y_tree_json().unwrap_or_default())
}

fn assert_in_tree(tree: &str, names: &[&str], what: &str) {
    for name in names {
        assert!(
            tree.contains(name),
            "{what}: the tree lacks {name:?}\n{tree}"
        );
    }
}

#[gpui_kit::test]
fn a_screen_reader_finds_every_panel_however_much_the_field_moves(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = start(cx, &tmp, "es", Some("Mine"), window_size_of(BIG));
    app.cx.simulate_accessibility_activation();
    app.cx.run_until_parked();
    for _ in 0..6 {
        app.pass(Duration::from_millis(84));
    }
    let l = Language::Es;
    assert_in_tree(
        &a11y_tree(&mut app),
        &[
            text::nav_home(l),
            text::nav_settings(l),
            text::sidebar_collapse(l),
            "10:42",
        ],
        "Home",
    );

    app.click("change");
    app.cx.simulate_accessibility_activation();
    for _ in 0..6 {
        app.pass(Duration::from_millis(84));
    }
    assert_in_tree(
        &a11y_tree(&mut app),
        &[text::welcome_title(l), text::python_label(l)],
        "welcome",
    );
}

#[gpui_kit::test]
fn a_screen_reader_that_arrives_with_the_motion_stopped_finds_everything(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut prefs = open_productivity_core::Preferences::default();
    prefs.motion = MotionPreference::Still;
    std::fs::create_dir_all(tmp.path().join("config")).unwrap();
    prefs.save(&tmp.path().join("config")).unwrap();
    let mut app = start(cx, &tmp, "en-US", Some("Mine"), window_size_of(BIG));
    assert!(!app.is_moving());
    app.cx.simulate_accessibility_activation();
    app.cx.run_until_parked();
    app.frame();
    let l = Language::En;
    assert_in_tree(
        &a11y_tree(&mut app),
        &[
            text::nav_home(l),
            text::nav_settings(l),
            text::sidebar_collapse(l),
            "10:42",
        ],
        "Home, still",
    );
}

#[gpui_kit::test]
fn the_widgets_start_under_the_top_row_and_the_workspace_strip_is_at_the_foot(
    cx: &mut TestAppContext,
) {
    for window in [BIG, MEDIUM, SMALL] {
        for collapsed in [false, true] {
            let tmp = tempfile::tempdir().unwrap();
            let mut app = start(cx, &tmp, "es", Some("Mine"), window_size_of(window));
            app.view
                .update(app.cx, |v, cx| v.set_sidebar_collapsed(collapsed, cx));
            app.frame();
            let (w, h) = layout::content(window.0, window.1, collapsed);
            let lay = layout::home(w, h);
            let wide = layout::widgets(w, h, lay.top_h);
            let what = format!("{window:?} collapsed={collapsed}");
            app.cx.update(|win, _| {
                let pending = win.find("pending").bounds();
                let overdue = win.find("overdue").bounds();
                let info = win.find("workspace").bounds();
                let grid = win.find("home-grid").bounds();
                let left = layout::nav_width(collapsed);
                let top_row_bottom = layout::TITLE_BAR + lay.top_h + 1.;
                assert!(
                    (f32::from(pending.top()) - top_row_bottom).abs() < 1.,
                    "{what}: {pending:?} vs {top_row_bottom}"
                );
                assert!((f32::from(pending.left()) - left).abs() < 1., "{what}");
                assert!(
                    (f32::from(pending.size.height) - wide.h).abs() < 1.,
                    "{what}"
                );
                if wide.stacked {
                    assert!((f32::from(overdue.top()) - f32::from(pending.bottom())).abs() < 1.);
                } else {
                    assert!((f32::from(overdue.left()) - f32::from(pending.right())).abs() < 1.);
                    assert!((f32::from(overdue.top()) - f32::from(pending.top())).abs() < 1.);
                    assert!((f32::from(overdue.right()) - window.0).abs() < 1., "{what}");
                }
                // The grid fills what is left between the widgets and the strip.
                assert!(grid.top() >= overdue.bottom() - px(1.), "{what}");
                assert!(
                    (f32::from(info.top()) - f32::from(grid.bottom())).abs() < 1.,
                    "{what}"
                );
                assert!((f32::from(info.left()) - left).abs() < 1., "{what}");
                assert!((f32::from(info.right()) - window.0).abs() < 1., "{what}");
                // Where nothing scrolls, the strip goes down to the bottom edge.
                if lay.top_h + 1. + wide.h + layout::HOME_FOOTER <= h {
                    assert!(
                        (f32::from(info.bottom()) - window.1).abs() < 1.,
                        "{what}: {info:?}"
                    );
                }
            });
        }
    }
}

#[gpui_kit::test]
fn both_welcome_actions_show_whole_without_scrolling(cx: &mut TestAppContext) {
    for locale in ["es", "en-US"] {
        for window in [MEDIUM, SMALL, (1000., 750.), BIG] {
            let tmp = tempfile::tempdir().unwrap();
            let app = start(cx, &tmp, locale, None, window_size_of(window));
            app.cx.update(|win, _| {
                let create = win.find("create").bounds();
                let open = win.find("open").bounds();
                let what = format!("{locale} {window:?}");
                for b in [create, open] {
                    assert!(
                        b.left() >= px(0.) && b.right() <= px(window.0),
                        "{what}: {b:?}"
                    );
                    assert!(
                        b.top() >= px(0.) && b.bottom() <= px(window.1),
                        "{what}: {b:?}"
                    );
                    assert!(b.size.width >= px(200.), "{what}: {b:?}");
                }
                assert!(!overlaps(create, open), "{what}");
                if window == MEDIUM || window == SMALL {
                    // Side by side in the low windows.
                    assert!(
                        (f32::from(create.top()) - f32::from(open.top())).abs() < 1.,
                        "{what}"
                    );
                }
                // The logotype and the sentence keep inside what is over the actions.
                let body = win.find("welcome-body").bounds();
                assert!(
                    body.bottom() <= create.top(),
                    "{what}: {body:?} over {create:?}"
                );
                assert!(
                    win.find("logo").bounds().top() >= px(layout::TITLE_BAR),
                    "{what}"
                );
            });
        }
    }
}

#[gpui_kit::test]
fn the_heading_of_a_settings_group_is_as_tall_as_its_rows(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = start(cx, &tmp, "es", Some("Mine"), window_size_of(BIG));
    app.open_settings();
    app.cx.update(|win, _| {
        for group in ["group-device", "group-workspace"] {
            let whole = win.find(group).bounds();
            let intro = win.find(format!("{group}-intro")).bounds();
            assert!((f32::from(intro.top()) - f32::from(whole.top())).abs() < 1.);
            assert!(
                (f32::from(intro.bottom()) - f32::from(whole.bottom())).abs() < 2.,
                "{group}: {intro:?} in {whole:?}"
            );
        }
    });
}

/// On Linux the application draws the frame of the window, with a shadow inside its bounds.
#[gpui_kit::test]
fn the_welcome_fits_inside_the_frame_the_application_draws(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = start(cx, &tmp, "es", None, window_size_of(BIG));
    let window = app.cx.update(|win, _| win.window_handle());
    app.cx.simulate_window_decorations_change(
        window,
        Decorations::Client {
            tiling: Tiling::default(),
        },
    );
    app.frame();
    app.cx.update(|win, _| {
        let inset = px(21.);
        let python = win.find("python").bounds();
        assert!(python.right() <= px(BIG.0) - inset, "{python:?}");
        for id in ["create", "open"] {
            let b = win.find(id).bounds();
            assert!(
                b.left() >= inset && b.bottom() <= px(BIG.1) - inset,
                "{id}: {b:?}"
            );
        }
    });
}

/// The corners of the window: round where the application draws its frame, square where the
/// window touches an edge it is docked to or the system draws the frame.
#[gpui_kit::test]
fn the_window_corners_are_round_unless_they_touch_a_docked_edge(cx: &mut TestAppContext) {
    use gpui_kit::component::window_corner_radii;
    let tmp = tempfile::tempdir().unwrap();
    let mut app = start(cx, &tmp, "es", None, window_size_of(BIG));
    let window = app.cx.update(|win, _| win.window_handle());
    let r = px(8.);
    let corners = |app: &mut Started| {
        app.frame();
        app.cx.update(|win, cx| {
            let c = window_corner_radii(win, cx);
            [c.top_left, c.top_right, c.bottom_left, c.bottom_right]
        })
    };
    // The system draws the frame: nothing to round.
    assert_eq!(corners(&mut app), [px(0.); 4]);
    for (tiling, expected) in [
        (Tiling::default(), [r; 4]),
        (Tiling::tiled(), [px(0.); 4]),
        (
            Tiling {
                left: true,
                ..Tiling::default()
            },
            [px(0.), r, px(0.), r],
        ),
        (
            Tiling {
                top: true,
                ..Tiling::default()
            },
            [px(0.), px(0.), r, r],
        ),
        (
            Tiling {
                bottom: true,
                right: true,
                ..Tiling::default()
            },
            [r, px(0.), px(0.), px(0.)],
        ),
    ] {
        app.cx
            .simulate_window_decorations_change(window, Decorations::Client { tiling });
        assert_eq!(corners(&mut app), expected, "{tiling:?}");
    }
}

#[cfg(test)]
mod choose;
mod date_picker;
mod drag;
#[cfg(test)]
mod eisenhower;
mod empty_lists;
mod export;
#[cfg(test)]
mod focus;
mod groups;
mod home_widgets;
mod kanban;
mod lists;
mod motion;
mod motion_rows;
#[cfg(test)]
mod palette;
#[cfg(test)]
mod quick_add;
#[cfg(test)]
mod recent;
#[cfg(test)]
mod repeat;
#[cfg(test)]
mod search;
#[cfg(test)]
mod subtasks;
mod sync;
#[cfg(test)]
mod task_detail;
mod tasks;
mod undo;
mod week;
