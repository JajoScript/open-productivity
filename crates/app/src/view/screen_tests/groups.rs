// SPDX-License-Identifier: GPL-3.0-or-later

//! The panel of the tasks and the groups: where the panel goes at each width, making,
//! renaming and deleting groups, what a group shows and how the tree is walked.

use gpui_kit::Role;
use open_productivity_core::{GroupId, Language};

use super::tasks::{add, click, has_focus, key, mark, row};
use super::*;
use crate::screens::tasks::task_panel::{group_chevron_id, group_more_id, group_row_id};
use crate::state::{Section, TaskList};

/// A workspace with "Hogar", its subgroups "Cocina" and "Oficina", and "Universidad"; tasks
/// in the inbox and in each but "Oficina", and one of "Cocina" completed.
pub(super) fn seed(tmp: &tempfile::TempDir) {
    let mut session = Session::start(dirs(tmp), None);
    session.create(&tmp.path().join("ws").join("Mine"));
    let home = session.add_group("Hogar", None).unwrap();
    let kitchen = session.add_group("Cocina", Some(home)).unwrap();
    session.add_group("Oficina", Some(home)).unwrap();
    let university = session.add_group("Universidad", None).unwrap();
    for (title, group) in [
        ("Dentista", None),
        ("Ampolleta", Some(home)),
        ("Arriendo", Some(home)),
        ("Limonero", Some(kitchen)),
        ("Refrigerador", Some(kitchen)),
        ("Informe", Some(university)),
    ] {
        session.add_task_in(title, group, None).unwrap();
    }
    let done = session
        .add_task_in("Comprar gas", Some(kitchen), None)
        .unwrap();
    session.set_task_completed(&done, true, &jiff::ZonedDateTime::now());
}

/// The application on the inbox of the workspace `seed` made.
pub(super) fn open<'a>(
    cx: &'a mut TestAppContext,
    tmp: &tempfile::TempDir,
    locale: &str,
    window: (f32, f32),
) -> Started<'a> {
    let mut app = start(cx, tmp, locale, None, window_size(window.0, window.1));
    app.cx.run_until_parked();
    app.frame();
    key(&mut app, "ctrl-2");
    app
}

pub(super) fn group(app: &mut Started, name: &str) -> GroupId {
    app.view.read_with(app.cx, |v, _| {
        v.session
            .groups()
            .iter()
            .find(|group| group.name == name)
            .unwrap_or_else(|| panic!("no group {name:?}"))
            .id
    })
}

fn group_row(app: &mut Started, name: &str) -> ElementId {
    group_row_id(group(app, name))
}

pub(super) fn shown(app: &mut Started) -> Vec<String> {
    app.view.read_with(app.cx, |v, _| {
        v.shown_rows()
            .iter()
            .map(|(_, id)| {
                let task = v.session.tasks().iter().find(|task| task.id == *id);
                task.unwrap().title.clone()
            })
            .collect()
    })
}

fn names(app: &mut Started) -> Vec<String> {
    app.view.read_with(app.cx, |v, _| {
        v.session.groups().iter().map(|g| g.name.clone()).collect()
    })
}

fn section(app: &mut Started) -> Section {
    app.view.read_with(app.cx, |v, _| v.session.section)
}

/// Writes over what the field of a group's name has, and presses Enter.
fn name_it(app: &mut Started, name: &str) {
    key(app, "ctrl-a");
    key(app, "backspace");
    app.cx.update(|window, cx| {
        window.input(name, cx);
        window.press("enter", cx);
    });
    app.frame();
}

