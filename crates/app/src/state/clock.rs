// SPDX-License-Identifier: GPL-3.0-or-later

//! Local time and date for the clock of Home. The logic takes the time as data, so it is
//! tested without the machine's clock or time zone; only `Moment::now` reads them.

use std::time::Duration;

use jiff::ToSpan as _;
use jiff::civil::{self, DateTime};
use open_productivity_core::{Language, Weekday};

use crate::text;

/// One day of the week as the sample in Settings shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeekDay {
    pub weekday: Weekday,
    /// Day of the month.
    pub day: u8,
    pub today: bool,
}

/// A local date and time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment(DateTime);

/// When something happened, as it is written in a notice: the date and time, and whether
/// the year goes with them (it does when it is not the current one).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    moment: Moment,
    year: bool,
}

impl Stamp {
    /// `changed_at` is in milliseconds since the epoch. `None` if it is not a date.
    pub fn new(changed_at: i64, now: &Moment) -> Option<Stamp> {
        Self::in_zone(changed_at, now, &jiff::tz::TimeZone::system())
    }

    fn in_zone(changed_at: i64, now: &Moment, zone: &jiff::tz::TimeZone) -> Option<Stamp> {
        let timestamp = jiff::Timestamp::from_millisecond(changed_at).ok()?;
        let moment = Moment(zone.to_datetime(timestamp));
        Some(Stamp {
            year: moment.0.year() != now.0.year(),
            moment,
        })
    }

    /// "12 de diciembre a las 10:42", or "December 12 at 10:42"; the year follows the day
    /// when it is not this one.
    pub fn text(&self, l: Language) -> String {
        let day = self.moment.0.day();
        let month = text::month_name(l, self.moment.0.month() as u8);
        let year = self.moment.0.year();
        let time = self.moment.time_text();
        match (l, self.year) {
            (Language::Es, false) => format!("{day} de {month} a las {time}"),
            (Language::Es, true) => format!("{day} de {month} de {year} a las {time}"),
            (Language::En, false) => format!("{month} {day} at {time}"),
            (Language::En, true) => format!("{month} {day}, {year} at {time}"),
        }
    }
}

impl Moment {
    /// The machine's clock, in its time zone.
    pub fn now() -> Moment {
        Moment(jiff::ZonedDateTime::now().datetime())
    }

    /// This moment in the time zone of the machine: what a task that is completed is given.
    pub fn zoned(&self) -> jiff::ZonedDateTime {
        self.0
            .to_zoned_datetime(jiff::tz::TimeZone::system())
            .unwrap_or_else(|_| jiff::ZonedDateTime::now())
    }

    /// `None` for a date or time that does not exist.
    #[cfg(test)]
    pub fn new(year: i16, month: i8, day: i8, hour: i8, minute: i8, second: i8) -> Option<Moment> {
        DateTime::new(year, month, day, hour, minute, second, 0)
            .ok()
            .map(Moment)
    }

    #[cfg(test)]
    fn with_nanos(self, nanos: i32) -> Moment {
        Moment(self.0.with().subsec_nanosecond(nanos).build().unwrap())
    }

    /// Hour 0 to 23 and minute 0 to 59.
    pub fn hour_minute(&self) -> (u8, u8) {
        (self.0.hour() as u8, self.0.minute() as u8)
    }

    /// "09:05": always two digits each, so the width does not change.
    pub fn time_text(&self) -> String {
        let (hour, minute) = self.hour_minute();
        format!("{hour:02}:{minute:02}")
    }

    /// Hour of the day as a decimal, 0.0 up to (not including) 24.0: what `Field::Day` takes.
    pub fn decimal_hour(&self) -> f32 {
        let seconds = f64::from(self.0.hour()) * 3600.
            + f64::from(self.0.minute()) * 60.
            + f64::from(self.0.second());
        (seconds / 3600.) as f32
    }

    pub fn weekday(&self) -> Weekday {
        match self.0.weekday() {
            civil::Weekday::Monday => Weekday::Monday,
            civil::Weekday::Tuesday => Weekday::Tuesday,
            civil::Weekday::Wednesday => Weekday::Wednesday,
            civil::Weekday::Thursday => Weekday::Thursday,
            civil::Weekday::Friday => Weekday::Friday,
            civil::Weekday::Saturday => Weekday::Saturday,
            civil::Weekday::Sunday => Weekday::Sunday,
        }
    }

    /// The weekday and the day of the month, as two lines: ("Sábado", "12 de diciembre") or
    /// ("Saturday", "December 12").
    pub fn date_parts(&self, l: Language) -> (String, String) {
        let day = self.0.day();
        let month = text::month_name(l, self.0.month() as u8);
        let weekday = text::weekday_name(l, self.weekday()).to_string();
        match l {
            Language::Es => (weekday, format!("{day} de {month}")),
            Language::En => (weekday, format!("{month} {day}")),
        }
    }

