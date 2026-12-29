// SPDX-License-Identifier: GPL-3.0-or-later

//! The palette of commands: how it opens and closes, the filter, the keyboard and the pointer,
//! each command, the shortcuts it shows, and that it never opens over another box.

use gpui_kit::{KeyBinding, Keystroke, Role};
use open_productivity_core::{Language, ThemePreference};

use super::groups::{group, open, seed};
use super::tasks::{add, click, has_focus, key, on_tasks, row};
use super::*;
use crate::app::view::actions::{NewTask, OpenCommands};
use crate::state::{Section, TaskList};

fn input(app: &mut Started) -> gpui_kit::Entity<gpui_kit::component::input::InputState> {
    app.view
        .read_with(app.cx, |v, _| v.palette.input_for_tests())
}

/// The line has the focus: the input of the library does not say so as an element.
fn writing(app: &mut Started) -> bool {
    let input = input(app);
    app.cx.update(|window, cx| {
        use gpui_kit::Focusable as _;
        input.focus_handle(cx).is_focused(window)
    })
}

fn type_in(app: &mut Started, text: &str) {
    app.cx.update(|window, cx| window.input(text, cx));
    app.frame();
}

fn is_open(app: &mut Started) -> bool {
    app.present("palette")
}

/// The names of the commands the list shows, in order.
fn shown(app: &mut Started) -> Vec<String> {
    app.view.read_with(app.cx, |v, cx| {
        let commands = v.commands();
        v.palette_found(&commands, cx)
            .iter()
            .map(|found| commands[found.at].name.clone())
            .collect()
    })
}

fn chosen(app: &mut Started) -> usize {
    app.view
        .read_with(app.cx, |v, _| v.palette.chosen_for_tests())
}

fn section(app: &mut Started) -> Section {
    app.view.read_with(app.cx, |v, _| v.session.section)
}

fn status(app: &mut Started) -> String {
    app.view
        .read_with(app.cx, |v, _| v.palette.said.to_string())
}

fn quick_is_open(app: &mut Started) -> bool {
    app.present("quick-add")
}

/// The window with the palette open on `section`'s screen.
fn palette<'a>(
    cx: &'a mut TestAppContext,
    tmp: &tempfile::TempDir,
    locale: &str,
    window: (f32, f32),
) -> Started<'a> {
    seed(tmp);
    let mut app = open(cx, tmp, locale, window);
    key(&mut app, "ctrl-shift-p");
    app
}

#[gpui_kit::test]
fn ctrl_shift_p_and_the_button_open_it_on_every_screen_with_the_focus_in_the_line(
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
            key(&mut app, "ctrl-shift-p");
            assert!(is_open(&mut app), "{name} opens");
            assert!(writing(&mut app), "{name}: the line has the focus");
            assert_eq!(
                app.cx.update(|window, _| window.find("palette").role()),
                Some(Role::Dialog)
            );
            assert_eq!(app.label("palette"), text::commands(language));
            assert_eq!(app.label("palette-keys"), "Ctrl+Shift+P");
            // With it open, the shortcut only leaves the focus in the line.
            key(&mut app, "tab");
            assert!(!writing(&mut app));
            key(&mut app, "ctrl-shift-p");
            assert!(is_open(&mut app) && writing(&mut app));
            key(&mut app, "escape");
            assert!(!is_open(&mut app));
        }
        assert_eq!(app.label("nav-commands"), text::commands(language));
        click(&mut app, "nav-commands");
        assert!(is_open(&mut app) && writing(&mut app));
        // The cross.
        click(&mut app, "palette-close");
        assert!(!is_open(&mut app));
    }
}

#[gpui_kit::test]
fn it_does_not_open_on_the_welcome(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = start(cx, &tmp, "es", None, window_size(BIG.0, BIG.1));
    key(&mut app, "ctrl-shift-p");
    assert!(!is_open(&mut app));
}

#[gpui_kit::test]
fn the_shortcut_is_free_in_the_library_and_is_the_only_one_for_the_action(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let app = start(cx, &tmp, "es", Some("Mine"), window_size(BIG.0, BIG.1));
    let bound = app
        .cx
        .update(|_, cx| cx.all_bindings_for_input(&[Keystroke::parse("ctrl-shift-p").unwrap()]));
    assert_eq!(bound.len(), 1, "something else answers to Ctrl+Shift+P");
    assert!(bound[0].action().partial_eq(&OpenCommands));
}

