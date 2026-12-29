// SPDX-License-Identifier: GPL-3.0-or-later

//! The views of a list of tasks and the board that some of them are drawn on.

use open_productivity_core::{Language, Quadrant, TaskView};

use super::{lower_first, pick, tasks_count};

/// What the selector of views is, for a screen reader.
pub fn view_selector(l: Language) -> &'static str {
    pick(l, "Vista de la lista", "View of the list")
}

pub fn view_name(l: Language, view: TaskView) -> &'static str {
    match view {
        TaskView::List => pick(l, "Lista", "List"),
        TaskView::Eisenhower => "Eisenhower",
    }
}

/// The button of the menu of views, as a screen reader says it.
pub fn view_button(l: Language, view: TaskView) -> String {
    format!("{}: {}", view_selector(l), view_name(l, view))
}

pub fn quadrant_name(l: Language, quadrant: Quadrant) -> &'static str {
    match quadrant {
        Quadrant::Do => pick(l, "Hacer", "Do"),
        Quadrant::Plan => pick(l, "Planificar", "Plan"),
        Quadrant::Delegate => pick(l, "Delegar", "Delegate"),
        Quadrant::Later => pick(l, "Más adelante", "Later"),
    }
}

/// What a quadrant means.
pub fn quadrant_note(l: Language, quadrant: Quadrant) -> &'static str {
    match quadrant {
        Quadrant::Do => pick(l, "Urgente e importante", "Urgent and important"),
        Quadrant::Plan => pick(l, "Importante, no urgente", "Important, not urgent"),
        Quadrant::Delegate => pick(l, "Urgente, no importante", "Urgent, not important"),
        Quadrant::Later => pick(
            l,
            "Ni urgente ni importante",
            "Neither urgent nor important",
        ),
    }
}

/// The label over the zone a task would be dropped in.
pub fn drop_here(l: Language, note: &str) -> String {
    let note = lower_first(note);
    match l {
        Language::Es => format!("Soltar aquí: {note}"),
        Language::En => format!("Drop here: {note}"),
    }
}

pub fn zone_empty(l: Language) -> &'static str {
    pick(l, "Sin tareas", "No tasks")
}

/// What a screen reader says of a zone of the board.
pub fn zone_name(l: Language, name: &str, note: &str, count: usize) -> String {
    format!("{name}, {}, {}", lower_first(note), tasks_count(l, count))
}

/// The board as a whole, for a screen reader.
pub fn board_name(l: Language, list: &str, view: TaskView) -> String {
    format!("{list}, {}", view_name(l, view))
}

/// What a screen reader adds to the view that is chosen in the menu.
pub fn view_selected(l: Language) -> &'static str {
    pick(l, "elegida", "chosen")
}
