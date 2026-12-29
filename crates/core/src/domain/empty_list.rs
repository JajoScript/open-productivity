// SPDX-License-Identifier: GPL-3.0-or-later

//! What a list with nothing pending shows: how the module works, the end of the day's work,
//! a group that is up to date, or just rest. It decides and counts; drawing is not its job.

use jiff::tz::TimeZone;

use crate::domain::dates::Date;
use crate::domain::group::{Group, GroupId};
use crate::domain::task::Task;
use crate::domain::task_lists::{self, day_of, manual};

/// How many of the next tasks "what is next" lists.
pub const NEXT_TASKS: usize = 3;

/// The list that is on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListKind {
    Today,
    Inbox,
    Scheduled,
    All,
    /// A group with its subgroups.
    Group(GroupId),
}

#[derive(Debug, PartialEq, Eq)]
pub enum EmptyList<'a> {
    /// There is no task in the whole workspace, not even a completed one.
    FirstTask,
    /// Today has nothing pending and something was completed today.
    DoneToday {
        /// Completed today.
        done: usize,
        /// Of those, the ones that were due before today.
        overdue: usize,
        /// The pending tasks that come next, anywhere in the workspace.
        next: Vec<&'a Task>,
    },
    /// Another list or group has nothing pending and something of its own was completed today.
    Summit { done: usize },
    /// Nothing pending and nothing of this list completed today.
    Asleep,
}

/// What `list` shows when it has no pending task, or `None` if it has some. The day is the
/// local one of the computer.
pub fn empty_list<'a>(
    tasks: &'a [Task],
    groups: &[Group],
    list: ListKind,
    today: Date,
) -> Option<EmptyList<'a>> {
    empty_list_in(tasks, groups, list, today, &TimeZone::system())
}

fn empty_list_in<'a>(
    tasks: &'a [Task],
    groups: &[Group],
    list: ListKind,
    today: Date,
    zone: &TimeZone,
) -> Option<EmptyList<'a>> {
    let inside: Vec<Option<GroupId>> = match list {
        ListKind::Group(id) => std::iter::once(id)
            .chain(groups.iter().filter(|g| g.parent == Some(id)).map(|g| g.id))
            .map(Some)
            .collect(),
        _ => Vec::new(),
    };
    let is_of = |task: &Task| match list {
        ListKind::Today => true,
        ListKind::Inbox => task.group.is_none(),
        ListKind::Scheduled => task.due.is_some(),
        ListKind::All => true,
        ListKind::Group(_) => inside.contains(&task.group),
    };
    // Today lists what is due today or before; the others, what they hold.
    let pending_of = |task: &Task| match list {
        ListKind::Today => task.due.is_some_and(|due| due.date <= today),
        _ => is_of(task),
    };
    if tasks
        .iter()
        .any(|task| task.completed_at.is_none() && pending_of(task))
    {
        return None;
    }
    if tasks.is_empty() {
        return Some(EmptyList::FirstTask);
    }
    let done_today: Vec<&Task> = tasks
        .iter()
        .filter(|task| {
            is_of(task) && task.completed_at.and_then(|at| day_of(at, zone)) == Some(today)
        })
        .collect();
    if done_today.is_empty() {
        return Some(EmptyList::Asleep);
    }
    let done = done_today.len();
    if list != ListKind::Today {
        return Some(EmptyList::Summit { done });
    }
    let overdue = done_today
        .iter()
        .filter(|task| task.due.is_some_and(|due| due.date < today))
        .count();
    Some(EmptyList::DoneToday {
        done,
        overdue,
        next: next_tasks(tasks),
    })
}

/// The first pending tasks by date, and then the ones without a date in manual order.
fn next_tasks(tasks: &[Task]) -> Vec<&Task> {
    let mut dated: Vec<&Task> = task_lists::all(tasks)
        .into_iter()
        .filter(|task| task.due.is_some())
        .collect();
    dated.sort_by_key(|task| {
        let due = task.due.expect("filtered above");
        (due.date, due.time.is_none(), due.time, manual(task))
    });
    let mut undated: Vec<&Task> = task_lists::all(tasks)
        .into_iter()
        .filter(|task| task.due.is_none())
        .collect();
    undated.sort_by_key(|task| manual(task));
    dated.extend(undated);
    dated.truncate(NEXT_TASKS);
    dated
}

#[cfg(test)]
mod tests {
    use jiff::civil::{date, time};
    use jiff::tz::offset;
    use uuid::Uuid;

