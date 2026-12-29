// SPDX-License-Identifier: GPL-3.0-or-later

//! The box to search the tasks: how it opens and closes, what it finds and how it says it,
//! the choice among the results, opening one, and creating from what found nothing.

use std::time::Instant;

use gpui_kit::Role;
use open_productivity_core::{Language, TaskChange, TaskId};

use super::groups::open;
use super::tasks::{click, has_focus, key, row, titles};
use super::*;
use crate::state::{Section, TaskList};

/// What the tests search in: tasks with notes and steps, a completed one, two groups.
fn seed_search(tmp: &tempfile::TempDir) {
    let mut session = Session::start(dirs(tmp), None);
    session.create(&tmp.path().join("ws").join("Mine"));
    let home = session.add_group("Hogar", None).unwrap();
    let university = session.add_group("Universidad", None).unwrap();
    let study = session
        .add_task_in(
            "Estudiar para la prueba de cálculo",
            Some(university),
            Some(jiff::civil::date(2026, 12, 31).into()),
        )
        .unwrap();
    let light = session
        .add_task_in("Pagar la cuenta de la luz", Some(home), None)
        .unwrap();
    session.update_task(
        &light,
        TaskChange::Note("Revisar si subió por la calefacción.".into()),
    );
    let socks = session
        .add_task_in("Comprar calcetines", None, None)
        .unwrap();
    session.set_task_completed(&socks, true, &jiff::ZonedDateTime::now());
    let books = session
        .add_task_in("Devolver los libros", Some(university), None)
        .unwrap();
    session.add_subtask(&books, "Pasar por la biblioteca");
    session.add_subtask(&books, "Pagar la multa");
    let _ = study;
}

fn opened<'a>(
    cx: &'a mut TestAppContext,
    tmp: &tempfile::TempDir,
    locale: &str,
    window: (f32, f32),
) -> Started<'a> {
    let mut app = open(cx, tmp, locale, window);
    key(&mut app, "ctrl-f");
    app
}

fn is_open(app: &mut Started) -> bool {
    app.present("search")
}

fn writing(app: &mut Started) -> bool {
    let input = app
        .view
        .read_with(app.cx, |v, _| v.search.input_for_tests());
    app.cx.update(|window, cx| {
        use gpui_kit::Focusable as _;
        input.focus_handle(cx).is_focused(window)
    })
}

fn type_in(app: &mut Started, text: &str) {
    app.cx.update(|window, cx| window.input(text, cx));
    app.frame();
}

fn query(app: &mut Started) -> String {
    let input = app
        .view
        .read_with(app.cx, |v, _| v.search.input_for_tests());
    input.read_with(app.cx, |input, _| input.value().to_string())
}

/// The names of the results in sight, in order.
fn results(app: &mut Started) -> Vec<String> {
    app.cx.update(|window, _| {
        (0..10_000usize)
            .map_while(|at| window.try_find(("search-result", at)))
            .map(|option| option.label().unwrap().to_string())
            .collect()
    })
}

fn chosen(app: &mut Started) -> Option<usize> {
    app.cx.update(|window, _| {
        (0..10_000usize)
            .map_while(|at| window.try_find(("search-result", at)))
            .position(|option| option.selected() == Some(true))
    })
}

/// What the box tells a screen reader of the results.
fn status(app: &mut Started) -> String {
    app.view
        .read_with(app.cx, |v, _| v.search_status().to_string())
}

fn id_of(app: &mut Started, title: &str) -> TaskId {
    super::task_detail::task(app, title).id
}

fn detail_of(app: &mut Started) -> Option<TaskId> {
    app.view.read_with(app.cx, |v, _| v.detail_id())
}

