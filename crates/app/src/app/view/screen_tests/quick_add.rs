// SPDX-License-Identifier: GPL-3.0-or-later

//! The box to write a task in one line: how it opens and closes, what it shows of the line,
//! what can be taken off, the list of groups, and creating.

use gpui_kit::Role;
use gpui_kit::test::TestEventExt as _;
use open_productivity_core::Language;
use open_productivity_core::dates::Date;

use super::groups::{group, open, seed};
use super::task_detail::{open as open_detail, task, write};
use super::tasks::{block_saving, click, has_focus, key, row, switch_windows, titles};
use super::*;
use crate::design::transitions::MovingInTests;
use crate::state::{Section, TaskList};
use crate::text::Datum;

fn line(app: &mut Started) -> String {
    let input = app.view.read_with(app.cx, |v, _| v.quick.input_for_tests());
    input.read_with(app.cx, |input, _| input.value().to_string())
}

/// The line has the focus: the input of the library does not say so as an element.
fn writing(app: &mut Started) -> bool {
    let input = app.view.read_with(app.cx, |v, _| v.quick.input_for_tests());
    app.cx.update(|window, cx| {
        use gpui_kit::Focusable as _;
        input.focus_handle(cx).is_focused(window)
    })
}

fn type_in(app: &mut Started, text: &str) {
    app.cx.update(|window, cx| window.input(text, cx));
    app.frame();
}

fn opened<'a>(
    cx: &'a mut TestAppContext,
    tmp: &tempfile::TempDir,
    locale: &str,
    window: (f32, f32),
) -> Started<'a> {
    let mut app = open(cx, tmp, locale, window);
    key(&mut app, "ctrl-n");
    app
}

fn is_open(app: &mut Started) -> bool {
    app.present("quick-add")
}

fn tasks(app: &mut Started) -> Vec<String> {
    titles(app, false)
}

fn today() -> Date {
    Date::constant(2026, 12, 12)
}

#[gpui_kit::test]
fn ctrl_n_and_the_command_open_it_on_every_screen_with_the_focus_in_the_line(
    cx: &mut TestAppContext,
) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = start(cx, &tmp, locale, Some("Mine"), window_size(BIG.0, BIG.1));
        for (go, name) in [
            ("ctrl-1", "home"),
            ("ctrl-2", "tasks"),
            ("ctrl-,", "settings"),
        ] {
            key(&mut app, go);
            assert!(!is_open(&mut app), "{name}");
            key(&mut app, "ctrl-n");
            assert!(is_open(&mut app), "{name} opens");
            assert!(writing(&mut app), "{name}: the line has the focus");
            assert_eq!(
                app.cx.update(|window, _| window.find("quick-add").role()),
                Some(Role::Dialog)
            );
            assert_eq!(app.label("quick-add"), text::new_task(language));
            // With it open, Ctrl+N only leaves the focus in the line.
            key(&mut app, "tab");
            assert!(!writing(&mut app));
            key(&mut app, "ctrl-n");
            assert!(is_open(&mut app) && writing(&mut app));
            key(&mut app, "escape");
            assert!(!is_open(&mut app));
        }
        // "Commands", at the foot of the sidebar, leads to it: "New task" is its first command.
        assert_eq!(app.label("nav-commands"), text::commands(language));
        click(&mut app, "nav-commands");
        assert!(!is_open(&mut app));
        key(&mut app, "enter");
        assert!(is_open(&mut app));
        assert!(writing(&mut app));
    }
}

#[gpui_kit::test]
fn it_does_not_open_on_the_welcome_nor_while_a_workspace_opens(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = start(cx, &tmp, "es", None, window_size(BIG.0, BIG.1));
    key(&mut app, "ctrl-n");
    assert!(!is_open(&mut app));
    assert!(!app.present("nav-commands"));
}

#[gpui_kit::test]
fn with_the_sidebar_collapsed_only_the_icon_stays_with_its_name(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = start(cx, &tmp, "en-US", Some("Mine"), window_size(BIG.0, BIG.1));
    key(&mut app, "ctrl-b");
    assert_eq!(app.label("nav-commands"), "Commands");
    click(&mut app, "nav-commands");
    key(&mut app, "enter");
    assert!(is_open(&mut app));
}

#[gpui_kit::test]
fn the_preview_says_how_the_line_was_understood(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = opened(cx, &tmp, locale, BIG);
        // Nothing written: the help, and nothing to create.
        assert!(app.present("quick-help"));
        assert_eq!(app.label("quick-help"), text::quick_help(language));
        assert!(!app.present("quick-preview"));
        let create = app
            .cx
            .update(|window, _| window.find("quick-create").disabled() != Some(true));
        assert!(!create);
        let line = match language {
            Language::Es => "Comprar pan mañana 18:00 #cocina",
            Language::En => "Buy bread tomorrow 6pm #kitchen",
        };
        let line = if language == Language::En {
            // The groups are the same in both: only the words of the line change.
            "Buy bread tomorrow 6pm #cocina"
        } else {
            line
        };
        type_in(&mut app, line);
        // A list for the group is on while the word is half written: it is complete here.
        assert!(!app.present("quick-groups"));
        assert!(!app.present("quick-help"));
        let title = if language == Language::Es {
            "Comprar pan"
        } else {
            "Buy bread"
        };
        assert_eq!(app.label("quick-title"), title);
        let tomorrow = text::quick_date(language, today().tomorrow().unwrap(), today());
        assert_eq!(
            app.label("quick-date"),
            text::quick_remove(language, Datum::Date, &tomorrow)
        );
        let time = text::time_of_day(language, jiff::civil::Time::constant(18, 0, 0, 0));
        assert_eq!(
            app.label("quick-time"),
            text::quick_remove(language, Datum::Time, &time)
        );
        assert_eq!(
            app.label("quick-group"),
            text::quick_remove(language, Datum::Group, "Hogar › Cocina")
        );
        assert!(!app.present("quick-inbox") && !app.present("quick-today"));
        let enabled = app
            .cx
            .update(|window, _| window.find("quick-create").disabled() != Some(true));
        assert!(enabled);
        assert!(tomorrow.starts_with(match language {
            Language::Es => "mañana, ",
            Language::En => "tomorrow, ",
        }));
    }
}

