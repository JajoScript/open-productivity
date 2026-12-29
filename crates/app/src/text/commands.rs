// SPDX-License-Identifier: GPL-3.0-or-later

//! The palette of commands and the commands it lists.

use super::{nav_home, nav_settings, pick, view_name};
use open_productivity_core::{Language, TaskView};

pub fn commands(l: Language) -> &'static str {
    pick(l, "Comandos", "Commands")
}

pub fn commands_placeholder(l: Language) -> &'static str {
    pick(l, "Escribe un comando", "Type a command")
}

pub fn commands_close(l: Language) -> &'static str {
    pick(l, "Cerrar los comandos", "Close the commands")
}

pub fn commands_list(l: Language) -> &'static str {
    pick(l, "Comandos disponibles", "Available commands")
}

pub fn commands_none(l: Language) -> &'static str {
    pick(l, "Ningún comando coincide.", "No command matches.")
}

pub fn commands_hint(l: Language) -> &'static str {
    pick(
        l,
        "↑↓ para elegir · Enter para ejecutar · Esc para cerrar",
        "↑↓ to choose · Enter to run · Esc to close",
    )
}

/// What a screen reader says when the list was filtered.
pub fn commands_found(l: Language, count: usize) -> String {
    match (l, count) {
        (Language::Es, 1) => "1 comando".to_string(),
        (Language::Es, n) => format!("{n} comandos"),
        (Language::En, 1) => "1 command".to_string(),
        (Language::En, n) => format!("{n} commands"),
    }
}

/// What a screen reader says of the command that is chosen: what it is and its shortcut.
pub fn command_said(name: &str, shortcut: Option<&str>) -> String {
    match shortcut {
        Some(keys) => format!("{name}, {keys}"),
        None => name.to_string(),
    }
}

pub fn command_search(l: Language) -> &'static str {
    pick(l, "Buscar tareas", "Search tasks")
}

pub fn commands_group_tasks(l: Language) -> &'static str {
    pick(l, "Tareas", "Tasks")
}

pub fn commands_group_view(l: Language) -> &'static str {
    pick(l, "Vista de esta lista", "View of this list")
}

/// "Ver como lista", "View as list". Eisenhower is a name and keeps its capital.
pub fn command_view_as(l: Language, view: TaskView) -> String {
    let name = match view {
        TaskView::Eisenhower => view_name(l, view).to_string(),
        _ => view_name(l, view).to_lowercase(),
    };
    format!("{} {name}", pick(l, "Ver como", "View as"))
}

pub fn commands_group_go(l: Language) -> &'static str {
    pick(l, "Ir a", "Go to")
}

pub fn commands_group_app(l: Language) -> &'static str {
    pick(l, "Aplicación", "Application")
}

pub fn command_undo(l: Language) -> &'static str {
    pick(l, "Deshacer la última acción", "Undo the last action")
}

pub fn command_go_home(l: Language) -> &'static str {
    nav_home(l)
}

pub fn command_go_settings(l: Language) -> &'static str {
    nav_settings(l)
}

pub fn command_collapse_sidebar(l: Language) -> &'static str {
    pick(l, "Contraer la barra lateral", "Collapse the sidebar")
}

pub fn command_show_sidebar(l: Language) -> &'static str {
    pick(l, "Mostrar la barra lateral", "Show the sidebar")
}

pub fn command_switch_theme(l: Language) -> &'static str {
    pick(l, "Cambiar de tema", "Switch theme")
}

pub fn command_export(l: Language) -> &'static str {
    pick(l, "Exportar tareas", "Export tasks")
}

pub fn command_open_workspace(l: Language) -> &'static str {
    pick(l, "Abrir otro workspace", "Open another workspace")
}