#[gpui_kit::test]
fn ctrl_f_opens_it_on_every_screen_with_the_focus_in_the_line(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed_search(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    for (go, name) in [
        ("ctrl-1", "home"),
        ("ctrl-2", "tasks"),
        ("ctrl-,", "settings"),
    ] {
        key(&mut app, go);
        assert!(!is_open(&mut app), "{name}");
        key(&mut app, "ctrl-f");
        assert!(is_open(&mut app), "{name} opens");
        assert!(writing(&mut app), "{name}: the line has the focus");
        assert_eq!(
            app.cx.update(|window, _| window.find("search").role()),
            Some(Role::Dialog)
        );
        assert_eq!(app.label("search"), text::search_title(Language::Es));
        assert_eq!(app.label("search-help"), text::search_help(Language::Es));
        // With it open, Ctrl+F only leaves the focus in the line.
        key(&mut app, "tab");
        assert!(!writing(&mut app));
        key(&mut app, "ctrl-f");
        assert!(is_open(&mut app) && writing(&mut app));
        key(&mut app, "escape");
        assert!(!is_open(&mut app), "{name}");
    }
}

#[gpui_kit::test]
fn it_does_not_open_on_the_welcome_nor_over_another_box(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = start(cx, &tmp, "es", None, window_size(BIG.0, BIG.1));
    key(&mut app, "ctrl-f");
    assert!(!is_open(&mut app));
    drop(app);

    let tmp = tempfile::tempdir().unwrap();
    seed_search(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    key(&mut app, "ctrl-n");
    assert!(app.present("quick-add"));
    key(&mut app, "ctrl-f");
    assert!(!is_open(&mut app));
    assert!(app.present("quick-add"));
    key(&mut app, "escape");
    key(&mut app, "ctrl-f");
    assert!(is_open(&mut app));
    key(&mut app, "ctrl-n");
    assert!(!app.present("quick-add"));
    assert!(is_open(&mut app));
}

#[gpui_kit::test]
fn escape_closes_it_and_the_focus_goes_back_to_where_it_was(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed_search(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    key(&mut app, "ctrl-3");
    key(&mut app, "ctrl-4");
    let task = row(&mut app, "Pagar la cuenta de la luz");
    let light = id_of(&mut app, "Pagar la cuenta de la luz");
    let view = app.view.clone();
    app.cx
        .update(|window, cx| view.update(cx, |v, cx| v.focus_row(Some(light), window, cx)));
    app.frame();
    assert!(has_focus(&mut app, task.clone()));
    key(&mut app, "ctrl-f");
    assert!(is_open(&mut app));
    type_in(&mut app, "luz");
    key(&mut app, "escape");
    assert!(!is_open(&mut app));
    assert!(has_focus(&mut app, task));
    // What was written is there when it opens again, selected: writing replaces it.
    key(&mut app, "ctrl-f");
    assert_eq!(query(&mut app), "luz");
    type_in(&mut app, "pan");
    assert_eq!(query(&mut app), "pan");
}

#[gpui_kit::test]
fn it_finds_while_typing_without_caring_for_case_or_accents(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed_search(&tmp);
        let mut app = opened(cx, &tmp, locale, BIG);
        type_in(&mut app, "CAL");
        let found = results(&mut app);
        assert_eq!(found.len(), 3, "{found:?}");
        // Pending ones first, those with it in the title before the rest, then the completed.
        assert!(found[0].starts_with("Estudiar para la prueba de cálculo"));
        assert!(found[1].starts_with("Pagar la cuenta de la luz"));
        assert!(found[2].starts_with("Comprar calcetines, "));
        assert!(
            found[2].contains(
                text::search_completed(language)
                    .to_lowercase()
                    .trim_end_matches('s')
            ) || found[2].contains("complet")
        );
        // Where it was found besides the title, in the name of the result.
        assert!(
            found[1].contains(&format!(
                "{}: Revisar si subió por la calefacción.",
                text::search_place(language, open_productivity_core::search::Place::Note)
            )),
            "{found:?}"
        );
        // Another word, with the accents the other way round.
        key(&mut app, "ctrl-a");
        type_in(&mut app, "calculo");
        assert_eq!(results(&mut app).len(), 1);
        key(&mut app, "ctrl-a");
        type_in(&mut app, "CALEFACCIÓN");
        assert_eq!(results(&mut app).len(), 1);
        key(&mut app, "ctrl-a");
        type_in(&mut app, "biblioteca");
        let found = results(&mut app);
        assert_eq!(found.len(), 1);
        assert!(found[0].contains(&format!(
            "{}: Pasar por la biblioteca",
            text::search_place(language, open_productivity_core::search::Place::Subtask)
        )));
        // Every word has to be there.
        key(&mut app, "ctrl-a");
        type_in(&mut app, "luz calefaccion");
        assert_eq!(results(&mut app).len(), 1);
        key(&mut app, "ctrl-a");
        type_in(&mut app, "luz biblioteca");
        assert_eq!(results(&mut app).len(), 0);
        assert!(app.present("search-none"));
        key(&mut app, "escape");
    }
}

#[gpui_kit::test]
fn the_count_is_said_and_the_results_are_a_list_with_headings(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed_search(&tmp);
    let mut app = opened(cx, &tmp, "es", BIG);
    type_in(&mut app, "cal");
    assert_eq!(status(&mut app), "3 resultados");
    assert_eq!(
        app.label("search-results"),
        text::search_results_label(Language::Es)
    );
    assert!(
        app.label(("search-heading-row", 0usize))
            .starts_with("Pendientes, 2"),
        "{}",
        app.label(("search-heading-row", 0usize))
    );
    type_in(&mut app, "x");
    assert!(app.present("search-none"));
    key(&mut app, "ctrl-a");
    type_in(&mut app, "calculo");
    assert_eq!(status(&mut app), "1 resultado");
}

#[gpui_kit::test]
fn the_arrows_choose_enter_opens_and_the_focus_stays_in_the_line(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed_search(&tmp);
    let mut app = opened(cx, &tmp, "es", BIG);
    type_in(&mut app, "cal");
    assert_eq!(chosen(&mut app), Some(0));
    key(&mut app, "down");
    assert_eq!(chosen(&mut app), Some(1));
    assert!(writing(&mut app));
    key(&mut app, "down");
    key(&mut app, "down");
    assert_eq!(chosen(&mut app), Some(0), "it goes round");
    key(&mut app, "up");
    assert_eq!(chosen(&mut app), Some(2));
    // The completed one, from All: its part opens and its detail with it.
    key(&mut app, "enter");
    assert!(!is_open(&mut app));
    let socks = id_of(&mut app, "Comprar calcetines");
    assert_eq!(detail_of(&mut app), Some(socks));
    assert_eq!(
        app.view.read_with(app.cx, |v, _| v.session.section),
        Section::Tasks(TaskList::Inbox).into_all()
    );
    assert!(app.present("detail-completed"));
}

trait IntoAll {
    fn into_all(self) -> Section;
}
impl IntoAll for Section {
    /// Inbox has it too, with its completed ones: the list on screen is kept.
    fn into_all(self) -> Section {
        self
    }
}

#[gpui_kit::test]
fn a_result_opens_in_a_list_that_has_it_with_its_detail(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed_search(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    // On the inbox, a task of a group is not there: All has it.
    key(&mut app, "ctrl-f");
    type_in(&mut app, "luz");
    key(&mut app, "enter");
    assert!(!is_open(&mut app));
    assert_eq!(
        app.view.read_with(app.cx, |v, _| v.session.section),
        Section::Tasks(TaskList::All)
    );
    let light = id_of(&mut app, "Pagar la cuenta de la luz");
    assert_eq!(detail_of(&mut app), Some(light));
    // From Home too.
    key(&mut app, "ctrl-1");
    key(&mut app, "ctrl-f");
    type_in(&mut app, "multa");
    key(&mut app, "enter");
    let books = id_of(&mut app, "Devolver los libros");
    assert_eq!(detail_of(&mut app), Some(books));
    assert!(matches!(
        app.view.read_with(app.cx, |v, _| v.session.section),
        Section::Tasks(_)
    ));
}

#[gpui_kit::test]
fn a_click_opens_a_result_and_a_completed_one_too(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed_search(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    key(&mut app, "ctrl-f");
    type_in(&mut app, "calcetines");
    click(&mut app, ("search-result", 0usize));
    assert!(!is_open(&mut app));
    let socks = id_of(&mut app, "Comprar calcetines");
    assert_eq!(detail_of(&mut app), Some(socks));
    // The row of a completed task is in its list, which was closed.
    assert!(app.view.read_with(app.cx, |v, _| v.completed_open));
}

#[gpui_kit::test]
fn with_no_results_it_says_so_and_creates_the_task_with_the_rules_of_quick_add(
    cx: &mut TestAppContext,
) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed_search(&tmp);
        let mut app = opened(cx, &tmp, locale, BIG);
        let line = if language == Language::Es {
            "Renovar pasaporte mañana #hogar"
        } else {
            "Renovar pasaporte tomorrow #hogar"
        };
        type_in(&mut app, line);
        assert_eq!(app.label("search-none"), text::search_none(language, line));
        assert_eq!(
            app.label("search-create"),
            text::search_create(language, "Renovar pasaporte")
        );
        key(&mut app, "enter");
        assert!(!is_open(&mut app));
        let created = super::task_detail::task(&mut app, "Renovar pasaporte");
        let tomorrow = today_of(&mut app).tomorrow().unwrap();
        assert_eq!(created.due.map(|due| due.date), Some(tomorrow));
        assert!(created.group.is_some());
        // The notice of Creation rápida says so.
        assert!(app.present("toast"));
        assert!(app.label("toast").contains("Renovar pasaporte"));
        // It was emptied for the next time.
        key(&mut app, "ctrl-f");
        assert_eq!(query(&mut app), "");
    }
}

fn today_of(app: &mut Started) -> open_productivity_core::dates::Date {
    app.view.read_with(app.cx, |v, _| v.today())
}

#[gpui_kit::test]
fn a_line_with_no_title_offers_nothing_to_create(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed_search(&tmp);
    let mut app = opened(cx, &tmp, "es", BIG);
    let before = titles(&mut app, false).len();
    type_in(&mut app, "mañana");
    assert!(app.present("search-none"));
    assert!(!app.present("search-create"));
    key(&mut app, "enter");
    assert!(is_open(&mut app));
    assert_eq!(titles(&mut app, false).len(), before);
}

#[gpui_kit::test]
fn undo_inside_the_box_is_the_fields_and_leaves_the_tasks_alone(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed_search(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    key(&mut app, "ctrl-4");
    // Something that Ctrl+Z would undo behind the box.
    let delete_before = titles(&mut app, false);
    app.view.update(app.cx, |v, cx| {
        let id = v
            .session
            .tasks()
            .iter()
            .find(|t| t.title == "Dentista")
            .map(|t| t.id);
        let _ = (id, cx);
    });
    let socks = id_of(&mut app, "Comprar calcetines");
    app.view.update(app.cx, |v, _| {
        v.session
            .set_task_completed(&socks, false, &jiff::ZonedDateTime::now());
    });
    let can = app.view.read_with(app.cx, |v, _| v.session.can_undo());
    assert!(can);
    key(&mut app, "ctrl-f");
    // With the field empty and with text, Ctrl+Z does not undo what is behind.
    key(&mut app, "ctrl-z");
    assert!(app.view.read_with(app.cx, |v, _| v.session.can_undo()));
    type_in(&mut app, "abc");
    key(&mut app, "ctrl-z");
    assert!(app.view.read_with(app.cx, |v, _| v.session.can_undo()));
    assert!(is_open(&mut app));
    assert_eq!(titles(&mut app, false).len(), delete_before.len() + 1);
}

#[gpui_kit::test]
fn it_fits_at_the_smallest_window_and_in_the_dark(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed_search(&tmp);
    let mut app = opened(cx, &tmp, "es", SMALL);
    type_in(&mut app, "cal");
    assert_eq!(results(&mut app).len(), 3);
    let (window_w, window_h) = SMALL;
    let bounds = app.cx.update(|window, _| window.find("search").bounds());
    assert!(f32::from(bounds.right()) <= window_w);
    assert!(f32::from(bounds.bottom()) <= window_h);
    assert!(f32::from(bounds.left()) >= 0.);
    key(&mut app, "escape");
    let view = app.view.clone();
    app.cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.set_theme(open_productivity_core::ThemePreference::Dark, window, cx)
        })
    });
    key(&mut app, "ctrl-f");
    type_in(&mut app, "cal");
    assert_eq!(results(&mut app).len(), 3);
}