#[gpui_kit::test]
fn what_was_not_written_is_shown_in_grey_without_a_cross(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = opened(cx, &tmp, "es", BIG);
    type_in(&mut app, "Llamar");
    assert_eq!(app.label("quick-inbox"), "Entrada");
    assert!(!app.present("quick-date") && !app.present("quick-time"));
    // Only a time: it is for today.
    type_in(&mut app, " a las 9");
    assert!(app.present("quick-time"));
    assert_eq!(app.label("quick-today"), "hoy, sáb 2026-12-12");
    // A repetition with no date says when it starts.
    key(&mut app, "ctrl-a");
    key(&mut app, "backspace");
    type_in(&mut app, "Regar cada lunes");
    assert!(app.present("quick-repeat"));
    assert!(!app.present("quick-date") && !app.present("quick-today"));
    assert_eq!(app.label("quick-starts"), "Empieza el lun 2026-12-14");
    assert!(!app.present("quick-date"));
}

#[gpui_kit::test]
fn data_without_a_title_says_so_and_nothing_is_created(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = opened(cx, &tmp, locale, BIG);
        let before = tasks(&mut app);
        type_in(
            &mut app,
            if language == Language::Es {
                "mañana 18:00 #hogar"
            } else {
                "tomorrow 6pm #hogar"
            },
        );
        assert_eq!(
            app.label("quick-title-missing"),
            text::quick_title_missing(language)
        );
        assert!(
            !app.cx
                .update(|window, _| window.find("quick-create").disabled() != Some(true))
        );
        key(&mut app, "enter");
        click(&mut app, "quick-create");
        assert!(is_open(&mut app));
        assert_eq!(tasks(&mut app), before);
        // Whitespace alone is as empty as nothing.
        key(&mut app, "ctrl-a");
        key(&mut app, "backspace");
        type_in(&mut app, "   ");
        assert!(app.present("quick-help"));
    }
}

#[gpui_kit::test]
fn a_part_is_taken_off_with_the_pointer_and_its_words_go_back_to_the_title(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = opened(cx, &tmp, "es", BIG);
    type_in(&mut app, "Leer Viernes");
    assert_eq!(app.label("quick-title"), "Leer");
    click(&mut app, "quick-date");
    assert_eq!(app.label("quick-title"), "Leer Viernes");
    assert!(!app.present("quick-date"));
    // Nothing follows it: the line has the focus again.
    assert!(writing(&mut app));
    // It stays off while another part of the line is edited.
    type_in(&mut app, " mañana");
    assert!(app.present("quick-date"));
    assert_eq!(app.label("quick-title"), "Leer Viernes");
    key(&mut app, "ctrl-a");
    key(&mut app, "backspace");
    type_in(&mut app, "Leer");
    assert_eq!(app.label("quick-title"), "Leer");
}

#[gpui_kit::test]
fn a_part_is_taken_off_with_the_keyboard_and_the_focus_goes_to_the_next(cx: &mut TestAppContext) {
    for way in ["enter", "space", "delete", "backspace"] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = opened(cx, &tmp, "es", BIG);
        type_in(&mut app, "Pagar cada lunes mañana 9:00 #hogar");
        for id in ["quick-repeat", "quick-date", "quick-time", "quick-group"] {
            assert!(app.present(id), "{id}");
        }
        // Tab from the line goes to the first part.
        key(&mut app, "tab");
        assert!(has_focus(&mut app, "quick-repeat"), "{way}");
        key(&mut app, way);
        assert!(!app.present("quick-repeat"), "{way}");
        assert!(has_focus(&mut app, "quick-date"), "{way}: the next one");
        // The last one leaves the focus in the line.
        tab_to(&mut app, "quick-group");
        key(&mut app, way);
        assert!(!app.present("quick-group"), "{way}");
        assert!(writing(&mut app), "{way}: the line, with no part after");
        assert!(
            app.label("quick-title").starts_with("Pagar cada lunes"),
            "{way}"
        );
    }
}

fn option_labels(app: &mut Started) -> Vec<String> {
    app.cx.update(|window, _| {
        (0..40usize)
            .map_while(|at| {
                window
                    .try_find(("quick-group-option", at))
                    .map(|option| option.label().unwrap().to_string())
            })
            .collect()
    })
}

fn selected(app: &mut Started) -> Option<usize> {
    app.cx.update(|window, _| {
        (0..40usize)
            .map_while(|at| window.try_find(("quick-group-option", at)))
            .position(|option| option.selected() == Some(true))
    })
}

/// One language for each test: with the application started twice in one, the keys of the
/// library are bound twice and Enter would be said twice.
#[gpui_kit::test]
fn a_hash_opens_the_list_of_groups_with_the_group_of_each_subgroup(cx: &mut TestAppContext) {
    the_list_of_groups(cx, "es", Language::Es);
}

