// SPDX-License-Identifier: GPL-3.0-or-later

//! Dates and times as the person types them.

use jiff::ToSpan as _;

pub use jiff::civil::{Date, Time};

use crate::preferences::Language;

/// Monday first, without accents.
const SPANISH_DAYS: [[&str; 2]; 7] = [
    ["lunes", "lun"],
    ["martes", "mar"],
    ["miercoles", "mie"],
    ["jueves", "jue"],
    ["viernes", "vie"],
    ["sabado", "sab"],
    ["domingo", "dom"],
];

const ENGLISH_DAYS: [[&str; 2]; 7] = [
    ["monday", "mon"],
    ["tuesday", "tue"],
    ["wednesday", "wed"],
    ["thursday", "thu"],
    ["friday", "fri"],
    ["saturday", "sat"],
    ["sunday", "sun"],
];

/// Reads what the person typed. `today` comes from the caller.
/// Numbers only as `YYYY-MM-DD`, in both languages. Weekday names give the next one, today
/// included.
pub fn parse_date(text: &str, today: Date, language: Language) -> Option<Date> {
    let text = fold(text);
    let (days, in_days) = match language {
        Language::Es => (
            &SPANISH_DAYS,
            match text.as_str() {
                "hoy" => Some(0),
                "manana" => Some(1),
                "pasado manana" => Some(2),
                _ => None,
            },
        ),
        Language::En => (
            &ENGLISH_DAYS,
            match text.as_str() {
                "today" => Some(0),
                "tomorrow" => Some(1),
                _ => None,
            },
        ),
    };
    let in_days = in_days.or_else(|| {
        let day = day_offset(days, &text)?;
        let today = today.weekday().to_monday_zero_offset() as usize;
        Some((day + 7 - today) % 7)
    });
    match in_days {
        Some(n) => today.checked_add((n as i64).days()).ok(),
        None => numeric_date(&text),
    }
}

fn day_offset(days: &[[&str; 2]; 7], folded: &str) -> Option<usize> {
    days.iter().position(|names| names.contains(&folded))
}

fn day_names(language: Language) -> &'static [[&'static str; 2]; 7] {
    match language {
        Language::Es => &SPANISH_DAYS,
        Language::En => &ENGLISH_DAYS,
    }
}

/// The day of the week a full name stands for, Monday as 0: neither the abbreviations nor
/// the other words `parse_date` accepts.
pub(crate) fn weekday_offset(text: &str, language: Language) -> Option<usize> {
    let text = fold(text);
    day_names(language)
        .iter()
        .position(|names| names[0] == text)
}

/// Whether `text` is the abbreviation of a day of the week ("lun", "sun").
pub(crate) fn is_weekday_abbreviation(text: &str, language: Language) -> bool {
    let text = fold(text);
    day_names(language).iter().any(|names| names[1] == text)
}

/// "9", "9:30", "930", "21:30"; in English also "9pm", "9:30 am".
pub fn parse_time(text: &str, language: Language) -> Option<Time> {
    let text = fold(text);
    let (clock, afternoon) = match language {
        Language::En => {
            if let Some(clock) = text.strip_suffix("am") {
                (clock.trim_end(), Some(false))
            } else if let Some(clock) = text.strip_suffix("pm") {
                (clock.trim_end(), Some(true))
            } else {
                (text.as_str(), None)
            }
        }
        Language::Es => (text.as_str(), None),
    };
    let (hour, minute) = match clock.split_once(':') {
        Some((hour, minute)) if hour.len() <= 2 && minute.len() == 2 => (hour, minute),
        Some(_) => return None,
        None => match clock.len() {
            1 | 2 => (clock, "00"),
            3 | 4 => clock.split_at_checked(clock.len() - 2)?,
            _ => return None,
        },
    };
    let mut hour = number(hour)?;
    if let Some(afternoon) = afternoon {
        if !(1..=12).contains(&hour) {
            return None;
        }
        hour = hour % 12 + if afternoon { 12 } else { 0 };
    }
    let minute = number(minute)?;
    Time::new(i8::try_from(hour).ok()?, i8::try_from(minute).ok()?, 0, 0).ok()
}