#[gpui_kit::test]
fn the_panel_is_beside_the_list_or_over_it_as_the_width_allows(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        // Right of the sidebar: 640, where it just fits.
        let mut app = open(cx, &tmp, locale, (824., 600.));
        assert!(app.present("task-panel"));
        assert!(!app.present("lists"));
        assert!(!app.present("panel-close"));
        // One pixel less.
        app.cx.simulate_resize(window_size(823., 600.));
        app.frame();
        assert!(!app.present("task-panel"));
        assert_eq!(app.label("lists"), text::lists_button(language));
        let expanded =
            |app: &mut Started| app.cx.update(|window, _| window.find("lists").expanded());
        assert_eq!(expanded(&mut app), Some(false));
        tab_to(&mut app, "lists");
        key(&mut app, "enter");
        assert!(app.present("task-panel"));
        assert_eq!(expanded(&mut app), Some(true));
        assert!(has_focus(&mut app, "nav-inbox"));
        app.cx.update(|window, _| {
            let panel = window.find("task-panel").bounds();
            assert_eq!(panel.size.width, px(240.));
            assert_eq!(panel.left(), px(184.));
        });
        // Esc, the close button and pressing outside put it away.
        key(&mut app, "escape");
        app.frame();
        assert!(!app.present("task-panel"));
        assert!(has_focus(&mut app, "lists"));
        click(&mut app, "lists");
        click(&mut app, "panel-close");
        app.frame();
        assert!(!app.present("task-panel"));
        assert!(has_focus(&mut app, "lists"));
        click(&mut app, "lists");
        app.cx.update(|window, cx| {
            window.click_at("tasks", point(px(500.), px(400.)), cx);
        });
        app.frame();
        assert!(!app.present("task-panel"));
        // Choosing a list or a group too.
        click(&mut app, "lists");
        click(&mut app, "nav-all");
        app.frame();
        assert!(!app.present("task-panel"));
        assert_eq!(section(&mut app), Section::Tasks(TaskList::All));
        assert!(has_focus(&mut app, "lists"));
        click(&mut app, "lists");
        let home = group_row(&mut app, "Hogar");
        click(&mut app, home);
        app.frame();
        assert!(!app.present("task-panel"));
        assert_eq!(app.label("tasks-title"), "Hogar");
        // Widened, it is beside the list and nothing is left over it.
        click(&mut app, "lists");
        app.cx.simulate_resize(window_size(1200., 760.));
        app.frame();
        app.frame();
        assert!(!app.present("lists"));
        app.cx.update(|window, _| {
            assert_eq!(window.find("task-panel").bounds().size.width, px(200.));
        });
        app.cx.simulate_resize(window_size(SMALL.0, SMALL.1));
        app.frame();
        assert!(!app.present("task-panel"));
    }
}

#[gpui_kit::test]
fn tasks_goes_back_to_what_was_seen_last(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = start(cx, &tmp, "es", None, window_size(BIG.0, BIG.1));
    app.cx.run_until_parked();
    app.frame();
    assert!(!app.present("task-panel"));
    click(&mut app, "nav-tasks");
    assert_eq!(section(&mut app), Section::Tasks(TaskList::Today));
    let kitchen = group_row_id(group(&mut app, "Cocina"));
    let chevron = group_chevron_id(group(&mut app, "Hogar"));
    click(&mut app, chevron);
    click(&mut app, kitchen);
    let seen = section(&mut app);
    click(&mut app, "nav-home");
    assert!(!app.present("task-panel"));
    click(&mut app, "nav-tasks");
    assert_eq!(section(&mut app), seen);
    // Collapsed, the sidebar keeps only the modules.
    key(&mut app, "ctrl-b");
    for id in ["nav-home", "nav-tasks", "nav-settings"] {
        assert!(app.present(id), "{id}");
    }
}

#[gpui_kit::test]
fn a_group_shows_its_tasks_and_a_section_for_each_subgroup(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = open(cx, &tmp, locale, BIG);
        let home = group_row(&mut app, "Hogar");
        assert_eq!(
            app.label(home.clone()),
            text::group_row_name(language, "Hogar", 4)
        );
        click(&mut app, home);
        assert_eq!(app.label("tasks-title"), "Hogar");
        assert!(!app.present("tasks-note"));
        assert!(!app.present("tasks-parent"));
        assert_eq!(app.label("tasks-count"), text::pending_count(language, 4));
        assert_eq!(
            shown(&mut app),
            ["Ampolleta", "Arriendo", "Limonero", "Refrigerador"]
        );
        assert_eq!(app.label(("tasks-day", 1_usize)), "Cocina, 2");
        assert_eq!(app.label(("tasks-day", 2_usize)), "Oficina, 0");
        click(&mut app, "tasks-completed-toggle");
        assert_eq!(shown(&mut app).last().unwrap(), "Comprar gas");
        // What is written here is of the group.
        add(&mut app, "Regar");
        let new = app.view.read_with(app.cx, |v, _| {
            let task = v.session.tasks().iter().find(|t| t.title == "Regar");
            task.unwrap().group
        });
        assert_eq!(new, Some(group(&mut app, "Hogar")));
        // A subgroup says where it is, and goes back there.
        let chevron = group_chevron_id(group(&mut app, "Hogar"));
        click(&mut app, chevron);
        let kitchen = group_row(&mut app, "Cocina");
        click(&mut app, kitchen);
        assert_eq!(app.label("tasks-title"), "Cocina");
        assert_eq!(app.label("tasks-parent"), "Hogar ›");
        assert_eq!(shown(&mut app), ["Limonero", "Refrigerador"]);
        add(&mut app, "Horno");
        assert_eq!(shown(&mut app), ["Limonero", "Refrigerador", "Horno"]);
        click(&mut app, "tasks-parent");
        assert_eq!(app.label("tasks-title"), "Hogar");
    }
}