#[gpui_kit::test]
fn the_list_of_groups_is_in_english_too(cx: &mut TestAppContext) {
    the_list_of_groups(cx, "en-US", Language::En);
}

fn the_list_of_groups(cx: &mut TestAppContext, locale: &str, language: Language) {
    {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        // A second "Cocina", under "Universidad", and a group that starts with it.
        let mut session = Session::start(dirs(&tmp), None);
        session.open(&tmp.path().join("ws").join("Mine"));
        let university = session
            .groups()
            .iter()
            .find(|g| g.name == "Universidad")
            .unwrap()
            .id;
        session.add_group("Cocina", Some(university)).unwrap();
        session.add_group("Cocina italiana", None).unwrap();
        let mut app = opened(cx, &tmp, locale, BIG);
        type_in(&mut app, "Comprar pan #coc");
        let said = |name: &str, parent: Option<&str>| match parent {
            Some(parent) => format!("{name}, {}", text::quick_in_group(language, parent)),
            None => name.to_string(),
        };
        assert_eq!(
            option_labels(&mut app),
            [
                said("Cocina", Some("Hogar")),
                said("Cocina", Some("Universidad")),
                said("Cocina italiana", None),
            ]
        );
        assert_eq!(selected(&mut app), Some(0));
        assert!(app.present("quick-groups"));
        // The list takes the place of the preview.
        assert!(!app.present("quick-preview"));
        // The arrows walk it and wrap around.
        key(&mut app, "down");
        assert_eq!(selected(&mut app), Some(1));
        key(&mut app, "down");
        key(&mut app, "down");
        assert_eq!(selected(&mut app), Some(0));
        key(&mut app, "up");
        assert_eq!(selected(&mut app), Some(2));
        // Typing narrows it, with no regard for accents or capitals.
        for _ in 0..3 {
            key(&mut app, "backspace");
        }
        type_in(&mut app, "ITALIANA");
        assert_eq!(option_labels(&mut app), [said("Cocina italiana", None)]);
        // Enter writes the group where the word was, with the cursor behind it.
        key(&mut app, "enter");
        assert_eq!(line(&mut app), "Comprar pan #Cocina italiana");
        assert!(
            is_open(&mut app),
            "Enter chose the group, it did not create"
        );
        assert!(!app.present("quick-groups"));
        assert_eq!(
            app.label("quick-group"),
            text::quick_remove(language, Datum::Group, "Cocina italiana")
        );
    }
}

#[gpui_kit::test]
fn tab_and_a_click_choose_too_and_esc_closes_only_the_list(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = opened(cx, &tmp, "es", BIG);
    type_in(&mut app, "Podar #ofi");
    assert_eq!(option_labels(&mut app), ["Oficina, en Hogar"]);
    key(&mut app, "tab");
    assert_eq!(line(&mut app), "Podar #Oficina");
    assert!(writing(&mut app), "Tab chose; the focus stayed in the line");
    assert!(is_open(&mut app));
    // Esc closes the list and not the box; typing again opens it.
    key(&mut app, "ctrl-a");
    key(&mut app, "backspace");
    type_in(&mut app, "Podar #");
    assert!(app.present("quick-groups"));
    key(&mut app, "escape");
    assert!(!app.present("quick-groups"));
    assert!(is_open(&mut app));
    type_in(&mut app, "u");
    assert_eq!(option_labels(&mut app), ["Universidad"]);
    // A click chooses the one it falls on.
    key(&mut app, "backspace");
    click(&mut app, ("quick-group-option", 2usize));
    assert_eq!(line(&mut app), "Podar #Oficina");
    assert!(writing(&mut app));
}

#[gpui_kit::test]
fn no_list_without_matches_or_with_the_group_written_in_full_and_enter_creates(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = opened(cx, &tmp, "es", BIG);
    // A `#` that is no group is part of the title.
    type_in(&mut app, "Ver #nada");
    assert!(!app.present("quick-groups"));
    assert_eq!(app.label("quick-title"), "Ver #nada");
    key(&mut app, "ctrl-a");
    key(&mut app, "backspace");
    type_in(&mut app, "Pagar #universidad");
    assert!(!app.present("quick-groups"), "written in full and alone");
    key(&mut app, "enter");
    assert!(!is_open(&mut app));
    let group_of_it = app.view.read_with(app.cx, |v, _| {
        v.session
            .tasks()
            .iter()
            .find(|task| task.title == "Pagar")
            .and_then(|task| task.group)
    });
    assert_eq!(group_of_it, Some(group(&mut app, "Universidad")));
}

#[gpui_kit::test]
fn a_name_of_several_subgroups_is_not_read_alone_and_the_list_asks(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut session = Session::start(dirs(&tmp), None);
    session.open(&tmp.path().join("ws").join("Mine"));
    let university = session
        .groups()
        .iter()
        .find(|g| g.name == "Universidad")
        .unwrap()
        .id;
    session.add_group("Cocina", Some(university)).unwrap();
    let mut app = opened(cx, &tmp, "es", BIG);
    type_in(&mut app, "Fregar #cocina");
    assert_eq!(option_labels(&mut app).len(), 2);
    assert!(!app.present("quick-group"));
    key(&mut app, "enter");
    assert_eq!(line(&mut app), "Fregar #Hogar/Cocina");
    assert!(app.present("quick-group"));
}

