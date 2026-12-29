// SPDX-License-Identifier: GPL-3.0-or-later

//! What the widgets of Home say, and what a screen reader hears of their charts.

use jiff::ToSpan as _;
use open_productivity_core::Language;
use open_productivity_core::Weekday;
use open_productivity_core::dates::Date;

use super::{date_short, pick, weekday_short};

pub fn pending_title(l: Language) -> &'static str {
    pick(l, "Pendientes", "Pending")
}

pub fn pending_none(l: Language) -> &'static str {
    pick(
        l,
        "No tienes tareas pendientes.",
        "You have nothing pending.",
    )
}

pub fn pending_next_days(l: Language, count: usize) -> String {
    match l {
        Language::Es => format!("{count} en los próximos 7 días"),
        Language::En => format!("{count} in the next 7 days"),
    }
}

/// What is pending beyond the week, with no date, or behind. The words of each count are
/// joined with no-break spaces, so a long line breaks only between the counts.
pub fn pending_rest(l: Language, later: usize, undated: usize, overdue: usize) -> String {
    let (later, undated, overdue) = match l {
        Language::Es => (
            format!("{later} más adelante"),
            format!("{undated} sin fecha"),
            format!(
                "{overdue} {}",
                if overdue == 1 {
                    "atrasada"
                } else {
                    "atrasadas"
                }
            ),
        ),
        Language::En => (
            format!("{later} later"),
            format!("{undated} with no date"),
            format!("{overdue} overdue"),
        ),
    };
    [later, undated, overdue]
        .map(|part| part.replace(' ', "\u{a0}"))
        .join(" · ")
}

pub fn see_all(l: Language) -> &'static str {
    pick(l, "Ver todas", "See all")
}

pub fn see_overdue(l: Language) -> &'static str {
    pick(l, "Ver atrasadas", "See overdue")
}

pub fn overdue_title(l: Language) -> &'static str {
    pick(l, "Atrasadas", "Overdue")
}

pub fn overdue_none(l: Language) -> &'static str {
    pick(l, "Nada quedó atrás.", "Nothing is behind.")
}

/// The date of the oldest, in a sentence; `short` where there is little room beside the number.
pub fn overdue_oldest(l: Language, date: Date, short: bool) -> String {
    let date = date_short(l, date);
    match (l, short) {
        (Language::Es, false) => format!("La más antigua, del {date}"),
        (Language::En, false) => format!("The oldest, from {date}"),
        (Language::Es, true) => format!("Desde el {date}"),
        (Language::En, true) => format!("Since {date}"),
    }
}

pub fn overdue_since_yesterday(l: Language) -> &'static str {
    pick(l, "Desde ayer", "Since yesterday")
}

pub fn overdue_week(l: Language) -> &'static str {
    pick(l, "2 a 7 días", "2 to 7 days")
}

pub fn overdue_older(l: Language) -> &'static str {
    pick(l, "Más de 7 días", "Over 7 days")
}

/// The label of the column `offset` days after `today`: "hoy", then the day of the week.
pub fn column_name(l: Language, today: Date, offset: usize) -> String {
    if offset == 0 {
        return pick(l, "hoy", "today").to_string();
    }
    let day = i64::try_from(offset)
        .ok()
        .and_then(|days| today.checked_add(days.days()).ok());
    match day {
        Some(date) => weekday_short(
            l,
            Weekday::ALL[date.weekday().to_monday_zero_offset() as usize],
        )
        .to_string(),
        None => String::new(),
    }
}

/// The chart of the days in one phrase: "Próximos 7 días: hoy 2, mié 1, ...".
pub fn pending_chart_said(l: Language, today: Date, counts: &[usize; 7]) -> String {
    let days: Vec<String> = counts
        .iter()
        .enumerate()
        .map(|(i, n)| format!("{} {n}", column_name(l, today, i)))
        .collect();
    let lead = pick(l, "Próximos 7 días", "Next 7 days");
    format!("{lead}: {}.", days.join(", "))
}

/// The chart of the overdue ones by age in one phrase.
pub fn overdue_chart_said(l: Language, counts: [usize; 3]) -> String {
    let [yesterday, week, older] = counts;
    match l {
        Language::Es => format!(
            "Atrasadas por antigüedad: desde ayer {yesterday}, de 2 a 7 días {week}, más de 7 días {older}."
        ),
        Language::En => format!(
            "Overdue by age: since yesterday {yesterday}, 2 to 7 days {week}, over 7 days {older}."
        ),
    }
}
