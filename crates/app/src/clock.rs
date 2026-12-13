// SPDX-License-Identifier: GPL-3.0-or-later

//! Local time and date for the clock of Home. The logic takes the time as data, so it is
//! tested without the machine's clock or time zone; only `Moment::now` reads them.

use std::time::Duration;

use jiff::civil::{self, DateTime};
use open_productivity_core::{Language, Weekday};

use crate::text;

/// A local date and time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment(DateTime);

impl Moment {
    /// The machine's clock, in its time zone.
    pub fn now() -> Moment {
        Moment(jiff::ZonedDateTime::now().datetime())
    }

    /// `None` for a date or time that does not exist.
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

    /// "Sábado / 12 de diciembre" or "Saturday / December 12".
    pub fn date_text(&self, l: Language) -> String {
        let day = self.0.day();
        let month = text::month_name(l, self.0.month() as u8);
        let weekday = text::weekday_name(l, self.weekday());
        match l {
            Language::Es => format!("{weekday} / {day} de {month}"),
            Language::En => format!("{weekday} / {month} {day}"),
        }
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
    fn time_has_two_digits_each() {
        assert_eq!(at(2026, 12, 12, 9, 5, 0).time_text(), "09:05");
        assert_eq!(at(2026, 12, 12, 10, 42, 59).time_text(), "10:42");
        assert_eq!(at(2026, 12, 12, 0, 0, 0).time_text(), "00:00");
        assert_eq!(at(2026, 12, 12, 23, 59, 59).time_text(), "23:59");
        assert_eq!(at(2026, 12, 12, 10, 42, 0).hour_minute(), (10, 42));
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