#[gpui_kit::test]
fn a_list_of_many_groups_scrolls_and_keeps_the_chosen_one_in_view(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut session = Session::start(dirs(&tmp), None);
    session.open(&tmp.path().join("ws").join("Mine"));
    for n in 0..30 {
        session
            .add_group(&format!("Proyecto {n:02}"), None)
            .unwrap();
    }
    let mut app = opened(cx, &tmp, "es", SMALL);
    type_in(&mut app, "Plan #proyecto");
    assert_eq!(option_labels(&mut app).len(), 30);
    key(&mut app, "up");
    for _ in 0..3 {
        key(&mut app, "up");
    }
    let area = app
        .cx
        .update(|window, _| window.find("quick-groups").bounds());
    let chosen = selected(&mut app).unwrap();
    let option = app
        .cx
        .update(|window, _| window.find(("quick-group-option", chosen)).bounds());
    assert!(
        option.top() >= area.top() && option.bottom() <= area.bottom(),
        "the chosen one is in view: {option:?} in {area:?}"
    );
    let window_box = app
        .cx
        .update(|window, _| window.find("quick-create").bounds());
    assert!(
        window_box.bottom() <= px(480.),
        "Create task is in the window"
    );
}

#[gpui_kit::test]
fn enter_creates_closes_and_says_what_was_created(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = opened(cx, &tmp, locale, BIG);
        let written = match language {
            Language::Es => "Comprar pan mañana 18:00 #hogar/cocina",
            Language::En => "Buy bread tomorrow 6pm #hogar/cocina",
        };
        type_in(&mut app, written);
        key(&mut app, "enter");
        assert!(!is_open(&mut app));
        assert_eq!(line(&mut app), "", "the line is empty for the next time");
        let said = app.label("toast");
        match language {
            Language::Es => assert_eq!(
                said,
                "Creada: «Comprar pan» en Hogar › Cocina, para mañana a las 18:00."
            ),
            Language::En => assert_eq!(
                said,
                "Created: “Buy bread” in Hogar › Cocina, for tomorrow at 6:00 PM."
            ),
        }
        let task = app.view.read_with(app.cx, |v, _| {
            v.session
                .tasks()
                .iter()
                .find(|task| task.title.ends_with("pan") || task.title.ends_with("bread"))
                .cloned()
                .unwrap()
        });
        let due = task.due.unwrap();
        assert_eq!(due.date, Date::constant(2026, 12, 13));
        assert_eq!(due.time, Some(jiff::civil::Time::constant(18, 0, 0, 0)));
        assert_eq!(task.group, Some(group(&mut app, "Cocina")));
    }
}

#[gpui_kit::test]
fn the_notice_has_a_variant_for_each_thing_a_task_can_have(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = opened(cx, &tmp, "es", BIG);
    for (written, said) in [
        ("Llamar", "Creada: «Llamar» en Entrada."),
        (
            "Llamar a las 9",
            "Creada: «Llamar» en Entrada, para hoy a las 09:00.",
        ),
        (
            "Llamar el 2027-02-03",
            "Creada: «Llamar» en Entrada, para el mié 2027-02-03.",
        ),
        (
            "Regar cada lunes 2026-12-21 #hogar",
            "Creada: «Regar» en Hogar, para el lun 2026-12-21. Se repite: cada semana: lun.",
        ),
    ] {
        key(&mut app, "ctrl-n");
        type_in(&mut app, written);
        key(&mut app, "enter");
        assert_eq!(app.label("toast"), said);
    }
    // A very long title is cut.
    key(&mut app, "ctrl-n");
    type_in(&mut app, &"larguísimo ".repeat(12));
    key(&mut app, "enter");
    let said = app.label("toast");
    assert!(said.contains('…') && said.chars().count() < 80, "{said}");
}

#[gpui_kit::test]
fn the_notice_of_a_created_task_floats_and_stays_wherever_the_person_goes(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = opened(cx, &tmp, "es", BIG);
    type_in(&mut app, "Llamar");
    key(&mut app, "enter");
    assert!(app.present("toast"));
    // It is not one of the top, and it has nothing to undo: creating is not undone.
    assert!(!app.present("notice"));
    assert!(!app.present("toast-undo"));
    click(&mut app, "nav-home");
    assert!(app.present("toast"), "told over Home too");
    key(&mut app, "ctrl-n");
    type_in(&mut app, "Escribir");
    key(&mut app, "enter");
    assert_eq!(app.label("toast"), "Creada: «Escribir» en Entrada.");
    key(&mut app, "ctrl-2");
    assert!(app.present("toast"), "another list does not take it away");
}

#[gpui_kit::test]
fn shift_enter_creates_and_leaves_the_box_open_with_the_notice_inside(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = opened(cx, &tmp, "es", BIG);
    type_in(&mut app, "Uno mañana");
    key(&mut app, "shift-enter");
    assert!(is_open(&mut app));
    assert_eq!(line(&mut app), "");
    assert!(writing(&mut app));
    assert!(app.present(("quick-created", 1usize)));
    assert_eq!(
        app.label(("quick-created", 1usize)),
        "Creada: «Uno» en Entrada, para mañana."
    );
    // The screen behind has no notice of its own: it is said inside.
    assert!(!app.present("notice"));
    assert_eq!(
        app.cx
            .update(|window, _| window.find(("quick-created", 1usize)).role()),
        Some(Role::Alert)
    );
    // It goes when writing again.
    type_in(&mut app, "D");
    assert!(!app.present(("quick-created", 1usize)));
    type_in(&mut app, "os");
    key(&mut app, "shift-enter");
    assert!(
        app.present(("quick-created", 2usize)),
        "each one is told as new"
    );
    key(&mut app, "escape");
    key(&mut app, "ctrl-n");
    assert!(
        !app.present(("quick-created", 2usize)),
        "and it is not there when it opens again"
    );
    assert!(tasks(&mut app).contains(&"Uno".to_string()));
    assert!(tasks(&mut app).contains(&"Dos".to_string()));
}

