// SPDX-License-Identifier: GPL-3.0-or-later

//! Which task goes in each fixed list, and in what order. They take what `Database::tasks`
//! returns.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use jiff::Timestamp;
use jiff::tz::TimeZone;

use crate::dates::Date;
use crate::task::Task;

pub struct TodayList<'a> {
    /// Pending, from the oldest date to the newest.
    pub overdue: Vec<&'a Task>,
    /// Pending: those with a time first, by time; then the rest by creation.
    pub today: Vec<&'a Task>,
    /// The most recently completed first.
    pub completed_today: Vec<&'a Task>,
}

/// "Completed today" is by the local day of the computer.
pub fn today_list(tasks: &[Task], today: Date) -> TodayList<'_> {
    today_list_in(tasks, today, &TimeZone::system())
}

fn today_list_in<'a>(tasks: &'a [Task], today: Date, zone: &TimeZone) -> TodayList<'a> {
    let mut overdue = Vec::new();
    let mut due_today = Vec::new();
    for (date, mut day) in scheduled(tasks, today) {
        if date < today {
            overdue.append(&mut day);
        } else if date == today {
            due_today = day;
        }
    }
    let mut completed_today: Vec<&Task> = tasks
        .iter()
        .filter(|t| t.completed_at.and_then(|at| day_of(at, zone)) == Some(today))
        .collect();
    completed_today.sort_by_key(|t| Reverse(t.completed_at));
    TodayList {
        overdue,
        today: due_today,
        completed_today,
    }
}

/// `None` for a moment out of range, as only an altered copy would have.
fn day_of(millis: i64, zone: &TimeZone) -> Option<Date> {
    let moment = Timestamp::from_millisecond(millis).ok()?;
    Some(zone.to_datetime(moment).date())
}

/// Pending tasks with a date, by day; overdue ones first under their own day.
pub fn scheduled(tasks: &[Task], _today: Date) -> Vec<(Date, Vec<&Task>)> {
    let mut days: BTreeMap<Date, Vec<&Task>> = BTreeMap::new();
    for task in all(tasks) {
        if let Some(due) = task.due {
            days.entry(due.date).or_default().push(task);
        }
    }
    for day in days.values_mut() {
        day.sort_by_key(|t| {
            let time = t.due.and_then(|due| due.time);
            (time.is_none(), time, t.created_at, t.id)
        });
    }
    days.into_iter().collect()
}

/// The pending tasks without a group. There are no groups yet, so it is every pending task.
pub fn inbox(tasks: &[Task]) -> Vec<&Task> {
    all(tasks)
}

pub fn all(tasks: &[Task]) -> Vec<&Task> {
    tasks.iter().filter(|t| t.completed_at.is_none()).collect()
}

#[cfg(test)]
mod tests {
    use jiff::civil::{date, time};
    use jiff::tz::offset;
    use uuid::Uuid;

    use super::*;
    use crate::task::{Due, TaskId};

    const TODAY: Date = date(2026, 12, 30);

    fn task(title: &str, created_at: i64, due: Option<(Date, Option<i8>)>) -> Task {
        Task {
            id: TaskId(Uuid::from_u128(created_at as u128)),
            title: title.into(),
            created_at,
            completed_at: None,
            note: String::new(),
            due: due.map(|(date, hour)| Due {
                date,
                time: hour.map(|h| time(h, 0, 0, 0)),
            }),
            urgent: false,
            important: false,
            group: None,
            position: created_at,
        }
    }

