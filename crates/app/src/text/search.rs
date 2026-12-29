// SPDX-License-Identifier: GPL-3.0-or-later

//! The box to search the tasks.

use open_productivity_core::Language;
use open_productivity_core::search::Place;

use super::pick;

pub fn search_title(l: Language) -> &'static str {
    pick(l, "Buscar tareas", "Search tasks")
}

pub fn search_placeholder(l: Language) -> &'static str {
    pick(l, "Título, nota o subtarea", "Title, note or subtask")
}

pub fn search_field_label(l: Language) -> &'static str {
    pick(l, "Buscar", "Search")
}

pub fn search_clear(l: Language) -> &'static str {
    pick(l, "Borrar lo escrito", "Clear what is written")
}

pub fn search_close(l: Language) -> &'static str {
    pick(l, "Cerrar", "Close")
}

pub fn search_help(l: Language) -> &'static str {
    pick(
        l,
        "Busca en todas tus tareas, también en las completadas. No importan las mayúsculas ni los acentos.",
        "Searches all your tasks, the completed ones too. Capitals and accents do not matter.",
    )
}

pub fn search_help_hint(l: Language) -> &'static str {
    pick(l, "Esc para cerrar", "Esc to close")
}

pub fn search_results_hint(l: Language) -> &'static str {
    pick(
        l,
        "↑↓ para elegir · Enter para abrir",
        "↑↓ to choose · Enter to open",
    )
}

pub fn search_pending(l: Language) -> &'static str {
    pick(l, "Pendientes", "Pending")
}

pub fn search_completed(l: Language) -> &'static str {
    pick(l, "Completadas", "Completed")
}

pub fn search_results_label(l: Language) -> &'static str {
    pick(l, "Resultados", "Results")
}

/// What a screen reader is told when the results change.
pub fn search_count(l: Language, count: usize) -> String {
    match (l, count) {
        (Language::Es, 1) => "1 resultado".into(),
        (Language::Es, n) => format!("{n} resultados"),
        (Language::En, 1) => "1 result".into(),
        (Language::En, n) => format!("{n} results"),
    }
}

pub fn search_none(l: Language, query: &str) -> String {
    match l {
        Language::Es => format!("Ninguna tarea contiene «{query}»."),
        Language::En => format!("No task contains “{query}”."),
    }
}

pub fn search_create(l: Language, title: &str) -> String {
    match l {
        Language::Es => format!("Crear la tarea «{title}»"),
        Language::En => format!("Create the task “{title}”"),
    }
}

pub fn search_create_hint(l: Language) -> &'static str {
    pick(
        l,
        "La crea en Entrada, con los datos que hayas escrito",
        "It goes to Inbox, with the details you wrote",
    )
}

pub fn search_place(l: Language, place: Place) -> &'static str {
    match (l, place) {
        (Language::Es, Place::Note) => "Nota",
        (Language::Es, Place::Subtask) => "Subtarea",
        (Language::En, Place::Note) => "Note",
        (Language::En, Place::Subtask) => "Subtask",
    }
}

/// The name of a result for a screen reader: the task, where it matched, and where it is.
pub fn search_result_name(
    l: Language,
    title: &str,
    completed: bool,
    found: Option<&str>,
    whereabouts: &str,
) -> String {
    let mut said = title.to_string();
    if completed {
        said.push_str(pick(l, ", completada", ", completed"));
    }
    if let Some(found) = found {
        said.push_str(&format!(", {found}"));
    }
    said.push_str(&format!(", {whereabouts}"));
    said
}