#[gpui_kit::test]
fn holding_enter_creates_one_task_and_not_one_for_each_repetition(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = opened(cx, &tmp, "es", BIG);
    type_in(&mut app, "Uno");
    key(&mut app, "shift-enter");
    type_in(&mut app, "Dos");
    // The key goes down once and then repeats, as a held key does.
    for held in [false, true, true] {
        app.cx
            .update(|window, cx| window.key_down("shift-enter", held, cx));
        app.frame();
    }
    let count = |app: &mut Started, title: &str| {
        tasks(app)
            .iter()
            .filter(|task| task.as_str() == title)
            .count()
    };
    assert_eq!(count(&mut app, "Dos"), 1);
    // Typing again and pressing anew is a new press.
    type_in(&mut app, "Tres");
    key(&mut app, "shift-enter");
    assert_eq!(count(&mut app, "Tres"), 1);
}

#[gpui_kit::test]
fn when_it_cannot_be_saved_the_box_stays_with_the_line_and_the_error(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = opened(cx, &tmp, "es", BIG);
    let lock = block_saving(&tmp);
    type_in(&mut app, "Llamar mañana #hogar");
    key(&mut app, "enter");
    assert!(is_open(&mut app));
    assert_eq!(line(&mut app), "Llamar mañana #hogar");
    assert!(app.present("quick-error"));
    assert!(
        app.label("quick-error")
            .starts_with("No se pudo guardar la tarea")
    );
    assert!(!tasks(&mut app).contains(&"Llamar".to_string()));
    std::fs::remove_dir(&lock).unwrap();
    key(&mut app, "enter");
    assert!(!is_open(&mut app));
    assert!(tasks(&mut app).contains(&"Llamar".to_string()));
}

#[gpui_kit::test]
fn the_button_creates_and_closes(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = opened(cx, &tmp, "en-US", BIG);
    type_in(&mut app, "Call");
    click(&mut app, "quick-create");
    assert!(!is_open(&mut app));
    assert!(tasks(&mut app).contains(&"Call".to_string()));
}

#[gpui_kit::test]
fn a_task_of_the_list_that_is_seen_appears_in_it_and_nothing_else_changes(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = opened(cx, &tmp, "es", BIG);
    type_in(&mut app, "Nueva en la entrada");
    key(&mut app, "enter");
    let (section, detail) = app
        .view
        .read_with(app.cx, |v, _| (v.session.section, v.detail.is_some()));
    assert_eq!(section, Section::Tasks(TaskList::Inbox));
    assert!(!detail, "the detail is not opened");
    assert!(super::groups::shown(&mut app).contains(&"Nueva en la entrada".to_string()));
    // One of another group does not change the list that is seen.
    key(&mut app, "ctrl-n");
    type_in(&mut app, "Del grupo #universidad");
    key(&mut app, "enter");
    let section = app.view.read_with(app.cx, |v, _| v.session.section);
    assert_eq!(section, Section::Tasks(TaskList::Inbox));
    assert!(!super::groups::shown(&mut app).contains(&"Del grupo".to_string()));
}

#[gpui_kit::test]
fn esc_the_cross_and_a_click_outside_close_it_and_the_focus_goes_back(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    let first = row(&mut app, "Dentista");
    for way in ["escape", "cross", "outside"] {
        // From the row, with the keyboard.
        click(&mut app, "task-new");
        key(&mut app, "tab");
        let from = if has_focus(&mut app, first.clone()) {
            "row"
        } else {
            "other"
        };
        let _ = from;
        let focused = app.cx.update(|window, cx| window.focused(cx));
        key(&mut app, "ctrl-n");
        assert!(is_open(&mut app), "{way}");
        match way {
            "escape" => key(&mut app, "escape"),
            "cross" => click(&mut app, "quick-close"),
            _ => click(&mut app, "tasks-count"),
        }
        assert!(!is_open(&mut app), "{way}");
        let now = app.cx.update(|window, cx| window.focused(cx));
        assert_eq!(now, focused, "{way}: the focus is where it was");
    }
}

#[gpui_kit::test]
fn the_line_is_kept_with_its_ignored_parts_until_it_is_created(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = opened(cx, &tmp, "es", BIG);
    type_in(&mut app, "Leer Viernes #hogar");
    click(&mut app, "quick-date");
    key(&mut app, "escape");
    key(&mut app, "ctrl-n");
    assert_eq!(line(&mut app), "Leer Viernes #hogar");
    assert!(writing(&mut app));
    assert_eq!(app.label("quick-title"), "Leer Viernes");
    assert!(!app.present("quick-date"), "what was taken off stays off");
    // Not selected, and the cursor is at the end: what is typed goes after it.
    type_in(&mut app, "!");
    assert_eq!(line(&mut app), "Leer Viernes #hogar!");
    key(&mut app, "escape");
    // Another workspace starts with none.
    app.view.clone().update(app.cx, |v, cx| {
        v.entered(cx);
        cx.notify();
    });
    app.frame();
    key(&mut app, "ctrl-n");
    assert_eq!(line(&mut app), "");
}