#[gpui_kit::test]
fn another_box_open_keeps_it_from_opening_over_it_and_it_keeps_the_others_out(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = palette(cx, &tmp, "es", BIG);
    assert!(is_open(&mut app));
    // Ctrl+N and the other shortcuts of the window do nothing behind or over it.
    key(&mut app, "ctrl-n");
    assert!(is_open(&mut app) && !quick_is_open(&mut app));
    key(&mut app, "ctrl-1");
    key(&mut app, "ctrl-b");
    assert_eq!(section(&mut app), Section::Tasks(TaskList::Inbox));
    assert!(
        !app.view
            .read_with(app.cx, |v, _| v.session.sidebar_collapsed())
    );
    key(&mut app, "escape");
    key(&mut app, "ctrl-n");
    assert!(quick_is_open(&mut app));
    key(&mut app, "ctrl-shift-p");
    assert!(!is_open(&mut app), "not over the box to write a task");
    assert!(quick_is_open(&mut app) && writing_in_quick(&mut app));
}

fn writing_in_quick(app: &mut Started) -> bool {
    let input = app.view.read_with(app.cx, |v, _| v.quick.input_for_tests());
    app.cx.update(|window, cx| {
        use gpui_kit::Focusable as _;
        input.focus_handle(cx).is_focused(window)
    })
}

#[gpui_kit::test]
fn it_lists_the_commands_by_group_and_hides_undo_until_there_is_something_to_undo(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = palette(cx, &tmp, "es", BIG);
    let all = shown(&mut app);
    assert_eq!(
        all,
        [
            "Nueva tarea",
            "Buscar tareas",
            "Nuevo grupo",
            "Inicio",
            "Hoy",
            "Entrada",
            "Programadas",
            "Todas",
            "Hogar",
            "Hogar › Cocina",
            "Hogar › Oficina",
            "Universidad",
            "Configuración",
            "Ver como semana",
            "Ver como kanban",
            "Ver como Eisenhower",
            "Contraer la barra lateral",
            "Cambiar de tema",
            "Exportar tareas",
            "Abrir otro workspace",
        ]
    );
    // Something done: Undo is there, in the group of the tasks.
    key(&mut app, "escape");
    key(&mut app, "ctrl-2");
    add(&mut app, "Uno");
    app.cx.update(|window, cx| window.input("", cx));
    let id = row(&mut app, "Uno");
    let mark = super::tasks::mark(&mut app, "Uno");
    let _ = id;
    click(&mut app, mark);
    key(&mut app, "ctrl-shift-p");
    let with_undo = shown(&mut app);
    assert_eq!(with_undo[2], "Deshacer la última acción");
    // With the sidebar collapsed the command says so the other way round.
    key(&mut app, "escape");
    key(&mut app, "ctrl-b");
    key(&mut app, "ctrl-shift-p");
    assert!(shown(&mut app).contains(&"Mostrar la barra lateral".to_string()));
}

#[gpui_kit::test]
fn what_is_written_filters_without_capitals_or_accents_with_every_word_in_any_order(
    cx: &mut TestAppContext,
) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = palette(cx, &tmp, "es", BIG);
    type_in(&mut app, "CONFIGURACION");
    assert_eq!(shown(&mut app), ["Configuración"]);
    key(&mut app, "ctrl-a");
    type_in(&mut app, "cocina hogar");
    assert_eq!(shown(&mut app), ["Hogar › Cocina"]);
    key(&mut app, "ctrl-a");
    type_in(&mut app, "tarea nueva");
    assert_eq!(shown(&mut app), ["Nueva tarea"]);
    // Writing again starts at the first.
    key(&mut app, "ctrl-a");
    type_in(&mut app, "ho");
    assert_eq!(chosen(&mut app), 0);
    // Nothing matches: it says so, and there is no list.
    key(&mut app, "ctrl-a");
    type_in(&mut app, "zzz");
    assert!(app.present("palette-empty") && !app.present("palette-list"));
    assert_eq!(app.label("palette-empty"), "Ningún comando coincide.");
    assert_eq!(status(&mut app), "Ningún comando coincide.");
    // Enter with nothing to run keeps the box.
    key(&mut app, "enter");
    assert!(is_open(&mut app));
}

#[gpui_kit::test]
fn the_arrows_choose_without_leaving_the_field_and_enter_runs(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = palette(cx, &tmp, "es", BIG);
    assert_eq!(chosen(&mut app), 0);
    key(&mut app, "down");
    key(&mut app, "down");
    assert_eq!(chosen(&mut app), 2);
    assert!(writing(&mut app));
    key(&mut app, "up");
    assert_eq!(chosen(&mut app), 1);
    // Round the ends.
    key(&mut app, "up");
    key(&mut app, "up");
    assert_eq!(chosen(&mut app), shown(&mut app).len() - 1);
    key(&mut app, "down");
    assert_eq!(chosen(&mut app), 0);
    // Written, the arrows go through what is left; the chosen one runs.
    type_in(&mut app, "tod");
    assert_eq!(shown(&mut app), ["Todas"]);
    key(&mut app, "enter");
    assert!(!is_open(&mut app));
    assert_eq!(section(&mut app), Section::Tasks(TaskList::All));
}

