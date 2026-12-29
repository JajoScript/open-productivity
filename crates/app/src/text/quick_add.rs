// SPDX-License-Identifier: GPL-3.0-or-later

//! The box to write a task in one line.

use super::{date_short, pick, today, tomorrow};
use open_productivity_core::Language;
use open_productivity_core::dates::Date;

pub fn new_task(l: Language) -> &'static str {
    pick(l, "Nueva tarea", "New task")
}

pub const NEW_TASK_SHORTCUT: &str = "Ctrl+N";

pub fn quick_field_label(l: Language) -> &'static str {
    pick(l, "Escribe la tarea", "Write the task")
}

pub fn quick_placeholder(l: Language) -> &'static str {
    pick(
        l,
        "Comprar pan mañana 18:00 #cocina",
        "Buy bread tomorrow 6pm #kitchen",
    )
}

pub fn quick_help(l: Language) -> &'static str {
    pick(
        l,
        "Al final puedes poner la fecha, la hora, cada cuánto se repite y el grupo con #.",
        "At the end you can put the date, the time, how often it repeats and the group with #.",
    )
}

pub fn quick_preview(l: Language) -> &'static str {
    pick(l, "Se creará así", "Creates as")
}

pub fn quick_title_missing(l: Language) -> &'static str {
    pick(
        l,
        "Falta el título: escríbelo antes de la fecha, la hora o el grupo.",
        "The title is missing: write it before the date, the time or the group.",
    )
}

pub fn quick_hint(l: Language) -> &'static str {
    pick(
        l,
        "Mayús+Enter: crear y escribir otra",
        "Shift+Enter: create and write another",
    )
}

pub fn quick_create(l: Language) -> &'static str {
    pick(l, "Crear tarea", "Create task")
}

pub fn quick_create_key(_: Language) -> &'static str {
    "Enter"
}

pub fn quick_close(l: Language) -> &'static str {
    pick(l, "Cerrar", "Close")
}

/// What each part of the line is called, to take it off.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Datum {
    Repeat,
    Date,
    Time,
    Group,
}

/// "Quitar fecha: mañana, mié 2026-12-30": the name of the button that takes a part off.
pub fn quick_remove(l: Language, datum: Datum, shown: &str) -> String {
    let what = match (l, datum) {
        (Language::Es, Datum::Repeat) => "repetición",
        (Language::Es, Datum::Date) => "fecha",
        (Language::Es, Datum::Time) => "hora",
        (Language::Es, Datum::Group) => "grupo",
        (Language::En, Datum::Repeat) => "repeat",
        (Language::En, Datum::Date) => "date",
        (Language::En, Datum::Time) => "time",
        (Language::En, Datum::Group) => "group",
    };
    match l {
        Language::Es => format!("Quitar {what}: {shown}"),
        Language::En => format!("Remove {what}: {shown}"),
    }
}

/// A date as the preview says it: "mañana, mié 2026-12-30".
pub fn quick_date(l: Language, date: Date, today: Date) -> String {
    if date == today {
        format!("{}, {}", self::today(l), date_short(l, date))
    } else if today.tomorrow().is_ok_and(|next| next == date) {
        format!("{}, {}", tomorrow(l).to_lowercase(), date_short(l, date))
    } else {
        date_short(l, date)
    }
}

/// The line of a repetition that was written with no date.
pub fn quick_starts(l: Language, date: Date) -> String {
    match l {
        Language::Es => format!("Empieza el {}", date_short(l, date)),
        Language::En => format!("Starts on {}", date_short(l, date)),
    }
}

pub fn quick_groups(l: Language) -> &'static str {
    pick(l, "Grupos", "Groups")
}

/// The subgroup's group, at the right of its name in the list.
pub fn quick_in_group(l: Language, group: &str) -> String {
    match l {
        Language::Es => format!("en {group}"),
        Language::En => format!("in {group}"),
    }
}

pub fn quick_group_hint(l: Language) -> &'static str {
    pick(
        l,
        "↑↓ para elegir, Enter para poner",
        "↑↓ to choose, Enter to insert",
    )
}