    /// "Sábado / 12 de diciembre" or "Saturday / December 12".
    pub fn date_text(&self, l: Language) -> String {
        let (weekday, date) = self.date_parts(l);
        format!("{weekday} / {date}")
    }

    /// The seven days of the week that holds this moment, starting on `first`.
    pub fn week(&self, first: Weekday) -> [WeekDay; 7] {
        let today = self.weekday();
        let days = first.week_from();
        let offset = days.iter().position(|d| *d == today).unwrap_or(0) as i32;
        let start = self.0.date();
        days.map(|weekday| {
            let index = days.iter().position(|d| *d == weekday).unwrap_or(0) as i32;
            let date = start.checked_add((index - offset).days()).unwrap_or(start);
            WeekDay {
                weekday,
                day: date.day() as u8,
                today: weekday == today,
            }
        })
    }

    /// The day, to the minute: it changes when the clock has something new to show.
    pub fn minute(&self) -> (civil::Date, u8, u8) {
        let (hour, minute) = self.hour_minute();
        (self.0.date(), hour, minute)
    }

    /// How long until the minute changes; when to redraw the clock. Never zero.
    pub fn until_next_minute(&self) -> Duration {
        let into = u64::from(self.0.second() as u8) * 1_000_000_000
            + self.0.subsec_nanosecond().max(0) as u64;
        Duration::from_nanos(60_000_000_000 - into.min(59_999_999_999))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: i16, mo: i8, d: i8, h: i8, mi: i8, s: i8) -> Moment {
        Moment::new(y, mo, d, h, mi, s).unwrap()
    }

    #[test]
    fn a_stamp_is_written_in_the_local_zone_with_the_year_only_when_it_differs() {
        use jiff::tz::TimeZone;
        let now = at(2026, 12, 12, 10, 42, 0);
        // 2026-12-10 23:30 UTC, which is the 11th at 02:30 in a zone three hours ahead.
        let utc = 1_796_945_400_000;
        let ahead = TimeZone::fixed(jiff::tz::Offset::constant(3));
        let stamp = Stamp::in_zone(utc, &now, &TimeZone::UTC).unwrap();
        assert_eq!(stamp.text(Language::Es), "10 de diciembre a las 23:30");
        assert_eq!(stamp.text(Language::En), "December 10 at 23:30");
        let stamp = Stamp::in_zone(utc, &now, &ahead).unwrap();
        assert_eq!(stamp.text(Language::Es), "11 de diciembre a las 02:30");
        // The year of another year is shown.
        let later = at(2027, 1, 3, 9, 0, 0);
        let stamp = Stamp::in_zone(utc, &later, &TimeZone::UTC).unwrap();
        assert_eq!(
            stamp.text(Language::Es),
            "10 de diciembre de 2026 a las 23:30"
        );
        assert_eq!(stamp.text(Language::En), "December 10, 2026 at 23:30");
        assert!(Stamp::in_zone(i64::MAX, &now, &TimeZone::UTC).is_none());
    }

    #[test]
    fn time_has_two_digits_each() {
        assert_eq!(at(2026, 12, 12, 9, 5, 0).time_text(), "09:05");
        assert_eq!(at(2026, 12, 12, 10, 42, 59).time_text(), "10:42");
        assert_eq!(at(2026, 12, 12, 0, 0, 0).time_text(), "00:00");
        assert_eq!(at(2026, 12, 12, 23, 59, 59).time_text(), "23:59");
        assert_eq!(at(2026, 12, 12, 10, 42, 0).hour_minute(), (10, 42));
    }

    #[test]
    fn the_week_starts_on_the_chosen_day_and_marks_today() {
        // Saturday 12 December 2026.
        let now = at(2026, 12, 12, 10, 42, 0);
        let days = |first| now.week(first).map(|d| (d.weekday, d.day, d.today));
        assert_eq!(
            days(Weekday::Monday),
            [
                (Weekday::Monday, 7, false),
                (Weekday::Tuesday, 8, false),
                (Weekday::Wednesday, 9, false),
                (Weekday::Thursday, 10, false),
                (Weekday::Friday, 11, false),
                (Weekday::Saturday, 12, true),
                (Weekday::Sunday, 13, false),
            ]
        );
        assert_eq!(days(Weekday::Sunday)[0], (Weekday::Sunday, 6, false));
        assert_eq!(days(Weekday::Sunday)[6], (Weekday::Saturday, 12, true));
        // Starting on the very day: today is first.
        assert_eq!(days(Weekday::Saturday)[0], (Weekday::Saturday, 12, true));
        assert_eq!(days(Weekday::Saturday)[6], (Weekday::Friday, 18, false));
        // Across a month and a year.
        let new_year = at(2027, 1, 1, 0, 0, 0);
        let first: Vec<_> = new_year
            .week(Weekday::Monday)
            .iter()
            .map(|d| d.day)
            .collect();
        assert_eq!(first, [28, 29, 30, 31, 1, 2, 3]);
    }

