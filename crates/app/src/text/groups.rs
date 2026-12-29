// SPDX-License-Identifier: GPL-3.0-or-later

//! The groups of tasks and moving into them.

use super::{pending_count, pick};
use open_productivity_core::Language;

pub fn groups_title(l: Language) -> &'static str {
    pick(l, "Grupos", "Groups")
}

pub fn new_group(l: Language) -> &'static str {
    pick(l, "Nuevo grupo", "New group")
}

pub fn new_subgroup(l: Language) -> &'static str {
    pick(l, "Nuevo subgrupo", "New subgroup")
}

pub fn rename(l: Language) -> &'static str {
    pick(l, "Renombrar", "Rename")
}

pub fn move_into_group(l: Language, name: &str) -> String {
    match l {
        Language::Es => format!("Mover dentro de {name}"),
        Language::En => format!("Move into {name}"),
    }
}

pub fn move_out_of_group(l: Language, name: &str) -> String {
    match l {
        Language::Es => format!("Sacar de {name}"),
        Language::En => format!("Move out of {name}"),
    }
}

pub fn delete_group(l: Language) -> &'static str {
    pick(l, "Eliminar grupo…", "Delete group…")
}

pub fn group_name_label(l: Language) -> &'static str {
    pick(l, "Nombre del grupo", "Group name")
}

pub fn group_name_hint(l: Language) -> &'static str {
    pick(l, "Enter guarda · Esc cancela", "Enter saves · Esc cancels")
}

pub fn group_name_empty(l: Language) -> &'static str {
    pick(l, "Escribe un nombre.", "Write a name.")
}

pub fn group_name_taken(l: Language) -> &'static str {
    pick(
        l,
        "Ya hay un grupo con ese nombre.",
        "There is already a group with that name.",
    )
}

/// The button that opens the menu of a group.
pub fn group_actions(l: Language, name: &str) -> String {
    match l {
        Language::Es => format!("Acciones de {name}"),
        Language::En => format!("Actions for {name}"),
    }
}

/// The button that shows or hides the subgroups.
pub fn show_subgroups(l: Language, name: &str) -> String {
    match l {
        Language::Es => format!("Subgrupos de {name}"),
        Language::En => format!("Subgroups of {name}"),
    }
}

/// What a screen reader says of a group in the panel.
pub fn group_row_name(l: Language, name: &str, pending: usize) -> String {
    format!("{name}, {}", pending_count(l, pending).to_lowercase())
}

/// A subgroup with the group it is in.
pub fn group_path(parent: &str, name: &str) -> String {
    format!("{parent} › {name}")
}

/// What deleting a group does: what goes and where its tasks end up.
pub fn delete_group_question(l: Language, name: &str, subgroups: usize, tasks: usize) -> String {
    let gone = match (l, subgroups) {
        (Language::Es, 0) => format!("Se elimina {name}."),
        (Language::Es, 1) => format!("Se elimina {name} y su subgrupo."),
        (Language::Es, _) => format!("Se elimina {name} y sus {subgroups} subgrupos."),
        (Language::En, 0) => format!("{name} will be deleted."),
        (Language::En, 1) => format!("{name} and its subgroup will be deleted."),
        (Language::En, _) => format!("{name} and its {subgroups} subgroups will be deleted."),
    };
    match (l, tasks) {
        (_, 0) => gone,
        (Language::Es, 1) => format!("{gone} Su tarea pasa a Entrada."),
        (Language::Es, _) => format!("{gone} Sus {tasks} tareas pasan a Entrada."),
        (Language::En, 1) => format!("{gone} Its task moves to the Inbox."),
        (Language::En, _) => format!("{gone} Its {tasks} tasks move to the Inbox."),
    }
}

pub fn add_task_in(l: Language, group: &str) -> String {
    match l {
        Language::Es => format!("Agregar tarea en {group}"),
        Language::En => format!("Add task in {group}"),
    }
}

pub fn no_group_tasks_title(l: Language) -> &'static str {
    pick(l, "Sin tareas en este grupo", "No tasks in this group")
}

pub fn no_group_tasks_body(l: Language) -> &'static str {
    pick(
        l,
        "Escribe una arriba, o mueve aquí una desde su detalle.",
        "Write one above, or move one here from its detail.",
    )
}

pub fn group_label(l: Language) -> &'static str {
    pick(l, "Grupo", "Group")
}

pub fn move_to_group(l: Language) -> &'static str {
    pick(l, "Mover a un grupo", "Move to a group")
}

pub fn filter_groups(l: Language) -> &'static str {
    pick(l, "Filtrar grupos", "Filter groups")
}

pub fn move_hint(l: Language) -> &'static str {
    pick(
        l,
        "Enter mueve · Esc cancela · Ctrl+Mayús+M",
        "Enter moves · Esc cancels · Ctrl+Shift+M",
    )
}

/// What is announced of something moved by hand, with its place from one.
pub fn moved_to(l: Language, name: &str, place: usize, count: usize) -> String {
    match l {
        Language::Es => format!("{name}: posición {place} de {count}"),
        Language::En => format!("{name}: position {place} of {count}"),
    }
}
