// SPDX-License-Identifier: GPL-3.0-or-later

//! The lists of tasks, what they say when they are empty and how many are pending.

use super::{date_long, pick};
use crate::state::TaskList;
use open_productivity_core::Language;
use open_productivity_core::dates::Date;

pub fn nav_tasks(l: Language) -> &'static str {
    pick(l, "Tareas", "Tasks")
}

/// The button that opens the panel of the tasks where it does not fit beside them.
pub fn lists_button(l: Language) -> &'static str {
    pick(l, "Listas", "Lists")
}

pub fn close_lists(l: Language) -> &'static str {
    pick(l, "Cerrar listas", "Close lists")
}

pub fn lists_and_groups(l: Language) -> &'static str {
    pick(l, "Listas y grupos de Tareas", "Lists and groups of Tasks")
}

pub fn list_title(l: Language, list: TaskList) -> &'static str {
    match list {
        TaskList::Today => pick(l, "Hoy", "Today"),
        TaskList::Inbox => pick(l, "Entrada", "Inbox"),
        TaskList::Scheduled => pick(l, "Programadas", "Scheduled"),
        TaskList::All => pick(l, "Todas", "All"),
        TaskList::Group(_) => pick(l, "Grupo", "Group"),
    }
}

/// The sentence under the title of a list. Today says its date.
pub fn list_note(l: Language, list: TaskList, today: Date) -> String {
    match list {
        TaskList::Today => date_long(l, today),
        TaskList::Inbox => pick(
            l,
            "Lo que anotas para ordenarlo después.",
            "What you write down to sort out later.",
        )
        .into(),
        TaskList::Scheduled => pick(
            l,
            "Lo que tiene fecha, día por día.",
            "What has a date, day by day.",
        )
        .into(),
        TaskList::All => pick(
            l,
            "Todo lo pendiente, en un solo lugar.",
            "Everything pending, in one place.",
        )
        .into(),
        TaskList::Group(_) => String::new(),
    }
}

/// What a screen reader says of a list in the sidebar.
pub fn list_name(l: Language, list: TaskList, pending: Option<usize>) -> String {
    let title = list_title(l, list);
    match pending {
        Some(count) => format!("{title}, {}", pending_count(l, count).to_lowercase()),
        None => title.into(),
    }
}

/// The count of a list and its shortcut, if it has one, as the header says them.
pub fn pending_with_shortcut(l: Language, count: usize, list: TaskList) -> String {
    let count = pending_count(l, count);
    match TaskList::ALL.iter().position(|&fixed| fixed == list) {
        Some(at) => format!("{count} · Ctrl+{}", at + 1),
        None => count,
    }
}

pub fn add_task_today(l: Language) -> &'static str {
    pick(l, "Agregar tarea para hoy", "Add task for today")
}

pub fn overdue(l: Language) -> &'static str {
    pick(l, "Atrasadas", "Overdue")
}

/// What a screen reader says for the button that opens and closes the overdue tasks.
pub fn overdue_toggle(l: Language, count: usize) -> String {
    format!("{} ({count})", overdue(l))
}

pub fn tasks_count(l: Language, count: usize) -> String {
    match (l, count) {
        (Language::Es, 1) => "1 tarea".into(),
        (Language::En, 1) => "1 task".into(),
        (Language::Es, _) => format!("{count} tareas"),
        (Language::En, _) => format!("{count} tasks"),
    }
}

pub fn overdue_tasks(l: Language) -> &'static str {
    pick(l, "Tareas atrasadas", "Overdue tasks")
}

/// The name of the list of the tasks of one day of Scheduled.
pub fn tasks_of(l: Language, day: &str) -> String {
    match l {
        Language::Es => format!("Tareas: {day}"),
        Language::En => format!("Tasks: {day}"),
    }
}

pub fn reschedule(l: Language) -> &'static str {
    pick(l, "Reprogramar", "Reschedule")
}

pub fn choose_other_date(l: Language) -> &'static str {
    pick(l, "Elegir fecha…", "Choose date…")
}

pub fn nothing_today_title(l: Language) -> &'static str {
    pick(l, "Nada para hoy", "Nothing for today")
}

pub fn nothing_today_body(l: Language) -> &'static str {
    pick(
        l,
        "Escribe arriba lo que quieras hacer hoy y pulsa Enter.",
        "Write above what you want to do today and press Enter.",
    )
}

pub fn nothing_scheduled_title(l: Language) -> &'static str {
    pick(l, "Nada programado", "Nothing scheduled")
}

pub fn nothing_scheduled_body(l: Language) -> &'static str {
    pick(
        l,
        "Abre una tarea y ponle una fecha en su detalle: aparecerá aquí, en su día.",
        "Open a task and give it a date in its detail: it will show up here, on its day.",
    )
}

pub fn pending_count(l: Language, count: usize) -> String {
    match (l, count) {
        (Language::Es, 0) => "Sin pendientes".into(),
        (Language::En, 0) => "Nothing pending".into(),
        (Language::Es, 1) => "1 pendiente".into(),
        (Language::Es, _) => format!("{count} pendientes"),
        (Language::En, _) => format!("{count} pending"),
    }
}

pub fn add_task(l: Language) -> &'static str {
    pick(l, "Agregar tarea", "Add task")
}

pub fn add_task_hint(l: Language) -> &'static str {
    pick(l, "Enter para agregar", "Enter to add")
}

pub fn pending_tasks(l: Language) -> &'static str {
    pick(l, "Tareas pendientes", "Pending tasks")
}

pub fn completed_tasks(l: Language) -> &'static str {
    pick(l, "Tareas completadas", "Completed tasks")
}

pub fn completed(l: Language) -> &'static str {
    pick(l, "Completadas", "Completed")
}

/// What a screen reader says for the button that opens and closes the completed tasks.
pub fn completed_toggle(l: Language, count: usize) -> String {
    format!("{} ({count})", completed(l))
}