    #[test]
    fn the_date_comes_in_two_lines() {
        let now = at(2026, 12, 12, 10, 42, 0);
        assert_eq!(
            now.date_parts(Language::Es),
            ("Sábado".to_string(), "12 de diciembre".to_string())
        );
        assert_eq!(
            now.date_parts(Language::En),
            ("Saturday".to_string(), "December 12".to_string())
        );
    }

    #[test]
    fn the_minute_changes_with_the_minute_and_the_day_only() {
        let a = at(2026, 12, 12, 10, 42, 0);
        assert_eq!(a.minute(), at(2026, 12, 12, 10, 42, 59).minute());
        assert_ne!(a.minute(), at(2026, 12, 12, 10, 43, 0).minute());
        assert_ne!(a.minute(), at(2026, 12, 13, 10, 42, 0).minute());
    }

    #[test]
    fn decimal_hour_goes_from_0_to_just_under_24() {
        assert_eq!(at(2026, 12, 12, 0, 0, 0).decimal_hour(), 0.);
        assert_eq!(at(2026, 12, 12, 6, 30, 0).decimal_hour(), 6.5);
        assert!((at(2026, 12, 12, 11, 15, 0).decimal_hour() - 11.25).abs() < 1e-6);
        let last = at(2026, 12, 12, 23, 59, 59).decimal_hour();
        assert!((23.99..24.).contains(&last), "{last}");
    }

    #[test]
    fn the_date_is_written_in_both_languages() {
        let day = at(2026, 12, 12, 10, 42, 0);
        assert_eq!(day.date_text(Language::Es), "Sábado / 12 de diciembre");
        assert_eq!(day.date_text(Language::En), "Saturday / December 12");
        assert_eq!(day.weekday(), Weekday::Saturday);
    }

    #[test]
    fn the_year_turns_at_midnight() {
        let last = at(2026, 12, 31, 23, 59, 59);
        let first = at(2027, 1, 1, 0, 0, 0);
        assert_eq!(last.date_text(Language::Es), "Jueves / 31 de diciembre");
        assert_eq!(last.date_text(Language::En), "Thursday / December 31");
        assert_eq!(first.date_text(Language::Es), "Viernes / 1 de enero");
        assert_eq!(first.date_text(Language::En), "Friday / January 1");
        assert_eq!(first.decimal_hour(), 0.);
        assert_eq!(last.until_next_minute(), Duration::from_secs(1));
    }

    #[test]
    fn midnight_between_ordinary_days_and_a_leap_day() {
        assert_eq!(
            at(2028, 2, 29, 12, 0, 0).date_text(Language::En),
            "Tuesday / February 29"
        );
        assert_eq!(
            at(2028, 3, 1, 0, 0, 0).date_text(Language::Es),
            "Miércoles / 1 de marzo"
        );
    }

    #[test]
    fn every_month_has_a_name_in_both_languages() {
        for l in Language::ALL {
            let names: Vec<_> = (1..=12).map(|m| text::month_name(l, m)).collect();
            let mut unique = names.clone();
            unique.sort();
            unique.dedup();
            assert_eq!(unique.len(), 12, "{names:?}");
        }
        assert_eq!(text::month_name(Language::Es, 9), "septiembre");
        assert_eq!(text::month_name(Language::En, 9), "September");
    }

    #[test]
    fn time_until_the_next_minute() {
        assert_eq!(
            at(2026, 12, 12, 10, 42, 0).until_next_minute(),
            Duration::from_secs(60)
        );
        assert_eq!(
            at(2026, 12, 12, 10, 42, 30).until_next_minute(),
            Duration::from_secs(30)
        );
        assert_eq!(
            at(2026, 12, 12, 10, 42, 59).until_next_minute(),
            Duration::from_secs(1)
        );
        let almost = at(2026, 12, 12, 10, 42, 59).with_nanos(999_999_999);
        assert_eq!(almost.until_next_minute(), Duration::from_nanos(1));
        assert!(at(2026, 12, 12, 23, 59, 59).until_next_minute() > Duration::ZERO);
    }

    #[test]
    fn dates_that_do_not_exist_are_refused() {
        assert!(Moment::new(2026, 2, 29, 0, 0, 0).is_none());
        assert!(Moment::new(2026, 12, 12, 24, 0, 0).is_none());
        assert!(Moment::new(2026, 13, 1, 0, 0, 0).is_none());
    }

    #[test]
    fn the_machine_clock_gives_a_valid_moment() {
        let now = Moment::now();
        let (hour, minute) = now.hour_minute();
        assert!(hour < 24 && minute < 60);
        assert!((0. ..24.).contains(&now.decimal_hour()));
        assert!(now.until_next_minute() <= Duration::from_secs(60));
    }
}
