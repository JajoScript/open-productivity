// SPDX-License-Identifier: GPL-3.0-or-later

//! Settings, and the first day of the week that is saved as one.

use rusqlite::{OptionalExtension, params};

use super::{Database, now_millis};
use crate::domain::week::Weekday;

const KEY: &str = "week.first_day";

impl Database {
    pub fn get_setting(&self, key: &str) -> Result<Option<String>, rusqlite::Error> {
        self.conn
            .query_row("SELECT value FROM setting WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()
    }

    /// Saving the value that is already there is not a change.
    pub fn set_setting(&mut self, key: &str, value: &str) -> Result<(), rusqlite::Error> {
        self.apply(|tx| {
            let current: Option<String> = tx
                .query_row("SELECT value FROM setting WHERE key = ?1", [key], |r| {
                    r.get(0)
                })
                .optional()?;
            if current.as_deref() == Some(value) {
                return Ok(false);
            }
            tx.execute(
                "INSERT INTO setting (key, value, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                params![key, value, now_millis()],
            )?;
            Ok(true)
        })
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
    use crate::workspace::{Device, Workspace};

    fn database(root: &std::path::Path) -> Database {
        let ws = Workspace::create(&root.join("ws")).unwrap();
        let device = Device {
            id: uuid::Uuid::now_v7(),
            name: "Test".into(),
        };
        Database::open(&root.join("data"), &ws, &device).unwrap()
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