#[gpui_kit::test]
fn changing_of_window_neither_closes_nor_creates_nor_takes_the_focus(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = opened(cx, &tmp, "es", BIG);
    type_in(&mut app, "Pendiente mañana");
    let before = tasks(&mut app);
    switch_windows(&mut app);
    assert!(is_open(&mut app));
    assert!(writing(&mut app));
    assert_eq!(line(&mut app), "Pendiente mañana");
    assert_eq!(tasks(&mut app), before);
    // And it still answers to the keyboard.
    key(&mut app, "enter");
    assert!(!is_open(&mut app));
}

fn section(app: &mut Started) -> Section {
    app.view.read_with(app.cx, |v, _| v.session.section)
}

#[gpui_kit::test]
fn what_is_behind_does_not_take_the_keys_or_the_clicks(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = opened(cx, &tmp, "es", BIG);
    let before = section(&mut app);
    for shortcut in ["ctrl-1", "ctrl-3", "ctrl-,", "ctrl-b"] {
        key(&mut app, shortcut);
        assert!(is_open(&mut app), "{shortcut}");
        assert_eq!(section(&mut app), before, "{shortcut}");
    }
    let collapsed = app
        .view
        .read_with(app.cx, |v, _| v.session.sidebar_collapsed());
    assert!(!collapsed);
    // A click on something behind is taken by the box (it closes) and does nothing there.
    click(&mut app, "nav-home");
    assert!(!is_open(&mut app));
    assert_eq!(section(&mut app), before);
    // The shortcuts are the application's again.
    key(&mut app, "ctrl-1");
    assert_eq!(section(&mut app), Section::Tasks(TaskList::Today));
}

#[gpui_kit::test]
fn tab_and_shift_tab_stay_inside_the_box(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = opened(cx, &tmp, "es", BIG);
    type_in(&mut app, "Pagar mañana 9:00 #hogar");
    let inside = |app: &mut Started| {
        let focused = app.cx.update(|window, cx| window.focused(cx));
        let trap = app.view.read_with(app.cx, |v, _| v.quick.trap_for_tests());
        app.cx.update(|window, cx| {
            focused.is_some_and(|handle| trap.contains(&handle, window)) || {
                let _ = cx;
                false
            }
        })
    };
    // The line, three parts, the cross and the button, and around again.
    for _ in 0..14 {
        key(&mut app, "tab");
        assert!(inside(&mut app), "forward");
    }
    for _ in 0..14 {
        key(&mut app, "shift-tab");
        assert!(inside(&mut app), "backward");
    }
    // A disabled button is not a stop.
    key(&mut app, "ctrl-a");
    key(&mut app, "backspace");
    type_in(&mut app, "mañana");
    for _ in 0..10 {
        key(&mut app, "tab");
        assert!(!has_focus(&mut app, "quick-create"));
        assert!(inside(&mut app));
    }
}

#[gpui_kit::test]
fn it_fits_a_small_window_with_everything_a_long_title_and_the_list(cx: &mut TestAppContext) {
    for locale in ["es", "en-US"] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = opened(cx, &tmp, locale, SMALL);
        let long = "Reorganizar por completo el archivo de documentos del año pasado y archivarlo "
            .repeat(3);
        let tail = if locale == "es" {
            "cada lunes 2027-01-04 a las 9 #hogar"
        } else {
            "every Monday 2027-01-04 at 9 #hogar"
        };
        type_in(&mut app, &format!("{long}{tail}"));
        for id in ["quick-repeat", "quick-date", "quick-time", "quick-group"] {
            assert!(app.present(id), "{id}");
        }
        let check = |app: &mut Started, what: &str| {
            let (create, dialog) = app.cx.update(|window, _| {
                (
                    window.find("quick-create").bounds(),
                    window.find("quick-add").bounds(),
                )
            });
            assert!(create.top() >= dialog.top(), "{what}");
            assert!(
                create.bottom() <= px(480.),
                "{what}: Create task is in the window {create:?}"
            );
            assert!(
                dialog.bottom() <= px(480.) && dialog.top() >= px(0.),
                "{what}: {dialog:?}"
            );
            assert!(
                dialog.right() <= px(720.) && dialog.left() >= px(0.),
                "{what}: {dialog:?}"
            );
        };
        check(&mut app, "all four with a long title");
        // The list open too.
        key(&mut app, "ctrl-a");
        key(&mut app, "backspace");
        type_in(&mut app, &format!("{long}#"));
        assert!(app.present("quick-groups"));
        check(&mut app, "the list");
    }
}

#[gpui_kit::test]
fn the_body_scrolls_when_it_does_not_fit_and_the_button_stays(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = opened(cx, &tmp, "es", (720., 300.));
    let long = "palabra ".repeat(80);
    type_in(
        &mut app,
        &format!("{long}cada lunes 2027-01-04 a las 9 #hogar"),
    );
    let bounds =
        |app: &mut Started, id: &'static str| app.cx.update(|window, _| window.find(id).bounds());
    let body = bounds(&mut app, "quick-body");
    let chips = bounds(&mut app, "quick-group");
    assert!(
        chips.bottom() > body.bottom(),
        "the preview does not fit: {chips:?} {body:?}"
    );
    let button = bounds(&mut app, "quick-create");
    assert!(button.bottom() <= px(300.), "{button:?}");
    app.cx.update(|window, cx| {
        window.scroll(
            "quick-body",
            ScrollDelta::Pixels(point(px(0.), px(-2000.))),
            cx,
        );
        window.draw(cx).clear(cx);
    });
    let chips = bounds(&mut app, "quick-group");
    assert!(
        chips.bottom() <= body.bottom() + px(1.),
        "scrolled to the end: {chips:?} {body:?}"
    );
    assert_eq!(
        bounds(&mut app, "quick-create"),
        button,
        "the button does not move"
    );
}