#[gpui_kit::test]
fn a_click_runs_a_command_and_one_outside_closes_the_box(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = palette(cx, &tmp, "es", BIG);
    // Alone in the list: it is below what the box shows of the whole of it.
    type_in(&mut app, "configuración");
    assert_eq!(shown(&mut app), ["Configuración"]);
    click(&mut app, ("palette-option", 0usize));
    assert!(!is_open(&mut app));
    assert_eq!(section(&mut app), Section::Settings);
    key(&mut app, "ctrl-shift-p");
    click(&mut app, "palette-backdrop");
    app.frame();
    assert!(!is_open(&mut app));
}

#[gpui_kit::test]
fn escape_gives_the_focus_back_to_where_it_was(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", BIG);
    add(&mut app, "Uno");
    assert!(super::tasks::typing(&mut app));
    key(&mut app, "ctrl-shift-p");
    assert!(is_open(&mut app));
    key(&mut app, "escape");
    assert!(!is_open(&mut app));
    assert!(super::tasks::typing(&mut app));
    // From the sidebar's button too.
    click(&mut app, "nav-commands");
    key(&mut app, "escape");
    assert!(has_focus(&mut app, "nav-commands"));
}

#[gpui_kit::test]
fn new_task_closes_the_palette_before_opening_the_box_to_write_it(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = palette(cx, &tmp, "es", BIG);
    type_in(&mut app, "nueva");
    key(&mut app, "enter");
    assert!(!is_open(&mut app));
    assert!(quick_is_open(&mut app) && writing_in_quick(&mut app));
    // And closing it takes the focus back to what the palette had it from.
    key(&mut app, "escape");
    assert!(!quick_is_open(&mut app));
}

#[gpui_kit::test]
fn undo_runs_from_the_palette_and_brings_the_task_back(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = on_tasks(cx, &tmp, "es", BIG);
    add(&mut app, "Uno");
    let mark = super::tasks::mark(&mut app, "Uno");
    click(&mut app, mark);
    assert!(super::tasks::titles(&mut app, false).is_empty());
    key(&mut app, "ctrl-shift-p");
    // Ctrl+Z with the palette open does not undo what is behind.
    key(&mut app, "ctrl-z");
    assert!(super::tasks::titles(&mut app, false).is_empty());
    type_in(&mut app, "deshacer");
    key(&mut app, "enter");
    assert!(!is_open(&mut app));
    assert_eq!(super::tasks::titles(&mut app, false), ["Uno"]);
}

#[gpui_kit::test]
fn new_group_asks_for_its_name_in_the_panel_even_where_the_panel_is_over_the_list(
    cx: &mut TestAppContext,
) {
    for window in [BIG, SMALL] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = start(cx, &tmp, "es", None, window_size(window.0, window.1));
        key(&mut app, "ctrl-,");
        key(&mut app, "ctrl-shift-p");
        type_in(&mut app, "nuevo grupo");
        key(&mut app, "enter");
        assert!(!is_open(&mut app));
        assert!(matches!(section(&mut app), Section::Tasks(_)));
        assert!(
            typing_group_name(&mut app),
            "{window:?}: the name has the focus"
        );
        app.cx.update(|window, cx| {
            window.input("Trabajo", cx);
            window.press("enter", cx);
        });
        app.frame();
        let names: Vec<String> = app.view.read_with(app.cx, |v, _| {
            v.session.groups().iter().map(|g| g.name.clone()).collect()
        });
        assert!(names.contains(&"Trabajo".to_string()), "{names:?}");
    }
}

fn typing_group_name(app: &mut Started) -> bool {
    app.present("group-field")
}

