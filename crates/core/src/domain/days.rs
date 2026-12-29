// SPDX-License-Identifier: GPL-3.0-or-later

//! How the pending tasks of a list are shared among the columns of the week view: the ones
//! that are late, the ones without a date and each day of a range. A task is in one place only;
//! those on days outside the range are counted so none looks lost.

use jiff::Span;

use crate::domain::dates::Date;
use crate::domain::task::Task;

pub struct Days<'a> {
    /// Due before today, in the order given.
    pub overdue: Vec<&'a Task>,
    pub undated: Vec<&'a Task>,
    /// One entry per day of the range, in order, with its tasks in the order given.
    pub days: Vec<(Date, Vec<&'a Task>)>,
    /// Tasks from today up to the day before the range.
    pub before: usize,
    /// Tasks after the last day of the range.
    pub after: usize,
}

/// `count` days from `first`, which is today or later. Completed tasks are left out.
pub fn days<'a>(
    tasks: impl IntoIterator<Item = &'a Task>,
    today: Date,
    first: Date,
    count: usize,
) -> Days<'a> {
    let count = count.max(1);
    let day_at = |at: usize| first.checked_add(Span::new().days(at as i64)).ok();
    let mut out = Days {
        overdue: Vec::new(),
        undated: Vec::new(),
        days: (0..count)
            .map_while(day_at)
            .map(|date| (date, Vec::new()))
            .collect(),
        before: 0,
        after: 0,
    };
    let last = out.days.last().map_or(first, |(date, _)| *date);
    for task in tasks.into_iter().filter(|t| t.completed_at.is_none()) {
        let Some(due) = task.due else {
            out.undated.push(task);
            continue;
        };
        if due.date < today {
            out.overdue.push(task);
        } else if due.date < first {
            out.before += 1;
        } else if due.date > last {
            out.after += 1;
        } else if let Some((_, day)) = out.days.iter_mut().find(|(date, _)| *date == due.date) {
            day.push(task);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use uuid::Uuid;

    use super::*;
    use crate::domain::task::{Due, Progress, TaskId};

    const TODAY: Date = date(2026, 12, 29);

    fn task(n: u128, due: Option<Date>, done: bool) -> Task {
        Task {
            id: TaskId(Uuid::from_u128(n)),
            title: format!("t{n}"),
            created_at: n as i64,
            completed_at: done.then_some(1),
            progress: Progress::Todo,
            note: String::new(),
            due: due.map(|date| Due { date, time: None }),
            urgent: false,
            important: false,
            group: None,
            position: n as i64,
            subtasks: Vec::new(),
            recurrence: None,
        }
    }

    fn names(tasks: &[&Task]) -> Vec<String> {
        tasks.iter().map(|t| t.title.clone()).collect()
    }

    #[test]
    fn each_pending_task_is_in_one_place() {
        let tasks = [
            task(1, Some(date(2026, 12, 24)), false),
            task(2, None, false),
            task(3, Some(TODAY), false),
            task(4, Some(date(2026, 12, 31)), false),
            task(5, Some(date(2027, 1, 1)), false),
            task(6, Some(date(2027, 1, 20)), false),
            task(7, Some(TODAY), false),
            task(8, Some(TODAY), true),
            task(9, None, true),
        ];
        let plan = days(&tasks, TODAY, TODAY, 3);
        assert_eq!(names(&plan.overdue), ["t1"]);
        assert_eq!(names(&plan.undated), ["t2"]);
        assert_eq!(plan.days.len(), 3);
        assert_eq!(plan.days[0].0, TODAY);
        assert_eq!(names(&plan.days[0].1), ["t3", "t7"]);
        assert!(plan.days[1].1.is_empty());
        assert_eq!(names(&plan.days[2].1), ["t4"]);
        assert_eq!((plan.before, plan.after), (0, 2));
        let shown: usize = plan.days.iter().map(|(_, d)| d.len()).sum();
        assert_eq!(shown + plan.overdue.len() + plan.undated.len(), 5);
        assert_eq!(shown + 1 + 1 + plan.before + plan.after, 7);
    }

    #[test]
    fn days_before_the_range_are_counted_and_late_ones_stay_late() {
        let tasks = [
            task(1, Some(date(2026, 12, 20)), false),
            task(2, Some(TODAY), false),
            task(3, Some(date(2026, 12, 30)), false),
            task(4, Some(date(2027, 1, 2)), false),
        ];
        let plan = days(&tasks, TODAY, date(2027, 1, 1), 2);
        assert_eq!(names(&plan.overdue), ["t1"]);
        assert_eq!(plan.before, 2);
        assert_eq!(names(&plan.days[1].1), ["t4"]);
        assert_eq!(plan.after, 0);
    }

    #[test]
    fn an_empty_list_has_empty_days_and_the_range_is_at_least_one_day() {
        let plan = days(&[] as &[Task], TODAY, TODAY, 0);
        assert_eq!(plan.days.len(), 1);
        assert!(plan.overdue.is_empty() && plan.undated.is_empty());
    }
}
