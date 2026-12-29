// SPDX-License-Identifier: GPL-3.0-or-later

//! Which task goes in each list, and in what order. They take what `Database::tasks` and
//! `Database::groups` return.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use jiff::Timestamp;
use jiff::tz::TimeZone;

use crate::domain::dates::Date;
use crate::domain::group::{Group, GroupId};
use crate::domain::task::{Task, TaskId};

pub struct TodayList<'a> {
    /// Pending, from the oldest date to the newest.
    pub overdue: Vec<&'a Task>,
    /// Pending: those with a time first, by time; then the rest. Ties
    /// are in manual order.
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
pub(crate) fn day_of(millis: i64, zone: &TimeZone) -> Option<Date> {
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
            (time.is_none(), time, manual(t))
        });
    }
    days.into_iter().collect()
}

/// The manual order. Positions repeat between groups, and then the older task goes first.
pub(crate) fn manual(task: &Task) -> (i64, i64, TaskId) {
    (task.position, task.created_at, task.id)
}

/// The pending tasks of a group (`None`: the inbox), in manual order.
fn pending_of(tasks: &[Task], group: Option<GroupId>) -> Vec<&Task> {
    let mut found = all(tasks);
    found.retain(|t| t.group == group);
    found.sort_by_key(|t| manual(t));
    found
}

/// The pending tasks without a group, in manual order.
pub fn inbox(tasks: &[Task]) -> Vec<&Task> {
    pending_of(tasks, None)
}

pub struct GroupList<'a> {
    /// The pending tasks of the group itself.
    pub tasks: Vec<&'a Task>,
    /// Every subgroup in order, with or without pending tasks.
    pub subgroups: Vec<(&'a Group, Vec<&'a Task>)>,
}

pub fn group_list<'a>(tasks: &'a [Task], groups: &'a [Group], id: GroupId) -> GroupList<'a> {
    GroupList {
        tasks: pending_of(tasks, Some(id)),
        subgroups: subgroups(groups, Some(id))
            .map(|g| (g, pending_of(tasks, Some(g.id))))
            .collect(),
    }
}

/// The pending tasks of each container: the inbox (`None`) first, then every group followed
/// by its subgroups. The ones without pending tasks are left out.
pub fn all_by_group<'a>(
    tasks: &'a [Task],
    groups: &'a [Group],
) -> Vec<(Option<&'a Group>, Vec<&'a Task>)> {
    let mut sections = vec![(None, inbox(tasks))];
    for top in subgroups(groups, None) {
        for group in std::iter::once(top).chain(subgroups(groups, Some(top.id))) {
            sections.push((Some(group), pending_of(tasks, Some(group.id))));
        }
    }
    sections.retain(|(_, tasks)| !tasks.is_empty());
    sections
}

/// The groups right under `parent`, in order, as `Database::groups` gives them.
fn subgroups(groups: &[Group], parent: Option<GroupId>) -> impl Iterator<Item = &Group> {
    groups.iter().filter(move |g| g.parent == parent)
}

/// Every pending task, in the order given.
pub fn all(tasks: &[Task]) -> Vec<&Task> {
    tasks.iter().filter(|t| t.completed_at.is_none()).collect()
}

/// How many pending tasks there are and how they are spread over the days: what Home shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    /// Every pending task; the same number as the list "All".
    pub pending: usize,
    /// Due today and on each of the six days after it.
    pub next_days: [usize; 7],
    /// Due after those seven days.
    pub later: usize,
    pub undated: usize,
    pub overdue: Overdue,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Overdue {
    pub total: usize,
    /// The date of the oldest overdue task.
    pub oldest: Option<Date>,
    /// Due yesterday.
    pub since_yesterday: usize,
    /// Due from 2 to 7 days ago.
    pub week: usize,
    /// Due more than 7 days ago.
    pub older: usize,
}

