// SPDX-License-Identifier: GPL-3.0-or-later

use crate::storage::database::Database;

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
pub fn first_weekday(db: &Database) -> Result<Weekday, rusqlite::Error> {
    Ok(db
        .get_setting(KEY)?
        .as_deref()
        .and_then(Weekday::parse)
        .unwrap_or(Weekday::Monday))
}

pub fn set_first_weekday(db: &mut Database, day: Weekday) -> Result<(), rusqlite::Error> {
    db.set_setting(KEY, day.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Device, Workspace};

    fn database(root: &std::path::Path) -> Database {
        let ws = Workspace::create(&root.join("ws")).unwrap();
        let device = Device {
            id: uuid::Uuid::now_v7(),
            name: "Test".into(),
        };
        Database::open(&root.join("data"), &ws, &device).unwrap()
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
        let tmp = tempfile::tempdir().unwrap();
        let mut db = database(tmp.path());
        assert_eq!(first_weekday(&db).unwrap(), Weekday::Monday);
        for day in Weekday::ALL {
            set_first_weekday(&mut db, day).unwrap();
            assert_eq!(first_weekday(&db).unwrap(), day);
        }
        db.set_setting(KEY, "someday").unwrap();
        assert_eq!(first_weekday(&db).unwrap(), Weekday::Monday);
    }
}