#[gpui_kit::test]
fn the_other_lists_say_the_group_of_each_task(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    assert_eq!(shown(&mut app), ["Dentista"]);
    key(&mut app, "ctrl-4");
    assert_eq!(
        shown(&mut app),
        [
            "Dentista",
            "Ampolleta",
            "Arriendo",
            "Limonero",
            "Refrigerador",
            "Informe"
        ]
    );
    for (at, heading) in [
        "Entrada, 1",
        "Hogar, 2",
        "Hogar › Cocina, 2",
        "Universidad, 1",
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(app.label(("tasks-day", at)), heading);
    }
    let limonero = row(&mut app, "Limonero");
    assert_eq!(app.label(limonero.clone()), "Limonero");
    click(&mut app, limonero.clone());
    click(&mut app, "date-input");
    app.cx.update(|window, cx| {
        window.input("hoy", cx);
        window.press("enter", cx);
    });
    app.frame();
    for list in ["ctrl-1", "ctrl-3"] {
        key(&mut app, list);
        assert_eq!(app.label(limonero.clone()), "Limonero, Hogar › Cocina");
    }
}

#[gpui_kit::test]
fn groups_are_made_and_renamed_in_the_panel(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = open(cx, &tmp, locale, BIG);
        click(&mut app, "group-new");
        assert!(app.present("group-field"));
        assert!(!app.present("group-error"));
        app.cx.update(|window, cx| window.press("enter", cx));
        app.frame();
        assert_eq!(app.label("group-error"), text::group_name_empty(language));
        name_it(&mut app, "hogar");
        assert_eq!(app.label("group-error"), text::group_name_taken(language));
        // What was written stays; more of it makes it another name.
        app.cx.update(|window, cx| {
            window.input(" dos", cx);
            window.press("enter", cx);
        });
        app.frame();
        assert!(!app.present("group-field"));
        assert!(names(&mut app).contains(&"hogar dos".to_string()));
        let new = group_row(&mut app, "hogar dos");
        assert!(has_focus(&mut app, new.clone()));

        // Esc leaves it as it was.
        click(&mut app, "group-new");
        key(&mut app, "escape");
        assert!(!app.present("group-field"));
        assert!(has_focus(&mut app, "group-new"));
        assert_eq!(names(&mut app).len(), 5);

        key(&mut app, "tab");
        let home = group_row(&mut app, "Hogar");
        tab_to(&mut app, home.clone());
        key(&mut app, "f2");
        key(&mut app, "escape");
        assert!(has_focus(&mut app, home.clone()));
        key(&mut app, "f2");
        name_it(&mut app, "Casa");
        assert!(has_focus(&mut app, home.clone()));
        assert!(app.label(home.clone()).starts_with("Casa, "));

        // A subgroup, from the menu; the parent opens.
        key(&mut app, "shift-f10");
        assert!(app.present("group-menu"));
        assert!(has_focus(&mut app, "group-menu-sub"));
        key(&mut app, "enter");
        name_it(&mut app, "Baño");
        let bath = group_row(&mut app, "Baño");
        assert!(has_focus(&mut app, bath.clone()));
        app.cx.update(|window, _| {
            assert_eq!(window.find(home.clone()).expanded(), Some(true));
        });
        // A subgroup cannot have its own.
        key(&mut app, "menu");
        assert!(app.present("group-menu"));
        assert!(!app.present("group-menu-sub"));
        assert!(has_focus(&mut app, "group-menu-rename"));
        key(&mut app, "down");
        assert!(has_focus(&mut app, "group-menu-out"));
        key(&mut app, "down");
        assert!(has_focus(&mut app, "group-menu-delete"));
        key(&mut app, "down");
        assert!(has_focus(&mut app, "group-menu-rename"));
        key(&mut app, "escape");
        assert!(!app.present("group-menu"));
        assert!(has_focus(&mut app, bath));

        // The button of the row opens it and closes it.
        click(&mut app, home.clone());
        let more = group_more_id(group(&mut app, "Casa"));
        click(&mut app, more.clone());
        assert!(app.present("group-menu"));
        click(&mut app, more);
        app.frame();
        assert!(!app.present("group-menu"));
    }
}