#[gpui_kit::test]
fn it_goes_to_home_the_lists_each_group_and_the_settings(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = palette(cx, &tmp, "es", BIG);
    for (typed, expected) in [
        ("inicio", Section::Home),
        ("programadas", Section::Tasks(TaskList::Scheduled)),
        ("hoy", Section::Tasks(TaskList::Today)),
        ("entrada", Section::Tasks(TaskList::Inbox)),
        ("configuracion", Section::Settings),
    ] {
        type_in(&mut app, typed);
        key(&mut app, "enter");
        assert_eq!(section(&mut app), expected, "{typed}");
        assert!(!is_open(&mut app));
        key(&mut app, "ctrl-shift-p");
    }
    let kitchen = group(&mut app, "Cocina");
    type_in(&mut app, "hogar cocina");
    key(&mut app, "enter");
    assert_eq!(section(&mut app), Section::Tasks(TaskList::Group(kitchen)));
    // On the new screen the focus is on something that is there.
    assert!(app.cx.update(|window, cx| window.focused(cx).is_some()));
    key(&mut app, "ctrl-shift-p");
    type_in(&mut app, "universidad");
    key(&mut app, "enter");
    let university = group(&mut app, "Universidad");
    assert_eq!(
        section(&mut app),
        Section::Tasks(TaskList::Group(university))
    );
}

#[gpui_kit::test]
fn the_application_commands_do_what_their_buttons_do(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = palette(cx, &tmp, "es", BIG);
    type_in(&mut app, "barra");
    key(&mut app, "enter");
    assert!(
        app.view
            .read_with(app.cx, |v, _| v.session.sidebar_collapsed())
    );
    assert!(!is_open(&mut app));
    key(&mut app, "ctrl-shift-p");
    type_in(&mut app, "barra");
    assert_eq!(shown(&mut app), ["Mostrar la barra lateral"]);
    key(&mut app, "enter");
    assert!(
        !app.view
            .read_with(app.cx, |v, _| v.session.sidebar_collapsed())
    );

    key(&mut app, "ctrl-shift-p");
    type_in(&mut app, "tema");
    key(&mut app, "enter");
    let theme = app.view.read_with(app.cx, |v, _| v.session.theme());
    assert_eq!(theme, ThemePreference::Dark);
    key(&mut app, "ctrl-shift-p");
    type_in(&mut app, "tema");
    key(&mut app, "enter");
    let theme = app.view.read_with(app.cx, |v, _| v.session.theme());
    assert_eq!(theme, ThemePreference::Light);

    key(&mut app, "ctrl-shift-p");
    type_in(&mut app, "exportar");
    key(&mut app, "enter");
    assert_eq!(section(&mut app), Section::Settings);
    assert!(app.view.read_with(app.cx, |v, _| v.export.busy()));

    // Another workspace: back to the welcome.
    key(&mut app, "ctrl-shift-p");
    assert!(
        !shown(&mut app).contains(&"Exportar tareas".to_string()),
        "while it is going on"
    );
    type_in(&mut app, "otro workspace");
    key(&mut app, "enter");
    assert!(app.present("create"));
}

#[gpui_kit::test]
fn the_shortcut_shown_is_the_one_in_the_keymap(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = palette(cx, &tmp, "es", BIG);
    assert!(app.label(("palette-option", 0usize)).ends_with(", Ctrl+N"));
    let at = shown(&mut app).iter().position(|n| n == "Hoy").unwrap();
    assert!(app.label(("palette-option", at)).ends_with(", Ctrl+1"));
    // One that has no key says none.
    let at = shown(&mut app).iter().position(|n| n == "Hogar").unwrap();
    assert_eq!(app.label(("palette-option", at)), "Hogar");
    // Another key for the same action is the one shown, with no change to the palette.
    key(&mut app, "escape");
    app.cx
        .update(|_, cx| cx.bind_keys([KeyBinding::new("ctrl-alt-m", NewTask, None)]));
    key(&mut app, "ctrl-shift-p");
    assert!(
        app.label(("palette-option", 0usize))
            .ends_with(", Ctrl+Alt+M")
    );
}

#[gpui_kit::test]
fn a_screen_reader_gets_a_list_with_the_chosen_option_and_how_many_are_left(
    cx: &mut TestAppContext,
) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = palette(cx, &tmp, locale, BIG);
        assert_eq!(
            app.cx
                .update(|window, _| window.find("palette-list").role()),
            Some(Role::ListBox)
        );
        assert_eq!(app.label("palette-list"), text::commands_list(language));
        let option = |app: &mut Started, at: usize| {
            app.cx.update(|window, _| {
                let found = window.find(("palette-option", at));
                (found.role(), found.selected())
            })
        };
        assert_eq!(option(&mut app, 0), (Some(Role::ListBoxOption), Some(true)));
        assert_eq!(
            option(&mut app, 1),
            (Some(Role::ListBoxOption), Some(false))
        );
        assert_eq!(
            status(&mut app),
            format!("{}, Ctrl+N", text::new_task(language))
        );
        key(&mut app, "down");
        assert_eq!(option(&mut app, 1), (Some(Role::ListBoxOption), Some(true)));
        assert_eq!(
            status(&mut app),
            format!("{}, Ctrl+F", text::command_search(language))
        );
        type_in(&mut app, "o");
        let left = shown(&mut app).len();
        assert!(status(&mut app).starts_with(&text::commands_found(language, left)));
    }
}

