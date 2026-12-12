// SPDX-License-Identifier: GPL-3.0-or-later

use rusqlite::Connection;

use crate::database::{get_setting, set_setting};

const KEY: &str = "week.first_day";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Weekday {
    pub const ALL: [Weekday; 7] = [
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
        Weekday::Friday,
        Weekday::Saturday,
        Weekday::Sunday,
    ];

    fn as_str(self) -> &'static str {
        match self {
            Weekday::Monday => "monday",
            Weekday::Tuesday => "tuesday",
            Weekday::Wednesday => "wednesday",
            Weekday::Thursday => "thursday",
            Weekday::Friday => "friday",
            Weekday::Saturday => "saturday",
            Weekday::Sunday => "sunday",
        }
    }

    fn parse(s: &str) -> Option<Weekday> {
        Weekday::ALL.into_iter().find(|d| d.as_str() == s)
    }

    /// The seven days in order, starting at `self`.
    pub fn week_from(self) -> [Weekday; 7] {
        let start = Weekday::ALL.iter().position(|d| *d == self).unwrap_or(0);
        std::array::from_fn(|i| Weekday::ALL[(start + i) % 7])
    }
}

/// Monday when missing or not recognized.
pub fn first_weekday(conn: &Connection) -> Result<Weekday, rusqlite::Error> {
    Ok(get_setting(conn, KEY)?
        .as_deref()
        .and_then(Weekday::parse)
        .unwrap_or(Weekday::Monday))
}

pub fn set_first_weekday(conn: &Connection, day: Weekday) -> Result<(), rusqlite::Error> {
    set_setting(conn, KEY, day.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(include_str!("../migrations/0001_setting.sql"))
            .unwrap();
        conn
    }

    #[test]
    fn week_from_starts_at_the_given_day() {
        assert_eq!(Weekday::Monday.week_from(), Weekday::ALL);
        use Weekday::*;
        assert_eq!(
            Sunday.week_from(),
            [
                Sunday, Monday, Tuesday, Wednesday, Thursday, Friday, Saturday
            ]
        );
        assert_eq!(
            Thursday.week_from(),
            [
                Thursday, Friday, Saturday, Sunday, Monday, Tuesday, Wednesday
            ]
        );
    }

    #[test]
    fn first_weekday_saved_missing_and_unrecognized() {
        let conn = conn();
        assert_eq!(first_weekday(&conn).unwrap(), Weekday::Monday);
        for day in Weekday::ALL {
            set_first_weekday(&conn, day).unwrap();
            assert_eq!(first_weekday(&conn).unwrap(), day);
        }
        set_setting(&conn, KEY, "someday").unwrap();
        assert_eq!(first_weekday(&conn).unwrap(), Weekday::Monday);
    }
}