#[gpui_kit::test]
fn deleting_a_group_asks_first_and_keeps_its_tasks(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = open(cx, &tmp, locale, BIG);
        let chevron = group_chevron_id(group(&mut app, "Hogar"));
        click(&mut app, chevron);
        let kitchen = group_row(&mut app, "Cocina");
        click(&mut app, kitchen);
        let home = group_row(&mut app, "Hogar");
        let more = group_more_id(group(&mut app, "Hogar"));
        tab_to(&mut app, home.clone());
        key(&mut app, "shift-f10");
        click(&mut app, "group-menu-delete");
        // The completed one goes to the inbox too.
        assert_eq!(
            app.label("group-confirm"),
            text::delete_group_question(language, "Hogar", 2, 5)
        );
        app.cx.update(|window, _| {
            assert_eq!(window.find("group-confirm").role(), Some(Role::AlertDialog));
        });
        assert!(has_focus(&mut app, "group-cancel"));
        key(&mut app, "escape");
        assert!(!app.present("group-confirm"));
        assert!(has_focus(&mut app, home.clone()));
        assert!(app.present(more));

        key(&mut app, "shift-f10");
        click(&mut app, "group-menu-delete");
        click(&mut app, "group-delete");
        assert_eq!(names(&mut app), ["Universidad"]);
        // It was on screen: the inbox takes its place.
        assert_eq!(section(&mut app), Section::Tasks(TaskList::Inbox));
        assert_eq!(shown(&mut app).len(), 5);
        let university = group_row(&mut app, "Universidad");
        assert!(has_focus(&mut app, university));
    }
    assert_eq!(
        text::delete_group_question(Language::Es, "Hogar", 2, 5),
        "Se elimina Hogar y sus 2 subgrupos. Sus 5 tareas pasan a Entrada."
    );
    assert_eq!(
        text::delete_group_question(Language::Es, "Hogar", 1, 1),
        "Se elimina Hogar y su subgrupo. Su tarea pasa a Entrada."
    );
    assert_eq!(
        text::delete_group_question(Language::Es, "Hogar", 0, 0),
        "Se elimina Hogar."
    );
}

#[gpui_kit::test]
fn the_tree_is_walked_and_told_and_stays_open(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    {
        let mut app = open(cx, &tmp, "es", BIG);
        let [home, university] = ["Hogar", "Universidad"].map(|name| group_row(&mut app, name));
        let kitchen = group_row(&mut app, "Cocina");
        let tree = |app: &mut Started, id: &ElementId| {
            app.cx.update(|window, _| {
                let found = window.find(id.clone());
                assert_eq!(found.role(), Some(Role::TreeItem));
                found.expanded()
            })
        };
        assert_eq!(tree(&mut app, &home), Some(false));
        assert_eq!(tree(&mut app, &university), None);
        assert!(!app.present(kitchen.clone()));
        tab_to(&mut app, home.clone());
        key(&mut app, "right");
        assert_eq!(tree(&mut app, &home), Some(true));
        key(&mut app, "right");
        assert!(has_focus(&mut app, kitchen.clone()));
        key(&mut app, "down");
        key(&mut app, "down");
        assert!(has_focus(&mut app, university.clone()));
        key(&mut app, "up");
        key(&mut app, "left");
        assert!(has_focus(&mut app, home.clone()));
        key(&mut app, "left");
        assert!(!app.present(kitchen.clone()));
        key(&mut app, "down");
        assert!(has_focus(&mut app, university));
        key(&mut app, "up");
        key(&mut app, "right");
        key(&mut app, "enter");
        assert_eq!(app.label("tasks-title"), "Hogar");
    }
    let mut again = open(cx, &tmp, "es", BIG);
    let kitchen = group_row(&mut again, "Cocina");
    assert!(again.present(kitchen));
}

#[gpui_kit::test]
fn a_long_name_and_a_low_window_leave_everything_reachable(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let long = "Un nombre de grupo larguísimo que no cabe de ninguna manera en el panel";
    {
        let mut session = Session::start(dirs(&tmp), None);
        session.create(&tmp.path().join("ws").join("Other"));
        let id = session.add_group(long, None).unwrap();
        for n in 0..12 {
            session.add_group(&format!("Grupo {n}"), None).unwrap();
        }
        session.add_task_in("Una", Some(id), None).unwrap();
    }
    let mut app = start(cx, &tmp, "es", None, window_size(SMALL.0, SMALL.1));
    app.cx.run_until_parked();
    app.view.update(app.cx, |v, cx| {
        v.apply_choice(false, tmp.path().join("ws").join("Other"), cx)
    });
    app.cx.run_until_parked();
    app.frame();
    key(&mut app, "ctrl-2");
    click(&mut app, "lists");
    let row = group_row(&mut app, long);
    assert_eq!(app.label(row.clone()), format!("{long}, 1 pendiente"));
    app.cx.update(|window, _| {
        let found = window.find(row.clone()).bounds();
        assert!(found.right() <= px(184. + 240.), "{found:?}");
    });
    let last = group_row(&mut app, "Grupo 11");
    tab_to(&mut app, last.clone());
    app.frame();
    app.cx.update(|window, _| {
        let found = window.find(last.clone()).bounds();
        assert!(found.bottom() <= px(SMALL.1), "{found:?}");
    });
    // Back up with the arrows, which scroll too.
    for _ in 0..12 {
        key(&mut app, "up");
    }
    assert!(has_focus(&mut app, row));
    key(&mut app, "enter");
    app.frame();
    let one = mark(&mut app, "Una");
    assert!(app.present(one));
}