/// The pending tasks counted by when they are due. `pending` is the sum of `next_days`,
/// `later`, `undated` and `overdue.total`.
pub fn summary(tasks: &[Task], today: Date) -> Summary {
    let mut found = Summary::default();
    for task in all(tasks) {
        found.pending += 1;
        let Some(due) = task.due else {
            found.undated += 1;
            continue;
        };
        // Whole days from today; a date at the end of the calendar still fits.
        let ahead = today
            .until((jiff::Unit::Day, due.date))
            .map_or(0, |span| i64::from(span.get_days()));
        match ahead {
            0..=6 => found.next_days[ahead as usize] += 1,
            7.. => found.later += 1,
            _ => {
                let overdue = &mut found.overdue;
                overdue.total += 1;
                overdue.oldest = Some(overdue.oldest.map_or(due.date, |d| d.min(due.date)));
                match -ahead {
                    1 => overdue.since_yesterday += 1,
                    2..=7 => overdue.week += 1,
                    _ => overdue.older += 1,
                }
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use jiff::civil::{date, time};
    use jiff::tz::offset;
    use uuid::Uuid;

    use super::*;
    use crate::domain::task::{Due, Progress};

    const TODAY: Date = date(2026, 12, 30);

    fn task(title: &str, created_at: i64, due: Option<(Date, Option<i8>)>) -> Task {
        Task {
            id: TaskId(Uuid::from_u128(created_at as u128)),
            title: title.into(),
            created_at,
            completed_at: None,
            progress: Progress::Todo,
            note: String::new(),
            due: due.map(|(date, hour)| Due {
                date,
                time: hour.map(|h| time(h, 0, 0, 0)),
            }),
            urgent: false,
            important: false,
            group: None,
            position: created_at,
            subtasks: Vec::new(),
            recurrence: None,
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
        tasks[0].position = 0;
        tasks[1].position = 0;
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

    fn group(n: u128, parent: Option<u128>, position: i64) -> Group {
        Group {
            id: GroupId(Uuid::from_u128(n)),
            name: format!("g{n}"),
            parent: parent.map(|p| GroupId(Uuid::from_u128(p))),
            position,
        }
    }

    fn placed(title: &str, created_at: i64, group: Option<u128>, position: i64) -> Task {
        Task {
            group: group.map(|g| GroupId(Uuid::from_u128(g))),
            position,
            ..task(title, created_at, None)
        }
    }

    /// As `Database::groups` gives them: the top level, then the subgroups by parent. Group 2
    /// goes before group 1, which has two subgroups and no task of its own.
    fn tree() -> Vec<Group> {
        vec![
            group(2, None, 0),
            group(1, None, 1),
            group(4, Some(1), 0),
            group(3, Some(1), 1),
        ]
    }

    fn in_groups() -> Vec<Task> {
        let mut tasks = vec![
            placed("inbox second", 1, None, 1),
            placed("in 3", 2, Some(3), 0),
            placed("inbox first", 3, None, 0),
            placed("in 2, second", 4, Some(2), 1),
            placed("in 2, first", 5, Some(2), 0),
            placed("done", 6, Some(2), 2),
        ];
        tasks[5].completed_at = Some(0);
        tasks
    }

    #[test]
    fn inbox_has_no_grouped_task_and_is_in_manual_order() {
        assert_eq!(
            titles(&inbox(&in_groups())),
            ["inbox first", "inbox second"]
        );
    }

    #[test]
    fn a_group_lists_its_own_tasks_and_each_subgroup() {
        let (tasks, groups) = (in_groups(), tree());
        let list = group_list(&tasks, &groups, groups[0].id);
        assert_eq!(titles(&list.tasks), ["in 2, first", "in 2, second"]);
        assert!(list.subgroups.is_empty());

        let list = group_list(&tasks, &groups, groups[1].id);
        assert!(list.tasks.is_empty());
        let shown: Vec<_> = list
            .subgroups
            .iter()
            .map(|(g, t)| (g.name.as_str(), titles(t)))
            .collect();
        assert_eq!(shown, [("g4", vec![]), ("g3", vec!["in 3"])]);
    }

    #[test]
    fn all_by_group_goes_through_the_inbox_and_then_the_tree() {
        let (tasks, groups) = (in_groups(), tree());
        let shown: Vec<_> = all_by_group(&tasks, &groups)
            .iter()
            .map(|(g, t)| (g.map(|g| g.name.as_str()), titles(t)))
            .collect();
        assert_eq!(
            shown,
            [
                (None, vec!["inbox first", "inbox second"]),
                (Some("g2"), vec!["in 2, first", "in 2, second"]),
                (Some("g3"), vec!["in 3"]),
            ]
        );
    }

    #[test]
    fn the_same_date_and_time_is_in_manual_order() {
        let mut tasks = vec![
            task("older", 1, Some((TODAY, None))),
            task("newer", 2, Some((TODAY, None))),
        ];
        tasks[0].position = 5;
        assert_eq!(titles(&today_list(&tasks, TODAY).today), ["newer", "older"]);
        assert_eq!(titles(&scheduled(&tasks, TODAY)[0].1), ["newer", "older"]);
    }

    fn due_on(n: i64, date: Date) -> Task {
        task(&format!("t{n}"), n, Some((date, None)))
    }

    #[test]
    fn summary_of_no_tasks_is_all_zeros() {
        assert_eq!(summary(&[], TODAY), Summary::default());
    }

    #[test]
    fn summary_sums_to_the_pending_of_all() {
        let tasks = sample();
        let found = summary(&tasks, TODAY);
        assert_eq!(found.pending, all(&tasks).len());
        assert_eq!(found.pending, 10);
        let spread: usize = found.next_days.iter().sum::<usize>()
            + found.later
            + found.undated
            + found.overdue.total;
        assert_eq!(spread, found.pending);
        assert_eq!(found.next_days, [5, 1, 0, 0, 0, 0, 0]);
        assert_eq!(found.undated, 1);
        assert_eq!(found.later, 0);
        assert_eq!(found.overdue.total, 3);
        assert_eq!(found.overdue.oldest, Some(date(2026, 12, 1)));
        assert_eq!(found.overdue.since_yesterday, 2);
        assert_eq!(found.overdue.week, 0);
        assert_eq!(found.overdue.older, 1);
    }

    #[test]
    fn summary_ignores_the_completed() {
        let mut tasks = vec![due_on(1, TODAY), due_on(2, date(2026, 12, 1))];
        tasks[0].completed_at = Some(5);
        tasks[1].completed_at = Some(5);
        assert_eq!(summary(&tasks, TODAY), Summary::default());
    }

    #[test]
    fn summary_day_limits_fall_in_the_right_bucket() {
        let day = |offset: i64| TODAY.checked_add(jiff::Span::new().days(offset)).unwrap();
        let tasks: Vec<Task> = [-9, -8, -7, -2, -1, 0, 6, 7, 8]
            .iter()
            .enumerate()
            .map(|(n, offset)| due_on(n as i64 + 1, day(*offset)))
            .collect();
        let found = summary(&tasks, TODAY);
        assert_eq!(found.overdue.older, 2, "9 and 8 days ago");
        assert_eq!(found.overdue.week, 2, "7 and 2 days ago");
        assert_eq!(found.overdue.since_yesterday, 1);
        assert_eq!(found.next_days, [1, 0, 0, 0, 0, 0, 1], "today and +6");
        assert_eq!(found.later, 2, "+7 and +8");
        assert_eq!(found.overdue.oldest, Some(day(-9)));
    }

    #[test]
    fn summary_the_week_changes_with_the_day() {
        let tasks = vec![due_on(1, date(2026, 12, 31))];
        assert_eq!(summary(&tasks, date(2026, 12, 30)).next_days[1], 1);
        assert_eq!(summary(&tasks, date(2026, 12, 31)).next_days[0], 1);
        assert_eq!(summary(&tasks, date(2027, 1, 1)).overdue.since_yesterday, 1);
    }

    #[test]
    fn summary_survives_dates_at_the_ends_of_the_calendar() {
        let tasks = vec![
            due_on(1, date(9999, 12, 31)),
            due_on(2, date(-9999, 1, 1)),
            due_on(3, date(1, 1, 1)),
        ];
        let found = summary(&tasks, TODAY);
        assert_eq!(found.later, 1);
        assert_eq!(found.overdue.older, 2);
        assert_eq!(found.overdue.oldest, Some(date(-9999, 1, 1)));
        let far = summary(&tasks, date(9999, 12, 31));
        assert_eq!(far.next_days[0], 1);
        assert_eq!(far.pending, 3);
    }
}