    use super::*;
    use crate::domain::recurrence::{Every, From, Recurrence};
    use crate::domain::task::{Due, Progress, TaskId};

    const TODAY: Date = date(2026, 12, 30);

    fn zone() -> TimeZone {
        // Three hours behind UTC, so the local day and the UTC one differ at some hours.
        TimeZone::fixed(offset(-3))
    }

    fn at(day: i8, hour: i8, minute: i8) -> i64 {
        let local = date(2026, 12, day).at(hour, minute, 0, 0);
        zone().to_timestamp(local).unwrap().as_millisecond()
    }

    fn task(n: u128, due: Option<Date>, group: Option<GroupId>) -> Task {
        Task {
            id: TaskId(Uuid::from_u128(n)),
            title: format!("task {n}"),
            created_at: n as i64,
            completed_at: None,
            progress: Progress::Todo,
            note: String::new(),
            due: due.map(|date| Due {
                date,
                time: Some(time(9, 0, 0, 0)),
            }),
            urgent: false,
            important: false,
            group,
            position: n as i64,
            subtasks: Vec::new(),
            recurrence: None,
        }
    }

    fn done(mut task: Task, completed_at: i64) -> Task {
        task.completed_at = Some(completed_at);
        task
    }

    fn group(n: u128, parent: Option<GroupId>) -> Group {
        Group {
            id: GroupId(Uuid::from_u128(n)),
            name: format!("group {n}"),
            parent,
            position: n as i64,
        }
    }