/// Lowercase, without accents (typed as one character or two), single spaces and none around.
pub(crate) fn fold(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    words
        .join(" ")
        .to_lowercase()
        .chars()
        .filter(|c| !matches!(c, '\u{301}' | '\u{303}' | '\u{308}'))
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

/// Only ASCII digits: `str::parse` would also take a sign.
fn number(text: &str) -> Option<u16> {
    if text.bytes().all(|b| b.is_ascii_digit()) {
        text.parse().ok()
    } else {
        None
    }
}

fn numeric_date(text: &str) -> Option<Date> {
    let mut parts = text.split('-');
    let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || (year.len(), month.len(), day.len()) != (4, 2, 2) {
        return None;
    }
    Date::new(
        i16::try_from(number(year)?).ok()?,
        i8::try_from(number(month)?).ok()?,
        i8::try_from(number(day)?).ok()?,
    )
    .ok()
}

#[cfg(test)]
mod tests {
    use jiff::civil::{date, time};

    use super::*;
    use Language::{En, Es};

    /// A Wednesday.
    const TODAY: Date = date(2026, 12, 30);

    fn check_dates(language: Language, cases: &[(&str, Option<Date>)]) {
        for (text, expected) in cases {
            assert_eq!(
                parse_date(text, TODAY, language),
                *expected,
                "{language:?} {text:?}"
            );
        }
    }

    #[test]
    fn spanish_dates() {
        let today = Some(TODAY);
        let tomorrow = Some(date(2026, 12, 31));
        let after = Some(date(2027, 1, 1));
        check_dates(
            Es,
            &[
                ("hoy", today),
                ("  HOY \n", today),
                ("mañana", tomorrow),
                ("Manana", tomorrow),
                ("MAÑANA", tomorrow),
                ("man\u{303}ana", tomorrow),
                ("pasado mañana", after),
                ("Pasado   manana", after),
                ("miércoles", today),
                ("mié", today),
                ("mie", today),
                ("jueves", tomorrow),
                ("jue", tomorrow),
                ("viernes", after),
                ("VIE", after),
                ("sábado", Some(date(2027, 1, 2))),
                ("sabado", Some(date(2027, 1, 2))),
                ("sáb", Some(date(2027, 1, 2))),
                ("domingo", Some(date(2027, 1, 3))),
                ("dom", Some(date(2027, 1, 3))),
                ("lunes", Some(date(2027, 1, 4))),
                ("lun", Some(date(2027, 1, 4))),
                ("martes", Some(date(2027, 1, 5))),
                ("mar", Some(date(2027, 1, 5))),
                ("today", None),
                ("tomorrow", None),
                ("friday", None),
                ("fri", None),
                ("vier", None),
                ("pasado", None),
                ("", None),
                ("   ", None),
            ],
        );
    }

    #[test]
    fn english_dates() {
        check_dates(
            En,
            &[
                ("today", Some(TODAY)),
                (" Today ", Some(TODAY)),
                ("tomorrow", Some(date(2026, 12, 31))),
                ("wednesday", Some(TODAY)),
                ("wed", Some(TODAY)),
                ("thursday", Some(date(2026, 12, 31))),
                ("thu", Some(date(2026, 12, 31))),
                ("Friday", Some(date(2027, 1, 1))),
                ("fri", Some(date(2027, 1, 1))),
                ("saturday", Some(date(2027, 1, 2))),
                ("sat", Some(date(2027, 1, 2))),
                ("sunday", Some(date(2027, 1, 3))),
                ("sun", Some(date(2027, 1, 3))),
                ("monday", Some(date(2027, 1, 4))),
                ("mon", Some(date(2027, 1, 4))),
                ("tuesday", Some(date(2027, 1, 5))),
                ("tue", Some(date(2027, 1, 5))),
                ("hoy", None),
                ("mañana", None),
                ("viernes", None),
                ("vie", None),
                ("thur", None),
                ("day after tomorrow", None),
            ],
        );
    }

    #[test]
    fn fold_takes_the_diaeresis_in_one_piece_or_two() {
        assert_eq!(fold("  PingÜino\tpingu\u{308}ino "), "pinguino pinguino");
    }

    #[test]
    fn weekday_names_are_only_the_days() {
        assert_eq!(weekday_offset("Miércoles", Es), Some(2));
        assert_eq!(weekday_offset("sun", En), None);
        assert!(is_weekday_abbreviation("SUN", En));
        assert!(is_weekday_abbreviation("mié", Es));
        assert!(!is_weekday_abbreviation("miércoles", Es));
        for (text, language) in [
            ("hoy", Es),
            ("mañana", Es),
            ("2027-01-12", Es),
            ("lunes", En),
        ] {
            assert_eq!(weekday_offset(text, language), None, "{text:?}");
        }
    }

    #[test]
    fn numeric_dates_only_as_year_month_day() {
        for language in [Es, En] {
            check_dates(
                language,
                &[
                    ("2027-01-12", Some(date(2027, 1, 12))),
                    (" 2027-01-12 ", Some(date(2027, 1, 12))),
                    ("2028-02-29", Some(date(2028, 2, 29))),
                    ("2020-01-01", Some(date(2020, 1, 1))),
                    ("2027-02-29", None),
                    ("2027-02-30", None),
                    ("2027-13-01", None),
                    ("2027-00-10", None),
                    ("2027-01-00", None),
                    ("2027-1-12", None),
                    ("27-01-12", None),
                    ("+027-01-12", None),
                    ("2027-+1-12", None),
                    ("2027-01-12-01", None),
                    ("2027/01/12", None),
                    ("2027.01.12", None),
                    ("12-01-2027", None),
                    ("12/1", None),
                    ("1/12/2027", None),
                    ("12.1.2027", None),
                    ("20270112", None),
                ],
            );
        }
    }

    #[test]
    fn times_in_both_languages() {
        let cases = [
            ("9", Some(time(9, 0, 0, 0))),
            ("09", Some(time(9, 0, 0, 0))),
            ("0", Some(time(0, 0, 0, 0))),
            ("9:30", Some(time(9, 30, 0, 0))),
            ("930", Some(time(9, 30, 0, 0))),
            ("0930", Some(time(9, 30, 0, 0))),
            (" 21:30 ", Some(time(21, 30, 0, 0))),
            ("2130", Some(time(21, 30, 0, 0))),
            ("23:59", Some(time(23, 59, 0, 0))),
            ("24", None),
            ("25", None),
            ("9:61", None),
            ("961", None),
            ("9:3", None),
            ("9:300", None),
            ("009:30", None),
            ("12345", None),
            ("+9", None),
            ("-9", None),
            ("9.30", None),
            ("9h", None),
            ("١٢", None),
            ("9é0", None),
            ("", None),
            (":30", None),
        ];
        for language in [Es, En] {
            for (text, expected) in cases {
                assert_eq!(
                    parse_time(text, language),
                    expected,
                    "{language:?} {text:?}"
                );
            }
        }
    }

    #[test]
    fn am_and_pm_only_in_english() {
        let cases = [
            ("9pm", Some(time(21, 0, 0, 0))),
            ("9 pm", Some(time(21, 0, 0, 0))),
            ("9 PM", Some(time(21, 0, 0, 0))),
            ("9am", Some(time(9, 0, 0, 0))),
            ("9:30am", Some(time(9, 30, 0, 0))),
            ("9:30 am", Some(time(9, 30, 0, 0))),
            ("930pm", Some(time(21, 30, 0, 0))),
            ("12am", Some(time(0, 0, 0, 0))),
            ("12pm", Some(time(12, 0, 0, 0))),
            ("12:15 am", Some(time(0, 15, 0, 0))),
            ("0am", None),
            ("13pm", None),
            ("21:30 pm", None),
            ("9:61 pm", None),
            ("pm", None),
            ("9 p m", None),
        ];
        for (text, expected) in cases {
            assert_eq!(parse_time(text, En), expected, "{text:?}");
            assert_eq!(parse_time(text, Es), None, "{text:?}");
        }
    }
}