#[gpui_kit::test]
fn a_part_with_the_focus_is_brought_into_view(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = opened(cx, &tmp, "es", (720., 300.));
    let long = "palabra ".repeat(80);
    type_in(&mut app, &format!("{long}#hogar"));
    let bounds =
        |app: &mut Started, id: &'static str| app.cx.update(|window, _| window.find(id).bounds());
    let body = bounds(&mut app, "quick-body");
    assert!(bounds(&mut app, "quick-group").bottom() > body.bottom());
    key(&mut app, "tab");
    app.frame();
    app.cx
        .update(|window, _| assert_eq!(window.find("quick-group").focused(), Some(true)));
    let part = bounds(&mut app, "quick-group");
    assert!(
        part.top() >= body.top() && part.bottom() <= body.bottom() + px(1.),
        "{part:?} {body:?}"
    );
}

#[gpui_kit::test]
fn opening_it_keeps_what_was_being_written_behind(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    // The title in the detail, written and not confirmed.
    open_detail(&mut app, "Dentista");
    write(&mut app, "detail-title", "Dentista del niño");
    key(&mut app, "ctrl-n");
    assert!(is_open(&mut app));
    assert_eq!(
        task(&mut app, "Dentista del niño").title,
        "Dentista del niño"
    );
    key(&mut app, "escape");
    // A note, too, and the focus goes back to it.
    write(&mut app, "detail-note", "llamar por la mañana");
    let focused = app.cx.update(|window, cx| window.focused(cx));
    key(&mut app, "ctrl-n");
    key(&mut app, "escape");
    assert_eq!(
        task(&mut app, "Dentista del niño").note,
        "llamar por la mañana"
    );
    assert_eq!(app.cx.update(|window, cx| window.focused(cx)), focused);
    // A step half written is added.
    click(&mut app, "step-new");
    type_in(&mut app, "pedir hora");
    key(&mut app, "ctrl-n");
    key(&mut app, "escape");
    let steps = task(&mut app, "Dentista del niño").subtasks.len();
    assert_eq!(steps, 1);
}

#[gpui_kit::test]
fn opening_it_closes_the_calendar_and_the_menus_and_closing_it_finds_a_live_control(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    open_detail(&mut app, "Dentista");
    click(&mut app, "date-calendar");
    assert!(app.present("calendar"));
    key(&mut app, "ctrl-n");
    assert!(!app.present("calendar"));
    key(&mut app, "escape");
    assert!(!app.present("calendar"));
    // The list of groups of the detail.
    click(&mut app, "detail-group");
    assert!(app.present("move-picker"));
    key(&mut app, "ctrl-n");
    assert!(!app.present("move-picker"));
    key(&mut app, "escape");
    assert!(!app.present("move-picker"));
    // The focus is somewhere that is alive.
    let focused = app.cx.update(|window, cx| window.focused(cx));
    let alive = app
        .cx
        .update(|window, _| focused.is_some_and(|handle| handle.is_rendered(window)));
    assert!(alive);
}

#[gpui_kit::test]
fn what_is_new_with_the_box_open_is_told_in_it(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = opened(cx, &tmp, "es", BIG);
    type_in(&mut app, "Ir al dentista mañana #nuevo");
    assert!(!app.present("quick-group"), "no such group yet");
    // The language: the words and the placeholder follow it.
    app.view.update_in(app.cx, |v, window, cx| {
        v.set_language(Some(Language::En), window, cx)
    });
    app.frame();
    assert_eq!(app.label("quick-add"), "New task");
    assert_eq!(app.label("quick-create"), "Create task");
    // A group that arrives from another computer is understood at once.
    app.view.update_in(app.cx, |v, _, cx| {
        v.session.add_group("Nuevo", None).unwrap();
        cx.notify();
    });
    app.frame();
    assert!(app.present("quick-group"));
    // And the day that changes moves what the date is relative to.
    key(&mut app, "ctrl-a");
    key(&mut app, "backspace");
    type_in(&mut app, "Ir today");
    assert!(app.label("quick-date").contains("2026-12-12"));
    app.time.set(Moment::new(2026, 12, 13, 0, 0, 0).unwrap());
    app.pass(Duration::from_secs(60));
    assert!(app.label("quick-date").contains("2026-12-13"));
}

#[gpui_kit::test]
fn the_box_closes_when_the_workspace_is_gone(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = opened(cx, &tmp, "es", BIG);
    type_in(&mut app, "Algo");
    app.view.update(app.cx, |v, cx| v.leave_workspace(cx));
    app.frame();
    assert!(!is_open(&mut app));
    key(&mut app, "ctrl-n");
    assert!(!is_open(&mut app));
}

#[gpui_kit::test]
fn it_comes_in_with_the_pieces_of_movement_and_not_with_motion_off(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    app.cx.update(|_, cx| cx.set_global(MovingInTests));
    let top = |app: &mut Started| {
        app.cx
            .update(|window, _| f32::from(window.find("quick-add").bounds().top()))
    };
    key(&mut app, "ctrl-n");
    let start = top(&mut app);
    app.pass(Duration::from_millis(60));
    let middle = top(&mut app);
    app.pass(Duration::from_millis(400));
    let end = top(&mut app);
    assert!(start < middle && middle < end, "{start} {middle} {end}");
    key(&mut app, "escape");
    // With motion off it is where it goes at once.
    app.cx.update(|_, cx| cx.set_reduce_motion(true));
    key(&mut app, "ctrl-n");
    assert_eq!(top(&mut app), end);
}