    fn decide<'a>(tasks: &'a [Task], groups: &[Group], list: ListKind) -> Option<EmptyList<'a>> {
        empty_list_in(tasks, groups, list, TODAY, &zone())
    }

    #[test]
    fn with_no_task_at_all_every_list_teaches() {
        let g = group(1, None);
        for list in [
            ListKind::Today,
            ListKind::Inbox,
            ListKind::Scheduled,
            ListKind::All,
            ListKind::Group(g.id),
        ] {
            assert_eq!(
                decide(&[], std::slice::from_ref(&g), list),
                Some(EmptyList::FirstTask)
            );
        }
    }

    #[test]
    fn a_completed_task_is_enough_to_stop_teaching() {
        let tasks = [done(task(1, None, None), at(1, 10, 0))];
        assert_eq!(
            decide(&tasks, &[], ListKind::Inbox),
            Some(EmptyList::Asleep)
        );
    }

    #[test]
    fn a_list_with_something_pending_shows_its_tasks() {
        let tasks = [
            task(1, Some(TODAY), None),
            done(task(2, None, None), at(30, 9, 0)),
        ];
        for list in [
            ListKind::Today,
            ListKind::Inbox,
            ListKind::Scheduled,
            ListKind::All,
        ] {
            assert_eq!(decide(&tasks, &[], list), None, "{list:?}");
        }
    }

    #[test]
    fn today_counts_what_was_done_and_what_came_late() {
        let tasks = [
            done(task(1, Some(TODAY), None), at(30, 9, 0)),
            done(task(2, Some(date(2026, 12, 29)), None), at(30, 9, 5)),
            done(task(3, None, None), at(30, 9, 10)),
            task(4, Some(date(2026, 12, 31)), None),
            task(5, None, None),
        ];
        let Some(EmptyList::DoneToday {
            done,
            overdue,
            next,
        }) = decide(&tasks, &[], ListKind::Today)
        else {
            panic!("today is done");
        };
        assert_eq!((done, overdue), (3, 1));
        // The dated one first, then the one without a date.
        assert_eq!(
            next.iter().map(|t| t.id).collect::<Vec<_>>(),
            [tasks[3].id, tasks[4].id]
        );
    }

    #[test]
    fn something_overdue_or_due_today_keeps_today_busy() {
        let late = [task(1, Some(date(2026, 12, 1)), None)];
        assert_eq!(decide(&late, &[], ListKind::Today), None);
        let tomorrow = [
            task(1, Some(date(2026, 12, 31)), None),
            done(task(2, None, None), at(30, 9, 0)),
        ];
        assert!(matches!(
            decide(&tomorrow, &[], ListKind::Today),
            Some(EmptyList::DoneToday { .. })
        ));
    }

    #[test]
    fn the_day_is_the_local_one_and_midnight_splits_it() {
        // 23:59 yesterday and 00:00 tomorrow are not today; 00:00 and 23:59 are.
        for (moment, counts) in [
            (at(29, 23, 59), false),
            (at(30, 0, 0), true),
            (at(30, 23, 59), true),
            (at(31, 0, 0), false),
            (i64::MAX, false),
        ] {
            let tasks = [done(task(1, None, None), moment)];
            let found = decide(&tasks, &[], ListKind::Today);
            assert_eq!(
                matches!(found, Some(EmptyList::DoneToday { .. })),
                counts,
                "{moment}"
            );
            if !counts {
                assert_eq!(found, Some(EmptyList::Asleep));
            }
        }
    }

    #[test]
    fn yesterdays_work_stops_counting_when_the_day_changes() {
        let tasks = [done(task(1, None, None), at(30, 18, 0))];
        let found = |today| empty_list_in(&tasks, &[], ListKind::Today, today, &zone());
        assert!(matches!(
            found(date(2026, 12, 30)),
            Some(EmptyList::DoneToday { done: 1, .. })
        ));
        assert_eq!(found(date(2026, 12, 31)), Some(EmptyList::Asleep));
    }

    #[test]
    fn a_next_occurrence_of_a_repeating_task_is_what_comes_next() {
        // Completing a repeating task leaves the next one pending, on another day.
        let mut next = task(2, Some(date(2026, 12, 31)), None);
        next.recurrence = Some(Recurrence {
            interval: 1,
            every: Every::Days,
            from: From::Due,
        });
        let tasks = [done(task(1, Some(TODAY), None), at(30, 9, 0)), next];
        let Some(EmptyList::DoneToday { next, .. }) = decide(&tasks, &[], ListKind::Today) else {
            panic!("today is done");
        };
        assert_eq!(next.len(), 1);
        assert_eq!(next[0].id, tasks[1].id);
    }

    #[test]
    fn other_lists_only_count_what_is_theirs() {
        let kitchen = group(1, None);
        let tasks = [
            done(task(1, None, Some(kitchen.id)), at(30, 9, 0)),
            task(2, None, None),
        ];
        let groups = [kitchen.clone()];
        // The group is done today; the inbox still has a task.
        assert_eq!(
            decide(&tasks, &groups, ListKind::Group(kitchen.id)),
            Some(EmptyList::Summit { done: 1 })
        );
        assert_eq!(decide(&tasks, &groups, ListKind::Inbox), None);
        // Nothing of the inbox was completed: it would sleep if it were empty.
        let tasks = [
            done(task(1, None, Some(kitchen.id)), at(30, 9, 0)),
            task(2, None, Some(kitchen.id)),
        ];
        assert_eq!(
            decide(&tasks, &groups, ListKind::Inbox),
            Some(EmptyList::Asleep)
        );
    }

    #[test]
    fn a_group_counts_its_subgroups_both_ways() {
        let home = group(1, None);
        let kitchen = group(2, Some(home.id));
        let groups = [home.clone(), kitchen.clone()];
        let tasks = [done(task(1, None, Some(kitchen.id)), at(30, 9, 0))];
        assert_eq!(
            decide(&tasks, &groups, ListKind::Group(home.id)),
            Some(EmptyList::Summit { done: 1 })
        );
        // A pending task of the subgroup is pending for the group.
        let tasks = [task(1, None, Some(kitchen.id))];
        assert_eq!(decide(&tasks, &groups, ListKind::Group(home.id)), None);
        // And the subgroup does not count the group's.
        let tasks = [done(task(1, None, Some(home.id)), at(30, 9, 0))];
        assert_eq!(
            decide(&tasks, &groups, ListKind::Group(kitchen.id)),
            Some(EmptyList::Asleep)
        );
    }

    #[test]
    fn scheduled_only_counts_what_has_a_date() {
        let tasks = [done(task(1, None, None), at(30, 9, 0)), task(2, None, None)];
        assert_eq!(
            decide(&tasks, &[], ListKind::Scheduled),
            Some(EmptyList::Asleep)
        );
        let tasks = [done(task(1, Some(date(2026, 12, 1)), None), at(30, 9, 0))];
        assert_eq!(
            decide(&tasks, &[], ListKind::Scheduled),
            Some(EmptyList::Summit { done: 1 })
        );
    }

    #[test]
    fn what_is_next_is_limited() {
        let mut tasks: Vec<Task> = (1..=6)
            .map(|n| task(n, Some(date(2026, 12, 31)), None))
            .collect();
        tasks.push(done(task(9, None, None), at(30, 9, 0)));
        let Some(EmptyList::DoneToday { next, .. }) = decide(&tasks, &[], ListKind::Today) else {
            panic!("today is done");
        };
        assert_eq!(next.len(), NEXT_TASKS);
    }
}