fn group_of(app: &mut Started, title: &str) -> Option<String> {
    app.view.read_with(app.cx, |v, _| {
        let task = v.session.tasks().iter().find(|task| task.title == title);
        let id = task.unwrap().group?;
        Some(v.session.group(id).unwrap().name.clone())
    })
}

fn announced(app: &mut Started) -> String {
    app.view
        .read_with(app.cx, |v, _| v.announcement.to_string())
}

fn write(app: &mut Started, text: &str) {
    app.cx.run_until_parked();
    app.frame();
    app.cx.update(|window, cx| window.input(text, cx));
    app.frame();
}

#[gpui_kit::test]
fn a_task_is_moved_from_the_field_of_its_detail(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = open(cx, &tmp, locale, BIG);
        let dentist = row(&mut app, "Dentista");
        click(&mut app, dentist.clone());
        let inbox = text::list_title(language, TaskList::Inbox);
        assert_eq!(
            app.label("detail-group"),
            format!("{}: {inbox}", text::group_label(language))
        );
        app.cx.update(|window, _| {
            let field = window.find("detail-group").bounds();
            assert!(field.bottom() < window.find("date-input").bounds().top());
        });
        tab_to(&mut app, "detail-group");
        key(&mut app, "enter");
        assert!(app.present("move-picker"));
        assert_eq!(app.label(("move-option", 0_usize)), inbox);
        assert_eq!(app.label(("move-option", 2_usize)), "Hogar › Cocina");
        // Esc only closes the list.
        key(&mut app, "escape");
        assert!(!app.present("move-picker"));
        assert!(app.present("detail"));
        assert!(has_focus(&mut app, "detail-group"));
        // Choosing where it is changes nothing.
        key(&mut app, "enter");
        key(&mut app, "enter");
        assert!(!app.present("move-picker"));
        assert_eq!(group_of(&mut app, "Dentista"), None);
        // Filtering ignores case and accents; where it is stays listed.
        key(&mut app, "enter");
        write(&mut app, "CÓCINA");
        assert_eq!(app.label(("move-option", 0_usize)), inbox);
        assert_eq!(app.label(("move-option", 1_usize)), "Hogar › Cocina");
        assert!(!app.present(("move-option", 2_usize)));
        key(&mut app, "enter");
        assert_eq!(group_of(&mut app, "Dentista").as_deref(), Some("Cocina"));
        // Out of the list at once; its detail stays, with the focus.
        assert!(!app.present(dentist));
        assert!(app.present("detail"));
        assert!(has_focus(&mut app, "detail-group"));
        // The arrows walk the options, around.
        key(&mut app, "enter");
        key(&mut app, "down");
        key(&mut app, "enter");
        assert_eq!(group_of(&mut app, "Dentista").as_deref(), Some("Oficina"));
        click(&mut app, "detail-group");
        click(&mut app, ("move-option", 1_usize));
        assert_eq!(group_of(&mut app, "Dentista").as_deref(), Some("Hogar"));
    }
}

#[gpui_kit::test]
fn a_row_is_moved_with_the_keyboard_and_the_focus_goes_on(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    let home = group_row(&mut app, "Hogar");
    click(&mut app, home);
    let (first, next) = (row(&mut app, "Ampolleta"), row(&mut app, "Arriendo"));
    tab_to(&mut app, first.clone());
    key(&mut app, "ctrl-shift-m");
    assert!(app.present("move-picker"));
    key(&mut app, "escape");
    assert!(has_focus(&mut app, first.clone()));
    key(&mut app, "ctrl-shift-m");
    write(&mut app, "univ");
    key(&mut app, "enter");
    app.frame();
    assert_eq!(
        group_of(&mut app, "Ampolleta").as_deref(),
        Some("Universidad")
    );
    assert!(!app.present(first));
    assert!(has_focus(&mut app, next));
    // At the end of where it went.
    let university = group_row(&mut app, "Universidad");
    click(&mut app, university);
    assert_eq!(shown(&mut app), ["Informe", "Ampolleta"]);
}

#[gpui_kit::test]
fn tasks_are_ordered_with_alt_and_the_arrows_inside_their_part(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = open(cx, &tmp, locale, BIG);
        let home = group_row(&mut app, "Hogar");
        click(&mut app, home);
        let bulb = row(&mut app, "Ampolleta");
        tab_to(&mut app, bulb.clone());
        key(&mut app, "alt-up");
        assert!(announced(&mut app).is_empty());
        key(&mut app, "alt-down");
        assert_eq!(
            shown(&mut app),
            ["Arriendo", "Ampolleta", "Limonero", "Refrigerador"]
        );
        assert!(has_focus(&mut app, bulb.clone()));
        assert_eq!(
            announced(&mut app),
            text::moved_to(language, "Ampolleta", 2, 2)
        );
        // Not into the section of a subgroup.
        key(&mut app, "alt-down");
        assert_eq!(shown(&mut app)[1], "Ampolleta");
        let fridge = row(&mut app, "Refrigerador");
        tab_to(&mut app, fridge.clone());
        key(&mut app, "alt-up");
        assert_eq!(
            shown(&mut app),
            ["Arriendo", "Ampolleta", "Refrigerador", "Limonero"]
        );
        assert!(has_focus(&mut app, fridge));
        // The other lists are not ordered by hand.
        key(&mut app, "ctrl-4");
        let before = shown(&mut app);
        tab_to(&mut app, bulb);
        key(&mut app, "alt-up");
        assert_eq!(shown(&mut app), before);
    }
}

