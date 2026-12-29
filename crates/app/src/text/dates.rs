// SPDX-License-Identifier: GPL-3.0-or-later

//! Names of days and months, dates, times and the calendar.

use super::{pick, today};
use crate::state::clock::Stamp;
use open_productivity_core::dates::{Date, Time};
use open_productivity_core::{Language, Weekday};

pub fn weekday_name(l: Language, day: Weekday) -> &'static str {
    match day {
        Weekday::Monday => pick(l, "Lunes", "Monday"),
        Weekday::Tuesday => pick(l, "Martes", "Tuesday"),
        Weekday::Wednesday => pick(l, "Miércoles", "Wednesday"),
        Weekday::Thursday => pick(l, "Jueves", "Thursday"),
        Weekday::Friday => pick(l, "Viernes", "Friday"),
        Weekday::Saturday => pick(l, "Sábado", "Saturday"),
        Weekday::Sunday => pick(l, "Domingo", "Sunday"),
    }
}

/// `month` is 1 to 12. Lowercase, as it is written inside a sentence.
pub fn month_name(l: Language, month: u8) -> &'static str {
    const ES: [&str; 12] = [
        "enero",
        "febrero",
        "marzo",
        "abril",
        "mayo",
        "junio",
        "julio",
        "agosto",
        "septiembre",
        "octubre",
        "noviembre",
        "diciembre",
    ];
    const EN: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let index = usize::from(month.clamp(1, 12)) - 1;
    pick(l, ES[index], EN[index])
}

pub fn weekday_short(l: Language, day: Weekday) -> &'static str {
    match day {
        Weekday::Monday => pick(l, "lun", "Mon"),
        Weekday::Tuesday => pick(l, "mar", "Tue"),
        Weekday::Wednesday => pick(l, "mié", "Wed"),
        Weekday::Thursday => pick(l, "jue", "Thu"),
        Weekday::Friday => pick(l, "vie", "Fri"),
        Weekday::Saturday => pick(l, "sáb", "Sat"),
        Weekday::Sunday => pick(l, "dom", "Sun"),
    }
}

fn weekday_of(date: Date) -> Weekday {
    Weekday::ALL[date.weekday().to_monday_zero_offset() as usize]
}

/// "mar 29": the day of the week and of the month, for the head of a column.
pub fn day_short(l: Language, date: Date) -> String {
    format!("{} {}", weekday_short(l, weekday_of(date)), date.day())
}

/// The day of the week and the date: "viernes 2027-01-01". Numbers are always `YYYY-MM-DD`.
pub fn date_long(l: Language, date: Date) -> String {
    let day = weekday_name(l, weekday_of(date));
    match l {
        Language::Es => format!("{} {date}", day.to_lowercase()),
        Language::En => format!("{day} {date}"),
    }
}

/// 24 hours in Spanish, 12 in English.
pub fn time_of_day(l: Language, time: Time) -> String {
    let (hour, minute) = (time.hour(), time.minute());
    match l {
        Language::Es => format!("{hour:02}:{minute:02}"),
        Language::En => {
            let half = if hour < 12 { "AM" } else { "PM" };
            let hour = (hour + 11) % 12 + 1;
            format!("{hour}:{minute:02} {half}")
        }
    }
}

/// When a task is due, as a row of a list says it: "hoy", "mañana" or "vie 2027-01-01",
/// with the time after it if there is one.
pub fn due_short(l: Language, date: Date, time: Option<Time>, today: Date) -> String {
    let day = if date == today {
        self::today(l).to_string()
    } else if today.tomorrow().is_ok_and(|next| next == date) {
        tomorrow(l).to_lowercase()
    } else {
        date_short(l, date)
    };
    match time {
        Some(time) => format!("{day} · {}", time_of_day(l, time)),
        None => day,
    }
}

/// "sáb 2026-12-26": the date with its weekday, short.
pub fn date_short(l: Language, date: Date) -> String {
    format!("{} {date}", weekday_short(l, weekday_of(date)))
}

pub fn date_label(l: Language) -> &'static str {
    pick(l, "Fecha", "Date")
}

pub fn time_label(l: Language) -> &'static str {
    pick(l, "Hora", "Time")
}

pub fn no_date(l: Language) -> &'static str {
    pick(l, "Sin fecha", "No date")
}

pub fn no_time(l: Language) -> &'static str {
    pick(l, "Sin hora", "No time")
}

pub fn date_not_understood(l: Language) -> &'static str {
    pick(l, "No se entiende la fecha", "Date not understood")
}

pub fn time_not_understood(l: Language) -> &'static str {
    pick(l, "No se entiende la hora", "Time not understood")
}

/// The shortcuts of the calendar.
pub fn today_shortcut(l: Language) -> &'static str {
    pick(l, "Hoy", "Today")
}

pub fn tomorrow(l: Language) -> &'static str {
    pick(l, "Mañana", "Tomorrow")
}

pub fn open_calendar(l: Language) -> &'static str {
    pick(l, "Abrir el calendario", "Open the calendar")
}

pub fn choose_date(l: Language) -> &'static str {
    pick(l, "Elegir fecha", "Choose date")
}

pub fn previous_month(l: Language) -> &'static str {
    pick(l, "Mes anterior", "Previous month")
}

pub fn next_month(l: Language) -> &'static str {
    pick(l, "Mes siguiente", "Next month")
}

pub fn month_title(l: Language, date: Date) -> String {
    format!(
        "{} {}",
        month_name(l, date.month().unsigned_abs()),
        date.year()
    )
}

/// What a screen reader says for a day of the calendar.
pub fn calendar_day(l: Language, date: Date, today: bool, chosen: bool) -> String {
    let mut said = date_long(l, date);
    if today {
        said.push_str(", ");
        said.push_str(self::today(l));
    }
    if chosen {
        said.push_str(pick(l, ", elegido", ", chosen"));
    }
    said
}

/// A moment of the past, or a plain word if there is no date.
pub fn stamp(l: Language, when: Option<Stamp>) -> String {
    when.map_or_else(
        || pick(l, "una fecha desconocida", "an unknown date").into(),
        |stamp| stamp.text(l),
    )
}
