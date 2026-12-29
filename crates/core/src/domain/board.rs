// SPDX-License-Identifier: GPL-3.0-or-later

//! How the tasks of a list are shared among the three columns of the board. It takes what
//! `Database::tasks` returns, already narrowed to the list.

use std::cmp::Reverse;

use jiff::tz::TimeZone;

use crate::domain::dates::Date;
use crate::domain::task::{Progress, Task};
use crate::domain::task_lists::day_of;

/// Days that Done reaches back, today included.
const DONE_DAYS: i32 = 7;

pub struct Board<'a> {
    /// Pending, in the order given.
    pub todo: Vec<&'a Task>,
    /// Pending, in the order given.
    pub doing: Vec<&'a Task>,
    /// Completed today or in the six days before, the most recent first.
    pub done: Vec<&'a Task>,
}

/// The local day of the computer decides which completions are recent.
pub fn board(tasks: &[Task], today: Date) -> Board<'_> {
    board_in(tasks, today, &TimeZone::system())
}

pub(crate) fn board_in<'a>(tasks: &'a [Task], today: Date, zone: &TimeZone) -> Board<'a> {
    let mut board = Board {
        todo: Vec::new(),
        doing: Vec::new(),
        done: Vec::new(),
    };
    // `None` when the calendar ends: nothing is older than that.
    let first = today
        .checked_sub(jiff::Span::new().days(DONE_DAYS - 1))
        .ok();
    for task in tasks {
        match task.completed_at {
            None => match task.progress {
                Progress::Todo => board.todo.push(task),
                Progress::Doing => board.doing.push(task),
            },
            Some(at) => {
                let recent = day_of(at, zone)
                    .is_some_and(|day| day <= today && first.is_none_or(|first| day >= first));
                if recent {
                    board.done.push(task);
                }
            }
        }
    }
    board.done.sort_by_key(|t| Reverse(t.completed_at));
    board
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use jiff::tz::{TimeZone, offset};
    use uuid::Uuid;

    use super::*;
    use crate::domain::task::TaskId;

    const TODAY: Date = date(2026, 12, 30);

    fn zone() -> TimeZone {
        TimeZone::fixed(offset(-3))
    }

    /// Milliseconds of `day` at `hour:00` in `zone()`.
    fn at(day: Date, hour: i8) -> i64 {
        zone()
            .to_timestamp(day.at(hour, 0, 0, 0))
            .unwrap()
            .as_millisecond()
    }

    fn task(n: u128, progress: Progress, completed_at: Option<i64>) -> Task {
        Task {
            id: TaskId(Uuid::from_u128(n)),
            title: format!("t{n}"),
            created_at: n as i64,
            completed_at,
            progress,
            note: String::new(),
            due: None,
            urgent: false,
            important: false,
            group: None,
            position: n as i64,
            subtasks: Vec::new(),
            recurrence: None,
        }
    }

    fn titles<'a>(tasks: &[&'a Task]) -> Vec<&'a str> {
        tasks.iter().map(|t| t.title.as_str()).collect()
    }

    #[test]
    fn pending_tasks_go_by_progress_in_the_order_given() {
        let tasks = [
            task(1, Progress::Doing, None),
            task(2, Progress::Todo, None),
            task(3, Progress::Doing, None),
            task(4, Progress::Todo, None),
        ];
        let board = board_in(&tasks, TODAY, &zone());
        assert_eq!(titles(&board.todo), ["t2", "t4"]);
        assert_eq!(titles(&board.doing), ["t1", "t3"]);
        assert!(board.done.is_empty());
    }

    #[test]
    fn done_has_today_and_the_six_days_before_and_the_most_recent_first() {
        let day = |back: i64| TODAY - jiff::Span::new().days(back);
        let tasks = [
            task(1, Progress::Todo, Some(at(day(6), 0))),
            task(2, Progress::Doing, Some(at(day(7), 23))),
            task(3, Progress::Todo, Some(at(TODAY, 23))),
            task(4, Progress::Todo, Some(at(day(3), 12))),
            task(5, Progress::Todo, Some(at(day(30), 12))),
            task(6, Progress::Todo, Some(at(TODAY, 8))),
        ];
        let board = board_in(&tasks, TODAY, &zone());
        // The 7th day back is out, the 6th is in, to the last minute of its day.
        assert_eq!(titles(&board.done), ["t3", "t6", "t4", "t1"]);
        assert!(board.todo.is_empty() && board.doing.is_empty());
    }

    #[test]
    fn the_day_is_the_local_one() {
        // 2026-12-30 01:00 at -03:00 is already the 30th there and still the 29th in UTC.
        let early = task(1, Progress::Todo, Some(at(TODAY, 1)));
        let tasks = [early];
        assert_eq!(board_in(&tasks, TODAY, &zone()).done.len(), 1);
        let utc = TimeZone::UTC;
        assert_eq!(board_in(&tasks, TODAY, &utc).done.len(), 1);
        // 2026-12-23 23:00 at -03:00 is the 24th in UTC: inside there, outside here.
        let edge = [task(2, Progress::Todo, Some(at(date(2026, 12, 23), 23)))];
        assert_eq!(board_in(&edge, TODAY, &zone()).done.len(), 0);
        assert_eq!(board_in(&edge, TODAY, &utc).done.len(), 1);
    }

    #[test]
    fn a_completion_in_the_future_or_out_of_range_is_left_out() {
        let tomorrow = date(2026, 12, 31);
        let tasks = [
            task(1, Progress::Todo, Some(at(tomorrow, 9))),
            task(2, Progress::Todo, Some(i64::MAX)),
        ];
        assert!(board_in(&tasks, TODAY, &zone()).done.is_empty());
    }

    #[test]
    fn a_completed_task_never_shows_in_the_pending_columns() {
        let tasks = [task(1, Progress::Doing, Some(at(TODAY, 9)))];
        let board = board_in(&tasks, TODAY, &zone());
        assert!(board.doing.is_empty() && board.todo.is_empty());
        assert_eq!(board.done.len(), 1);
    }
}