    fn titles<'a>(tasks: &[&'a Task]) -> Vec<&'a str> {
        tasks.iter().map(|t| t.title.as_str()).collect()
    }

    /// Pending, in creation order as `tasks()` gives them, and one completed.
    fn sample() -> Vec<Task> {
        let yesterday = date(2026, 12, 29);
        let older = date(2026, 12, 1);
        let tomorrow = date(2026, 12, 31);
        let mut tasks = vec![
            task("today untimed", 1, Some((TODAY, None))),
            task("yesterday untimed", 2, Some((yesterday, None))),
            task("no date", 3, None),
            task("today 18h", 4, Some((TODAY, Some(18)))),
            task("tomorrow", 5, Some((tomorrow, None))),
            task("yesterday 9h", 6, Some((yesterday, Some(9)))),
            task("today 8h", 7, Some((TODAY, Some(8)))),
            task("older", 8, Some((older, None))),
            task("today 8h, later", 9, Some((TODAY, Some(8)))),
            task("today untimed, later", 10, Some((TODAY, None))),
            task("done", 11, Some((TODAY, None))),
        ];
        tasks[10].completed_at = Some(0);
        tasks
    }

    #[test]
    fn today_and_overdue_are_ordered() {
        let tasks = sample();
        let list = today_list(&tasks, TODAY);
        assert_eq!(
            titles(&list.today),
            [
                "today 8h",
                "today 8h, later",
                "today 18h",
                "today untimed",
                "today untimed, later"
            ]
        );
        assert_eq!(
            titles(&list.overdue),
            ["older", "yesterday 9h", "yesterday untimed"]
        );
        assert!(list.completed_today.is_empty());
    }

    #[test]
    fn the_same_creation_is_ordered_by_id() {
        let mut tasks = vec![
            task("second", 1, Some((TODAY, None))),
            task("first", 1, Some((TODAY, None))),
        ];
        tasks[0].id = TaskId(Uuid::from_u128(2));
        assert_eq!(
            titles(&today_list(&tasks, TODAY).today),
            ["first", "second"]
        );
    }

    #[test]
    fn scheduled_groups_the_pending_ones_with_a_date_by_day() {
        let tasks = sample();
        let days = scheduled(&tasks, TODAY);
        let shown: Vec<_> = days.iter().map(|(d, t)| (*d, titles(t))).collect();
        assert_eq!(
            shown,
            [
                (date(2026, 12, 1), vec!["older"]),
                (
                    date(2026, 12, 29),
                    vec!["yesterday 9h", "yesterday untimed"]
                ),
                (
                    TODAY,
                    vec![
                        "today 8h",
                        "today 8h, later",
                        "today 18h",
                        "today untimed",
                        "today untimed, later"
                    ]
                ),
                (date(2026, 12, 31), vec!["tomorrow"]),
            ]
        );
    }

    #[test]
    fn inbox_and_all_are_the_pending_ones_in_the_given_order() {
        let tasks = sample();
        let pending: Vec<&Task> = tasks[..10].iter().collect();
        assert_eq!(inbox(&tasks), pending);
        assert_eq!(all(&tasks), pending);
    }

    #[test]
    fn completed_today_is_by_the_local_day_newest_first() {
        // Three hours behind UTC, so the local day and the UTC one differ at these hours.
        let zone = TimeZone::fixed(offset(-3));
        let at = |day: i8, hour: i8, minute: i8| {
            let local = date(2026, 12, day).at(hour, minute, 0, 0);
            zone.to_timestamp(local).unwrap().as_millisecond()
        };
        let mut tasks = Vec::new();
        for (title, completed_at) in [
            ("yesterday 23:59", at(29, 23, 59)),
            ("today 00:00", at(30, 0, 0)),
            ("today 23:59", at(30, 23, 59)),
            ("tomorrow 00:00", at(31, 0, 0)),
            ("out of range", i64::MAX),
        ] {
            let mut done = task(title, tasks.len() as i64, Some((TODAY, None)));
            done.completed_at = Some(completed_at);
            tasks.push(done);
        }
        let list = today_list_in(&tasks, TODAY, &zone);
        assert_eq!(
            titles(&list.completed_today),
            ["today 23:59", "today 00:00"]
        );
        assert!(list.today.is_empty() && list.overdue.is_empty());
    }
}
