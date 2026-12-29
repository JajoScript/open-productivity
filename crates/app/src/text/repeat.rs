// SPDX-License-Identifier: GPL-3.0-or-later

//! How a task repeats.

use super::{date_short, pick, weekday_short};
use open_productivity_core::dates::Date;
use open_productivity_core::recurrence;
use open_productivity_core::{Every, Language, Recurrence, Weekday};

/// What a rule counts in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Day,
    Week,
    Month,
    Year,
}

impl Unit {
    pub const ALL: [Unit; 4] = [Unit::Day, Unit::Week, Unit::Month, Unit::Year];

    pub fn of(every: &Every) -> Unit {
        match every {
            Every::Days => Unit::Day,
            Every::Weeks(_) => Unit::Week,
            Every::Months { .. } => Unit::Month,
            Every::Years { .. } => Unit::Year,
        }
    }
}

/// "día" or "días": the unit, in the plural unless `n` is 1.
pub fn repeat_unit(l: Language, unit: Unit, n: u16) -> &'static str {
    let one = n == 1;
    match (unit, one) {
        (Unit::Day, true) => pick(l, "día", "day"),
        (Unit::Day, false) => pick(l, "días", "days"),
        (Unit::Week, true) => pick(l, "semana", "week"),
        (Unit::Week, false) => pick(l, "semanas", "weeks"),
        (Unit::Month, true) => pick(l, "mes", "month"),
        (Unit::Month, false) => pick(l, "meses", "months"),
        (Unit::Year, true) => pick(l, "año", "year"),
        (Unit::Year, false) => pick(l, "años", "years"),
    }
}

pub fn repeat_label(l: Language) -> &'static str {
    pick(l, "Repetir", "Repeat")
}

pub fn no_repeat(l: Language) -> &'static str {
    pick(l, "No se repite", "Does not repeat")
}

pub fn repeat_every_day(l: Language) -> &'static str {
    pick(l, "Cada día", "Every day")
}

pub fn repeat_every_week(l: Language) -> &'static str {
    pick(l, "Cada semana", "Every week")
}

pub fn repeat_every_month(l: Language) -> &'static str {
    pick(l, "Cada mes", "Every month")
}

pub fn repeat_every_year(l: Language) -> &'static str {
    pick(l, "Cada año", "Every year")
}

pub fn repeat_customize(l: Language) -> &'static str {
    pick(l, "Personalizar…", "Customize…")
}

pub fn repeat_marked(l: Language) -> &'static str {
    pick(l, "elegida", "selected")
}

pub fn repeat_every(l: Language) -> &'static str {
    pick(l, "Cada", "Every")
}

pub fn repeat_days(l: Language) -> &'static str {
    pick(l, "Días", "Days")
}

pub fn repeat_count_from(l: Language) -> &'static str {
    pick(l, "Contar desde", "Count from")
}

pub fn repeat_from_due(l: Language) -> &'static str {
    pick(l, "La fecha prevista", "The due date")
}

pub fn repeat_from_done(l: Language) -> &'static str {
    pick(l, "El día en que se completa", "The day it is completed")
}

pub fn repeat_unit_label(l: Language) -> &'static str {
    pick(l, "Unidad", "Unit")
}

pub fn repeat_menu(l: Language) -> &'static str {
    pick(l, "Opciones para repetir", "Repeat options")
}

/// The day a monthly rule falls on, as the menu says it: "el 28", "the 28th".
pub fn repeat_month_day(l: Language, day: u8) -> String {
    match l {
        Language::Es => format!("el {day}"),
        Language::En => format!("the {}", ordinal(day)),
    }
}

/// The day of a yearly rule, short: "28 dic", "Dec 28".
pub fn repeat_year_day(l: Language, month: u8, day: u8) -> String {
    let name = month_short(l, month);
    match l {
        Language::Es => format!("{day} {name}"),
        Language::En => format!("{name} {day}"),
    }
}

pub fn month_short(l: Language, month: u8) -> &'static str {
    const ES: [&str; 12] = [
        "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
    ];
    const EN: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let index = usize::from(month.clamp(1, 12)) - 1;
    pick(l, ES[index], EN[index])
}

pub(super) fn ordinal(n: u8) -> String {
    let end = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{end}")
}

/// "lun, mié y vie": the days in the order given.
fn day_list(l: Language, days: &[Weekday]) -> String {
    let names: Vec<&str> = days.iter().map(|day| weekday_short(l, *day)).collect();
    let and = pick(l, "y", "and");
    match names.as_slice() {
        [] => String::new(),
        [one] => (*one).to_string(),
        [rest @ .., last] => format!("{} {and} {last}", rest.join(", ")),
    }
}

/// What a rule says in the field and to a screen reader: "Cada semana: lun y jue". The days of
/// the week go in the order of the week of the workspace, which starts on `first`.
pub fn repeat_summary(l: Language, rule: &Recurrence, first: Weekday) -> String {
    let n = rule.interval;
    let unit = Unit::of(&rule.every);
    let name = repeat_unit(l, unit, n);
    if rule.from == recurrence::From::Done {
        return match l {
            Language::Es if n == 1 => format!("Cada {name}, desde que se completa"),
            Language::Es => format!("Cada {n} {name}, desde que se completa"),
            Language::En => format!("{n} {name} after it is completed"),
        };
    }
    let head = match (l, n) {
        (Language::Es, 1) => format!("Cada {name}"),
        (Language::Es, _) => format!("Cada {n} {name}"),
        (Language::En, 1) => format!("Every {name}"),
        (Language::En, _) => format!("Every {n} {name}"),
    };
    match &rule.every {
        Every::Days => head,
        Every::Weeks(days) => format!("{head}: {}", day_list(l, &in_week_order(days, first))),
        Every::Months { day } => match l {
            Language::Es => format!("{head}, {}", repeat_month_day(l, *day)),
            Language::En => format!("{head} on {}", repeat_month_day(l, *day)),
        },
        Every::Years { month, day } => match l {
            Language::Es => format!("{head}, el {}", repeat_year_day(l, *month, *day)),
            Language::En => format!("{head} on {}", repeat_year_day(l, *month, *day)),
        },
    }
}

/// The days sorted as a week that starts on `first`.
pub fn in_week_order(days: &[Weekday], first: Weekday) -> Vec<Weekday> {
    first
        .week_from()
        .into_iter()
        .filter(|day| days.contains(day))
        .collect()
}

/// The line under the options of a rule that says when the next one comes.
pub fn repeat_next(l: Language, from_done: bool, next: Date) -> String {
    let when = date_short(l, next);
    match (l, from_done) {
        (Language::Es, false) => format!("La siguiente será el {when}."),
        (Language::En, false) => format!("The next one will be {when}."),
        (Language::Es, true) => format!("Si la completas hoy, la siguiente será el {when}."),
        (Language::En, true) => format!("If you complete it today, the next one will be {when}."),
    }
}

pub fn repeat_stops(l: Language) -> &'static str {
    pick(l, "Dejará de repetirse.", "It will stop repeating.")
}