#[gpui_kit::test]
fn groups_are_ordered_with_alt_and_the_arrows_among_their_siblings(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    {
        let mut app = open(cx, &tmp, "es", BIG);
        let home = group_row(&mut app, "Hogar");
        tab_to(&mut app, home.clone());
        key(&mut app, "alt-down");
        assert!(has_focus(&mut app, home.clone()));
        assert_eq!(announced(&mut app), "Hogar: posición 2 de 2");
        key(&mut app, "right");
        key(&mut app, "right");
        let kitchen = group_row(&mut app, "Cocina");
        assert!(has_focus(&mut app, kitchen.clone()));
        key(&mut app, "alt-up");
        key(&mut app, "alt-down");
        assert!(has_focus(&mut app, kitchen));
        assert_eq!(announced(&mut app), "Cocina: posición 2 de 2");
    }
    let session = {
        let mut session = Session::start(dirs(&tmp), None);
        session.create(&tmp.path().join("ws").join("Mine"));
        session
    };
    let order: Vec<_> = session.groups().iter().map(|g| g.name.as_str()).collect();
    assert_eq!(order, ["Universidad", "Hogar", "Oficina", "Cocina"]);
}

#[gpui_kit::test]
fn the_list_of_groups_fits_a_small_window_and_the_inbox_is_ordered(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", SMALL);
    add(&mut app, "Pan");
    let (dentist, bread) = (row(&mut app, "Dentista"), row(&mut app, "Pan"));
    tab_to(&mut app, bread.clone());
    key(&mut app, "alt-up");
    assert_eq!(shown(&mut app), ["Pan", "Dentista"]);
    assert!(has_focus(&mut app, bread));
    let inside = |app: &mut Started| {
        app.cx.update(|window, _| {
            let list = window.find("move-picker").bounds();
            let view = window.viewport_size();
            assert!(list.left() >= px(0.) && list.right() <= view.width);
            assert!(list.top() >= px(0.) && list.bottom() <= view.height);
        });
    };
    // From a row, and from the field of the detail that takes the place of the list.
    tab_to(&mut app, dentist.clone());
    key(&mut app, "ctrl-shift-m");
    inside(&mut app);
    key(&mut app, "escape");
    click(&mut app, dentist);
    click(&mut app, "detail-group");
    inside(&mut app);
}

/// Opens the panel over the list and the menu of a group in it.
fn menu_over(app: &mut Started, name: &str) {
    if !app.present("task-panel") {
        click(app, "lists");
    }
    let id = group_row(app, name);
    tab_to(app, id);
    key(app, "shift-f10");
    assert!(app.present("group-menu"));
}

#[gpui_kit::test]
fn the_menu_of_a_group_works_with_the_pointer_over_the_panel(cx: &mut TestAppContext) {
    for window in [SMALL, MEDIUM] {
        for (item, opens) in [
            ("group-menu-sub", "group-field"),
            ("group-menu-rename", "group-field"),
            ("group-menu-delete", "group-confirm"),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            seed(&tmp);
            let mut app = open(cx, &tmp, "es", window);
            menu_over(&mut app, "Hogar");
            // It reaches beyond the panel, which is what matters here.
            app.cx.update(|window, _| {
                let panel = window.find("task-panel").bounds();
                assert!(window.find(item).bounds().center().x > panel.right());
            });
            click(&mut app, item);
            app.frame();
            assert!(app.present("task-panel"), "{item} {window:?}");
            assert!(app.present(opens), "{item} {window:?}");
            assert!(!app.present("group-menu"));
        }
        // Outside both, both close.
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = open(cx, &tmp, "es", window);
        menu_over(&mut app, "Hogar");
        app.cx.update(|window, cx| {
            window.click_at("tasks", point(px(500.), px(400.)), cx);
        });
        app.frame();
        app.frame();
        assert!(!app.present("group-menu"));
        assert!(!app.present("task-panel"));
    }
}

fn tree(app: &mut Started) -> Vec<String> {
    app.view.read_with(app.cx, |v, _| {
        v.session
            .groups()
            .iter()
            .map(|group| v.group_path(group.id))
            .collect()
    })
}