#[gpui_kit::test]
fn it_is_drawn_in_the_dark_theme_too(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    app.view.update_in(app.cx, |v, window, cx| {
        v.set_theme(ThemePreference::Dark, window, cx)
    });
    key(&mut app, "ctrl-n");
    type_in(&mut app, "Escribir mañana #hogar");
    assert!(app.present("quick-group"));
    assert!(
        app.cx
            .update(|window, _| window.find("quick-add").visible())
    );
}

#[gpui_kit::test]
fn what_was_taken_off_follows_an_edit_before_it_with_accents_and_emoji(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = opened(cx, &tmp, "es", BIG);
    type_in(&mut app, "Café 🎉 Leer Viernes");
    click(&mut app, "quick-date");
    assert_eq!(app.label("quick-title"), "Café 🎉 Leer Viernes");
    // Edits at the start, with letters of two and four bytes: it stays off.
    key(&mut app, "home");
    type_in(&mut app, "ñ🎂");
    assert_eq!(line(&mut app), "ñ🎂Café 🎉 Leer Viernes");
    assert!(!app.present("quick-date"));
    key(&mut app, "backspace");
    key(&mut app, "backspace");
    assert_eq!(line(&mut app), "Café 🎉 Leer Viernes");
    assert!(!app.present("quick-date"));
    // Touching it, even by one letter, forgets it.
    key(&mut app, "end");
    key(&mut app, "backspace");
    assert_eq!(
        line(&mut app),
        "Café 🎉 Leer Viernes".replace("Viernes", "Vierne").as_str()
    );
    type_in(&mut app, "s");
    assert!(app.present("quick-date"));
}

#[gpui_kit::test]
fn esc_closes_it_from_a_part_and_from_the_button_too(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    for target in ["quick-date", "quick-create", "quick-close"] {
        key(&mut app, "ctrl-n");
        type_in(&mut app, "Leer mañana");
        tab_to(&mut app, target);
        key(&mut app, "escape");
        assert!(!is_open(&mut app), "{target}");
        // What was written is still there.
        key(&mut app, "ctrl-n");
        assert_eq!(line(&mut app), "Leer mañana");
        key(&mut app, "ctrl-a");
        key(&mut app, "backspace");
        key(&mut app, "escape");
    }
}

#[gpui_kit::test]
fn a_name_being_written_and_a_drag_in_the_middle_are_kept_or_cancelled_as_when_the_focus_leaves(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    // The name of a new group, half written: it stays, and is where the focus returns to.
    click(&mut app, "group-new");
    type_in(&mut app, "Casa");
    let focused = app.cx.update(|window, cx| window.focused(cx));
    key(&mut app, "ctrl-n");
    assert!(is_open(&mut app));
    assert!(!app.view.read_with(app.cx, |v, _| {
        v.session.groups().iter().any(|g| g.name == "Casa")
    }));
    key(&mut app, "escape");
    assert_eq!(app.cx.update(|window, cx| window.focused(cx)), focused);
    type_in(&mut app, "s");
    key(&mut app, "enter");
    let names: Vec<String> = app.view.read_with(app.cx, |v, _| {
        v.session.groups().iter().map(|g| g.name.clone()).collect()
    });
    assert!(names.contains(&"Casas".to_string()), "{names:?}");
    // A drag that is not over: the box cancels it, and nothing moves.
    let from = {
        let id = row(&mut app, "Dentista");
        app.cx.update(|window, _| window.find(id).bounds().center())
    };
    let to = app
        .cx
        .update(|window, _| window.find("nav-all").bounds().center());
    super::drag::hold(&mut app, from, to);
    assert!(
        app.cx
            .update(|_, cx: &mut gpui_kit::App| cx.has_active_drag())
    );
    key(&mut app, "ctrl-n");
    assert!(is_open(&mut app));
    assert!(
        !app.cx
            .update(|_, cx: &mut gpui_kit::App| cx.has_active_drag())
    );
    assert!(app.view.read_with(app.cx, |v, _| v.drag.is_none()));
    key(&mut app, "escape");
    super::drag::release(&mut app, to);
}

#[gpui_kit::test]
fn a_new_task_is_brought_into_view_and_the_save_is_scheduled(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut session = Session::start(dirs(&tmp), None);
    session.open(&tmp.path().join("ws").join("Mine"));
    for n in 0..30 {
        session
            .add_task_in(&format!("Antigua {n:02}"), None, None)
            .unwrap();
    }
    let mut app = opened(cx, &tmp, "es", SMALL);
    assert!(app.view.read_with(app.cx, |v, _| v.debounce.is_none()));
    type_in(&mut app, "Recién llegada");
    key(&mut app, "enter");
    assert!(
        app.view.read_with(app.cx, |v, _| v.debounce.is_some()),
        "a publication is waiting"
    );
    let (task, area) = {
        let id = row(&mut app, "Recién llegada");
        app.cx
            .update(|window, _| (window.find(id).bounds(), window.find("tasks-list").bounds()))
    };
    assert!(
        task.top() >= area.top() && task.bottom() <= area.bottom(),
        "{task:?} in {area:?}"
    );
}