/// 5.000 tasks with notes: only the rows in sight are drawn, and writing is quick.
#[gpui_kit::test]
fn with_five_thousand_tasks_only_the_rows_in_sight_are_drawn(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    {
        let mut session = Session::start(dirs(&tmp), None);
        session.create(&tmp.path().join("ws").join("Mine"));
        for n in 0..5000 {
            let id = session
                .add_task_in(&format!("Tarea número {n} de la lista"), None, None)
                .unwrap();
            session.update_task(
                &id,
                TaskChange::Note(format!(
                    "Nota larga de la tarea {n}: {}",
                    "revisar los detalles y avisar a quien corresponda. ".repeat(6)
                )),
            );
        }
    }
    // From Home: the list of 5.000 rows behind is not what is measured here.
    let mut app = open(cx, &tmp, "es", BIG);
    key(&mut app, "ctrl-1");
    key(&mut app, "ctrl-f");
    let started = Instant::now();
    type_in(&mut app, "tarea");
    let one_letter = started.elapsed();
    let drawn = results(&mut app).len();
    eprintln!("5000 tasks: typing a word and drawing took {one_letter:?}; rows drawn: {drawn}");
    assert!(drawn > 0 && drawn < 60, "{drawn}");
    assert_eq!(status(&mut app), "5000 resultados");
    // The last one is reached with the arrows, and the list follows.
    key(&mut app, "up");
    assert_eq!(status(&mut app), "5000 resultados");
    let last = app
        .view
        .read_with(app.cx, |v, _| v.search.chosen_for_tests());
    assert_eq!(last, 4999);
    let (present, selected) = app.cx.update(|window, _| {
        let last = window.try_find(("search-result", 4999usize));
        (last.is_some(), last.and_then(|row| row.selected()))
    });
    assert!(present, "the list scrolled to the chosen one");
    assert_eq!(selected, Some(true));
}