#[gpui_kit::test]
fn alt_and_the_side_arrows_nest_a_group_and_take_it_out(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = open(cx, &tmp, locale, BIG);
        let before = tree(&mut app);
        let home = group_row(&mut app, "Hogar");
        let university = group_row(&mut app, "Universidad");
        // The first one, which also has subgroups, goes nowhere; nor does a top one out.
        tab_to(&mut app, home.clone());
        key(&mut app, "alt-right");
        key(&mut app, "alt-left");
        assert_eq!(tree(&mut app), before);

        tab_to(&mut app, university.clone());
        key(&mut app, "alt-right");
        assert_eq!(
            tree(&mut app),
            [
                "Hogar",
                "Hogar › Cocina",
                "Hogar › Oficina",
                "Hogar › Universidad"
            ]
        );
        // The parent opens and the focus goes with the group.
        assert!(has_focus(&mut app, university.clone()));
        assert_eq!(
            announced(&mut app),
            text::moved_to(language, "Universidad", 3, 3)
        );
        // There is no third level.
        key(&mut app, "alt-right");
        assert_eq!(tree(&mut app).len(), 4);
        assert_eq!(tree(&mut app)[3], "Hogar › Universidad");

        // Out from the middle: right after its parent.
        let kitchen = group_row(&mut app, "Cocina");
        tab_to(&mut app, kitchen.clone());
        key(&mut app, "alt-left");
        assert_eq!(
            tree(&mut app),
            ["Hogar", "Cocina", "Hogar › Oficina", "Hogar › Universidad"]
        );
        assert!(has_focus(&mut app, kitchen));
        assert_eq!(
            announced(&mut app),
            text::moved_to(language, "Cocina", 2, 2)
        );

        // The first one without subgroups stays; a later one with them too.
        let kitchen = group_row(&mut app, "Cocina");
        key(&mut app, "alt-up");
        key(&mut app, "alt-right");
        assert_eq!(tree(&mut app)[0], "Cocina");
        tab_to(&mut app, home);
        key(&mut app, "alt-right");
        assert_eq!(tree(&mut app)[1], "Hogar");
        assert!(app.present(kitchen));
    }
}

#[gpui_kit::test]
fn a_group_is_not_nested_beside_one_of_its_name_with_the_keyboard(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    {
        let mut session = Session::start(dirs(&tmp), None);
        session.open(&tmp.path().join("ws").join("Mine"));
        let home = session.groups()[0].id;
        session.add_group("Universidad", Some(home)).unwrap();
    }
    let mut app = open(cx, &tmp, "es", BIG);
    let before = tree(&mut app);
    let top = app.view.read_with(app.cx, |v, _| {
        let found = v
            .session
            .groups()
            .iter()
            .find(|group| group.name == "Universidad" && group.parent.is_none());
        group_row_id(found.unwrap().id)
    });
    tab_to(&mut app, top.clone());
    key(&mut app, "alt-right");
    assert_eq!(tree(&mut app), before);
    assert!(app.present("notice"));
    assert!(has_focus(&mut app, top));
}

#[gpui_kit::test]
fn the_menu_nests_a_group_and_takes_it_out_only_where_it_can(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = open(cx, &tmp, locale, SMALL);
        // With subgroups and first: neither.
        menu_over(&mut app, "Hogar");
        assert!(!app.present("group-menu-into"));
        assert!(!app.present("group-menu-out"));
        key(&mut app, "escape");

        menu_over(&mut app, "Universidad");
        assert!(!app.present("group-menu-out"));
        assert_eq!(
            app.label("group-menu-into"),
            format!("{}, Alt+→", text::move_into_group(language, "Hogar"))
        );
        app.cx.update(|window, _| {
            let top = |id: &'static str| window.find(id).bounds().top();
            assert!(top("group-menu-rename") < top("group-menu-into"));
            assert!(top("group-menu-into") < top("group-menu-delete"));
            let view = window.viewport_size();
            let menu = window.find("group-menu").bounds();
            assert!(menu.right() <= view.width && menu.bottom() <= view.height);
        });
        // New subgroup, Rename and then it.
        key(&mut app, "down");
        key(&mut app, "down");
        assert!(has_focus(&mut app, "group-menu-into"));
        key(&mut app, "enter");
        assert_eq!(tree(&mut app)[3], "Hogar › Universidad");
        let university = group_row(&mut app, "Universidad");
        assert!(has_focus(&mut app, university));
        assert!(app.present("task-panel"));

        menu_over(&mut app, "Universidad");
        assert!(!app.present("group-menu-into"));
        assert_eq!(
            app.label("group-menu-out"),
            format!("{}, Alt+←", text::move_out_of_group(language, "Hogar"))
        );
        click(&mut app, "group-menu-out");
        app.frame();
        assert_eq!(tree(&mut app)[1], "Universidad");
        assert!(app.present("task-panel"));
    }
}