#[gpui_kit::test]
fn it_fits_the_smallest_window_in_both_languages_and_both_themes(cx: &mut TestAppContext) {
    for locale in ["es", "en-US"] {
        for dark in [false, true] {
            let tmp = tempfile::tempdir().unwrap();
            let mut app = palette(cx, &tmp, locale, SMALL);
            if dark {
                app.view.update(app.cx, |v, cx| {
                    v.session.set_theme(ThemePreference::Dark);
                    cx.notify();
                });
                app.frame();
            }
            let bounds = app.cx.update(|window, _| window.find("palette").bounds());
            let window_bounds = app.cx.update(|window, _| window.bounds());
            assert!(bounds.left() >= window_bounds.left(), "{locale} {dark}");
            assert!(bounds.right() <= window_bounds.right());
            assert!(bounds.top() >= window_bounds.top());
            assert!(
                bounds.bottom() <= window_bounds.bottom(),
                "{bounds:?} in {window_bounds:?}"
            );
            // The foot of the list is reachable: the hint and the field are both inside.
            for id in ["palette-hint", "palette-field", "palette-heading"] {
                let inside = app.cx.update(|window, _| window.find(id).bounds());
                assert!(
                    bounds.contains(&inside.origin) && bounds.contains(&inside.bottom_right()),
                    "{id}"
                );
            }
        }
    }
}

#[gpui_kit::test]
fn it_changes_the_view_of_the_list_and_offers_only_the_others(cx: &mut TestAppContext) {
    use open_productivity_core::TaskView;
    let tmp = tempfile::tempdir().unwrap();
    let mut app = palette(cx, &tmp, "es", BIG);
    key(&mut app, "escape");
    key(&mut app, "ctrl-,");
    key(&mut app, "ctrl-shift-p");
    type_in(&mut app, "ver como");
    assert!(shown(&mut app).is_empty(), "the settings are not a list");
    key(&mut app, "escape");
    key(&mut app, "ctrl-1");
    key(&mut app, "ctrl-shift-p");
    type_in(&mut app, "semana");
    assert!(shown(&mut app).is_empty(), "today has a single day");
    key(&mut app, "escape");
    key(&mut app, "ctrl-2");
    add(&mut app, "Uno");
    let id = row(&mut app, "Uno");
    app.cx.update(|window, cx| window.input("", cx));
    click(&mut app, id);
    key(&mut app, "escape");
    for (typed, view, back) in [
        ("como eisenhower", TaskView::Eisenhower, "Ver como lista"),
        ("como semana", TaskView::Week, "Ver como lista"),
        ("como kanban", TaskView::Kanban, "Ver como semana"),
        ("como lista", TaskView::List, "Ver como Eisenhower"),
    ] {
        key(&mut app, "ctrl-shift-p");
        type_in(&mut app, typed);
        key(&mut app, "enter");
        let inbox = crate::state::TaskList::Inbox;
        let now = app
            .view
            .read_with(app.cx, |v, _| v.session.task_view(inbox));
        assert_eq!(now, view);
        let focused = app
            .cx
            .update(|window, cx| window.focused(cx).is_some_and(|f| f.is_rendered(window)));
        assert!(focused, "the focus is on something that is drawn");
        key(&mut app, "ctrl-shift-p");
        type_in(&mut app, "ver como");
        assert!(shown(&mut app).contains(&back.to_string()));
        key(&mut app, "escape");
    }
}

#[gpui_kit::test]
fn it_opens_the_search_and_neither_box_opens_over_the_other(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = palette(cx, &tmp, "es", BIG);
    let searching = |app: &mut Started| app.view.read_with(app.cx, |v, _| v.search.open);
    key(&mut app, "ctrl-f");
    assert!(!searching(&mut app) && is_open(&mut app));
    type_in(&mut app, "buscar");
    key(&mut app, "enter");
    assert!(searching(&mut app) && !is_open(&mut app));
    key(&mut app, "ctrl-shift-p");
    assert!(searching(&mut app) && !is_open(&mut app));
    key(&mut app, "ctrl-n");
    assert!(!quick_is_open(&mut app));
    key(&mut app, "escape");
    assert!(!searching(&mut app));
}
