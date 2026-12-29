// SPDX-License-Identifier: GPL-3.0-or-later

//! A task: its detail, its steps and its row.

use super::{lower_first, pick};
use open_productivity_core::Language;

pub fn task_detail(l: Language) -> &'static str {
    pick(l, "Detalle de la tarea", "Task detail")
}

pub fn close_detail(l: Language) -> &'static str {
    pick(l, "Cerrar el detalle", "Close the detail")
}

pub fn back_to(l: Language, title: &str) -> String {
    match l {
        Language::Es => format!("Volver a {title}"),
        Language::En => format!("Back to {title}"),
    }
}

/// The box of one task.
pub fn completed_box(l: Language) -> &'static str {
    pick(l, "Completada", "Completed")
}

pub fn title_label(l: Language) -> &'static str {
    pick(l, "Título", "Title")
}

pub fn note_label(l: Language) -> &'static str {
    pick(l, "Nota", "Note")
}

pub fn urgent(l: Language) -> &'static str {
    pick(l, "Urgente", "Urgent")
}

pub fn important(l: Language) -> &'static str {
    pick(l, "Importante", "Important")
}

pub fn delete_task(l: Language) -> &'static str {
    pick(l, "Eliminar tarea", "Delete task")
}

/// The question before deleting a task that has `steps` subtasks.
pub fn delete_question(l: Language, steps: usize) -> String {
    match (l, steps) {
        (Language::Es, 0) => "¿Eliminar la tarea?".into(),
        (Language::En, 0) => "Delete the task?".into(),
        (Language::Es, 1) => "¿Eliminar esta tarea y su subtarea?".into(),
        (Language::En, 1) => "Delete this task and its subtask?".into(),
        (Language::Es, n) => format!("¿Eliminar esta tarea y sus {n} subtareas?"),
        (Language::En, n) => format!("Delete this task and its {n} subtasks?"),
    }
}

pub fn subtasks(l: Language) -> &'static str {
    pick(l, "Subtareas", "Subtasks")
}

pub fn add_subtask(l: Language) -> &'static str {
    pick(l, "Agregar subtarea", "Add subtask")
}

/// "2 of 5": how many steps are done, or the place of one.
pub fn of_count(l: Language, part: usize, count: usize) -> String {
    match l {
        Language::Es => format!("{part} de {count}"),
        Language::En => format!("{part} of {count}"),
    }
}

/// What a row says of the steps of its task.
pub fn subtasks_done(l: Language, done: usize, count: usize) -> String {
    let steps = match (l, count) {
        (Language::Es, 1) => "subtarea",
        (Language::Es, _) => "subtareas",
        (Language::En, 1) => "subtask",
        (Language::En, _) => "subtasks",
    };
    format!("{} {steps}", of_count(l, done, count))
}

/// What a screen reader says of a step: its text, whether it is done and its place.
pub fn subtask_name(
    l: Language,
    title: &str,
    completed: bool,
    place: usize,
    count: usize,
) -> String {
    let state = if completed {
        pick(l, "completada", "completed")
    } else {
        pick(l, "pendiente", "not completed")
    };
    format!("{title}, {state}, {}", of_count(l, place, count))
}

pub fn delete_subtask(l: Language, title: &str) -> String {
    format!("{} {title}", pick(l, "Eliminar subtarea", "Delete subtask"))
}

pub fn subtask_label(l: Language) -> &'static str {
    pick(l, "Texto de la subtarea", "Subtask text")
}

pub fn delete(l: Language) -> &'static str {
    pick(l, "Eliminar", "Delete")
}

/// The name of the box in the row of a task.
pub fn complete_task(l: Language, title: &str) -> String {
    format!("{} {title}", pick(l, "Completar", "Complete"))
}

/// What a screen reader says for the row of a task: its title and, after it, when it is due,
/// whether that is past, and its marks.
pub fn task_row_name(
    l: Language,
    title: &str,
    group: Option<&str>,
    due: Option<(&str, bool)>,
    // Done and in all; `None` with no steps.
    steps: Option<(usize, usize)>,
    // Whether it is urgent, and whether it is important.
    (urgent_mark, important_mark): (bool, bool),
    // What the task repeats, as `repeat_summary` says it.
    repeats: Option<&str>,
) -> String {
    let mut name = title.to_string();
    if let Some(group) = group {
        name = format!("{name}, {group}");
    }
    if let Some((said, past)) = due {
        name = format!("{name}, {said}");
        if past {
            name = format!("{name}, {}", pick(l, "atrasada", "overdue"));
        }
    }
    if let Some((done, count)) = steps {
        name = format!("{name}, {}", subtasks_done(l, done, count));
    }
    if let Some(summary) = repeats {
        name = format!("{name}, {}", lower_first(summary));
    }
    for (shown, mark) in [(urgent_mark, urgent(l)), (important_mark, important(l))] {
        if shown {
            name = format!("{name}, {}", mark.to_lowercase());
        }
    }
    name
}

pub fn tasks_unknown(l: Language) -> &'static str {
    pick(
        l,
        "No se pudieron leer las tareas",
        "Could not read the tasks",
    )
}

pub fn no_tasks_title(l: Language) -> &'static str {
    pick(l, "Todavía no hay tareas", "No tasks yet")
}

pub fn no_tasks_body(l: Language) -> &'static str {
    pick(
        l,
        "Escribe arriba lo que tengas en la cabeza y pulsa Enter. Después lo ordenas.",
        "Write above whatever is on your mind and press Enter. You can sort it out later.",
    )
}