#[gpui_kit::test]
fn a_long_name_is_cut_in_the_menu_and_said_whole(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let long = "Un nombre de grupo larguísimo que no cabe de ninguna manera en el menú";
    {
        let mut session = Session::start(dirs(&tmp), None);
        session.open(&tmp.path().join("ws").join("Mine"));
        let home = session.groups()[0].id;
        session.rename_group(home, long).unwrap();
    }
    let mut app = open(cx, &tmp, "es", BIG);
    let university = group_row(&mut app, "Universidad");
    tab_to(&mut app, university);
    key(&mut app, "shift-f10");
    assert_eq!(
        app.label("group-menu-into"),
        format!("{}, Alt+→", text::move_into_group(Language::Es, long))
    );
    app.cx.update(|window, _| {
        let menu = window.find("group-menu").bounds();
        let item = window.find("group-menu-into").bounds();
        assert!(item.right() <= menu.right(), "{item:?} {menu:?}");
        assert_eq!(
            item.size.height,
            window.find("group-menu-rename").bounds().size.height
        );
    });
}

/// Whether Tab still reaches a control; with the focus on something gone it reaches none.
fn tab_reaches(app: &mut Started) -> bool {
    (0..40).any(|_| {
        key(app, "tab");
        app.cx.update(|window, _| {
            ["nav-home", "nav-tasks", "nav-inbox", "group-new"]
                .iter()
                .any(|id| {
                    window
                        .try_find(*id)
                        .is_some_and(|found| found.focused() == Some(true))
                })
        })
    })
}

#[gpui_kit::test]
fn changing_list_with_the_list_of_groups_open_keeps_tab_working(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    let dentist = row(&mut app, "Dentista");
    tab_to(&mut app, dentist);
    key(&mut app, "ctrl-shift-m");
    key(&mut app, "ctrl-4");
    app.frame();
    assert!(!app.present("move-picker"));
    assert!(tab_reaches(&mut app));
}

#[gpui_kit::test]
fn folding_the_parent_drops_the_name_being_written_under_it(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    let home = group_row(&mut app, "Hogar");
    let chevron = group_chevron_id(group(&mut app, "Hogar"));
    click(&mut app, chevron.clone());
    // Renaming a subgroup.
    let kitchen = group_row(&mut app, "Cocina");
    tab_to(&mut app, kitchen);
    key(&mut app, "f2");
    click(&mut app, chevron.clone());
    app.frame();
    assert!(!app.present("group-field"));
    assert!(has_focus(&mut app, home.clone()));
    assert!(tab_reaches(&mut app));
    // Making one.
    tab_to(&mut app, home.clone());
    key(&mut app, "shift-f10");
    key(&mut app, "enter");
    assert!(app.present("group-field"));
    click(&mut app, chevron.clone());
    app.frame();
    assert!(has_focus(&mut app, home));
    click(&mut app, chevron);
    assert!(!app.present("group-field"));
}

#[gpui_kit::test]
fn escape_away_from_the_name_being_written_keeps_it(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    click(&mut app, "group-new");
    write(&mut app, "Viajes");
    let dentist = row(&mut app, "Dentista");
    click(&mut app, dentist);
    assert!(app.present("detail"));
    key(&mut app, "escape");
    assert!(!app.present("detail"));
    click(&mut app, "group-name");
    app.cx.update(|window, cx| window.press("enter", cx));
    app.frame();
    assert!(names(&mut app).contains(&"Viajes".to_string()));
}

#[gpui_kit::test]
fn a_panel_that_the_width_hides_drops_what_it_had_open(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    let resize = |app: &mut Started, (w, h): (f32, f32)| {
        app.cx.simulate_resize(window_size(w, h));
        app.frame();
        app.frame();
    };
    for (opened, keys) in [
        ("group-field", &["f2"][..]),
        ("group-menu", &["shift-f10"][..]),
        ("group-confirm", &["shift-f10", "end", "enter"][..]),
    ] {
        let university = group_row(&mut app, "Universidad");
        tab_to(&mut app, university);
        for k in keys {
            key(&mut app, k);
        }
        assert!(app.present(opened), "{opened}");
        resize(&mut app, SMALL);
        resize(&mut app, BIG);
        assert!(!app.present(opened), "{opened}");
        assert!(tab_reaches(&mut app), "{opened}");
    }
}

#[gpui_kit::test]
fn switching_windows_keeps_the_name_of_a_group_being_written(cx: &mut TestAppContext) {
    for window in [BIG, SMALL] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = open(cx, &tmp, "es", window);
        if !app.present("task-panel") {
            click(&mut app, "lists");
        }
        click(&mut app, "group-new");
        write(&mut app, "Via");
        super::tasks::switch_windows(&mut app);
        assert!(app.present("group-field"), "{window:?}");
        write(&mut app, "jes");
        key(&mut app, "enter");
        group(&mut app, "Viajes");
    }
}
