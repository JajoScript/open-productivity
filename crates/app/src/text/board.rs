// SPDX-License-Identifier: GPL-3.0-or-later

//! The views of a list of tasks and the board that some of them are drawn on.

use open_productivity_core::{Column, Language, Quadrant, TaskView};

use super::{date_long, date_short, day_short, lower_first, month_name, pick, tasks_count};
use open_productivity_core::dates::Date;

/// What the selector of views is, for a screen reader.
pub fn view_selector(l: Language) -> &'static str {
    pick(l, "Vista de la lista", "View of the list")
}

pub fn view_name(l: Language, view: TaskView) -> &'static str {
    match view {
        TaskView::List => pick(l, "Lista", "List"),
        TaskView::Week => pick(l, "Semana", "Week"),
        TaskView::Kanban => "Kanban",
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
    if note.is_empty() {
        return format!("{name}, {}", tasks_count(l, count));
    }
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

/// The head of the column of a day: "mar 29".
pub fn week_day_name(l: Language, date: Date) -> String {
    day_short(l, date)
}

/// Beside it: "hoy", or the month on its first day.
pub fn week_day_note(l: Language, date: Date, today: Date) -> String {
    if date == today {
        pick(l, "hoy", "today").to_string()
    } else if date.day() == 1 {
        lower_first(month_name(l, date.month().unsigned_abs()))
    } else {
        String::new()
    }
}

/// What a screen reader calls the column of a day.
pub fn week_day_said(l: Language, date: Date) -> String {
    date_long(l, date)
}

/// What the column of the tasks with no date is called.
pub fn week_undated(l: Language) -> &'static str {
    pick(l, "Sin fecha", "No date")
}

/// The label over the column a task would be dropped in, for a day and for no date.
pub fn drop_on_day(l: Language, name: &str) -> String {
    match l {
        Language::Es => format!("Soltar aquí: {name}"),
        Language::En => format!("Drop here: {name}"),
    }
}

pub fn week_drop_undated(l: Language) -> String {
    drop_on_day(l, &lower_first(week_undated(l)))
}

/// What a screen reader calls the bar over the days.
pub fn week_bar(l: Language) -> &'static str {
    pick(l, "Días de la semana", "Days of the week")
}

pub fn week_previous(l: Language) -> &'static str {
    pick(l, "Días anteriores", "Previous days")
}

pub fn week_next(l: Language) -> &'static str {
    pick(l, "Días siguientes", "Next days")
}

pub fn week_today(l: Language) -> &'static str {
    pick(l, "Hoy", "Today")
}

/// The days that are in view: "mar 2026-12-29 a vie 2027-01-01".
pub fn week_range(l: Language, first: Date, last: Date) -> String {
    if first == last {
        return date_short(l, first);
    }
    match l {
        Language::Es => format!("{} a {}", date_short(l, first), date_short(l, last)),
        Language::En => format!("{} to {}", date_short(l, first), date_short(l, last)),
    }
}

/// What the bar says of the tasks on days out of view, short and whole (for a screen
/// reader). None if there are none.
pub fn week_outside(l: Language, before: usize, after: usize) -> Option<(String, String)> {
    let mut shown = Vec::new();
    let mut said = Vec::new();
    if before > 0 {
        shown.push(match l {
            Language::Es => format!("{before} antes"),
            Language::En => format!("{before} earlier"),
        });
        said.push(match l {
            Language::Es => format!("{} en días anteriores", tasks_count(l, before)),
            Language::En => format!("{} on earlier days", tasks_count(l, before)),
        });
    }
    if after > 0 {
        shown.push(match l {
            Language::Es => format!("{after} después"),
            Language::En => format!("{after} later"),
        });
        said.push(match l {
            Language::Es => format!("{} en días posteriores", tasks_count(l, after)),
            Language::En => format!("{} on later days", tasks_count(l, after)),
        });
    }
    (!shown.is_empty()).then(|| (shown.join(" · "), said.join(", ")))
}

pub fn progress_column(l: Language, column: Column) -> &'static str {
    match column {
        Column::Todo => pick(l, "Por hacer", "To do"),
        Column::Doing => doing(l),
        Column::Done => pick(l, "Hecho", "Done"),
    }
}

/// What Done reaches back to, in its heading.
pub fn done_days(l: Language) -> &'static str {
    pick(l, "Últimos 7 días", "Last 7 days")
}

/// The progress of a pending task that is under way, as a row and the detail say it.
pub fn doing(l: Language) -> &'static str {
    pick(l, "En curso", "In progress")
}

/// The field of the detail.
pub fn progress_label(l: Language) -> &'static str {
    pick(l, "Avance", "Progress")
}
