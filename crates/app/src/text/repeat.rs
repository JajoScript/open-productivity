// SPDX-License-Identifier: GPL-3.0-or-later

//! How a task repeats.

use super::{date_short, month_name, pick, weekday_name, weekday_short};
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

/// The options of the menu, each whole: "Cada semana, el martes", "Every week, on Tuesday".
pub fn repeat_option_week(l: Language, day: Weekday) -> String {
    let name = weekday_name(l, day).to_lowercase();
    match l {
        Language::Es => format!("Cada semana, el {name}"),
        Language::En => format!("Every week, on {}", weekday_name(l, day)),
    }
}

pub fn repeat_option_month(l: Language, day: u8) -> String {
    match l {
        Language::Es => format!("Cada mes, el día {day}"),
        Language::En => format!("Every month, on the {}", ordinal(day)),
    }
}

pub fn repeat_option_year(l: Language, month: u8, day: u8) -> String {
    match l {
        Language::Es => format!("Cada año, el {day} de {}", month_name(l, month)),
        Language::En => format!("Every year, on {} {day}", month_name(l, month)),
    }
}

pub fn repeat_other(l: Language) -> &'static str {
    pick(l, "Otra frecuencia…", "Other frequency…")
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

pub fn repeat_less(l: Language) -> &'static str {
    pick(l, "Disminuir", "Decrease")
}

pub fn repeat_more(l: Language) -> &'static str {
    pick(l, "Aumentar", "Increase")
}

/// The question over the two ways of counting.
pub fn repeat_when_done(l: Language) -> &'static str {
    pick(
        l,
        "Si la completas antes o después",
        "If you complete it early or late",
    )
}

pub fn repeat_keep_dates(l: Language) -> &'static str {
    pick(l, "Mantener las fechas", "Keep the dates")
}

pub fn repeat_count_from_done(l: Language) -> &'static str {
    pick(
        l,
        "Contar desde que la completo",
        "Count from when I complete it",
    )
}

pub fn repeat_upcoming(l: Language) -> &'static str {
    pick(l, "Próximas fechas", "Upcoming dates")
}

pub fn repeat_if_today(l: Language) -> &'static str {
    pick(
        l,
        "Si la completas hoy, la siguiente será",
        "If you complete it today, the next one will be",
    )
}

/// Why a date is not the day of the rule: "porque febrero no tiene 29".
pub fn repeat_adjusted(l: Language, month: u8, wanted: u8) -> String {
    match l {
        Language::Es => format!("porque {} no tiene {wanted}", month_name(l, month)),
        Language::En => format!(
            "because {} has no {}",
            month_name(l, month),
            ordinal(wanted)
        ),
    }
}

/// What "Keep the dates" does with this rule, on the dates the rule says.
pub fn repeat_keep_explained(
    l: Language,
    rule: &Recurrence,
    first: Weekday,
    due: Option<Date>,
) -> String {
    match (&rule.every, l) {
        (Every::Days, Language::Es) => match due {
            Some(due) => format!("La siguiente se cuenta desde el {}.", date_short(l, due)),
            None => "La siguiente se cuenta desde la fecha prevista.".into(),
        },
        (Every::Days, Language::En) => match due {
            Some(due) => format!("The next one is counted from {}.", date_short(l, due)),
            None => "The next one is counted from the due date.".into(),
        },
        (Every::Weeks(days), _) => {
            let days = in_week_order(days, first);
            let names: Vec<String> = days
                .iter()
                .map(|day| match l {
                    Language::Es => weekday_name(l, *day).to_lowercase(),
                    Language::En => weekday_name(l, *day).to_string(),
                })
                .collect();
            let or = pick(l, "o", "or");
            let list = match names.as_slice() {
                [] => String::new(),
                [one] => one.clone(),
                [rest @ .., last] => format!("{} {or} {last}", rest.join(", ")),
            };
            match l {
                Language::Es => format!("La siguiente sigue siendo {list}."),
                Language::En => format!("The next one is still {list}."),
            }
        }
        (Every::Months { day }, Language::Es) => format!("La siguiente sigue siendo el día {day}."),
        (Every::Months { day }, Language::En) => {
            format!("The next one is still the {}.", ordinal(*day))
        }
        (Every::Years { month, day }, Language::Es) => format!(
            "La siguiente sigue siendo el {day} de {}.",
            month_name(l, *month)
        ),
        (Every::Years { month, day }, Language::En) => {
            format!("The next one is still {} {day}.", month_name(l, *month))
        }
    }
}

/// What "Count from when I complete it" does: "un mes después de ese día".
pub fn repeat_done_explained(l: Language, rule: &Recurrence) -> String {
    let n = rule.interval;
    let unit = Unit::of(&rule.every);
    let name = repeat_unit(l, unit, n);
    let how_many = match (l, n, unit) {
        (Language::Es, 1, Unit::Week) => "una".to_string(),
        (Language::Es, 1, _) => "un".to_string(),
        (Language::En, 1, _) => "a".to_string(),
        _ => n.to_string(),
    };
    match l {
        Language::Es => format!("La siguiente será {how_many} {name} después de ese día."),
        Language::En => format!("The next one will be {how_many} {name} after that day."),
    }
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

pub fn repeat_stops(l: Language) -> &'static str {
    pick(l, "Dejará de repetirse.", "It will stop repeating.")
}
