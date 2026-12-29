// SPDX-License-Identifier: GPL-3.0-or-later

//! The four quadrants of the Eisenhower matrix: which one a task is in follows from its two
//! marks, urgent and important.

use crate::domain::task::Task;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Quadrant {
    /// Urgent and important.
    Do,
    /// Important, not urgent.
    Plan,
    /// Urgent, not important.
    Delegate,
    /// Neither.
    Later,
}

impl Quadrant {
    /// In the order they are shown: left to right, top to bottom.
    pub const ALL: [Quadrant; 4] = [
        Quadrant::Do,
        Quadrant::Plan,
        Quadrant::Delegate,
        Quadrant::Later,
    ];

    pub fn of(urgent: bool, important: bool) -> Quadrant {
        match (urgent, important) {
            (true, true) => Quadrant::Do,
            (false, true) => Quadrant::Plan,
            (true, false) => Quadrant::Delegate,
            (false, false) => Quadrant::Later,
        }
    }

    pub fn of_task(task: &Task) -> Quadrant {
        Quadrant::of(task.urgent, task.important)
    }

    /// `(urgent, important)`: the marks a task has in this quadrant.
    pub fn marks(self) -> (bool, bool) {
        match self {
            Quadrant::Do => (true, true),
            Quadrant::Plan => (false, true),
            Quadrant::Delegate => (true, false),
            Quadrant::Later => (false, false),
        }
    }

    /// The place in `ALL`.
    pub fn index(self) -> usize {
        match self {
            Quadrant::Do => 0,
            Quadrant::Plan => 1,
            Quadrant::Delegate => 2,
            Quadrant::Later => 3,
        }
    }
}

/// Deals the pending tasks among the quadrants, in the order of `ALL` and each in the order
/// it was given. Completed ones are left out.
pub fn quadrants<'a>(tasks: impl IntoIterator<Item = &'a Task>) -> [Vec<&'a Task>; 4] {
    let mut dealt: [Vec<&Task>; 4] = Default::default();
    for task in tasks.into_iter().filter(|t| t.completed_at.is_none()) {
        dealt[Quadrant::of_task(task).index()].push(task);
    }
    dealt
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::task::TaskId;

    fn task(title: &str, urgent: bool, important: bool, done: bool) -> Task {
        Task {
            id: TaskId(uuid::Uuid::now_v7()),
            title: title.into(),
            created_at: 0,
            completed_at: done.then_some(1),
            progress: crate::domain::task::Progress::Todo,
            note: String::new(),
            due: None,
            urgent,
            important,
            group: None,
            position: 0,
            subtasks: Vec::new(),
            recurrence: None,
        }
    }

    #[test]
    fn marks_and_quadrants_agree() {
        for quadrant in Quadrant::ALL {
            let (urgent, important) = quadrant.marks();
            assert_eq!(Quadrant::of(urgent, important), quadrant);
            assert_eq!(Quadrant::ALL[quadrant.index()], quadrant);
        }
    }

    #[test]
    fn every_pending_task_is_in_exactly_one_quadrant_in_its_order() {
        let tasks = [
            task("a", true, true, false),
            task("b", false, false, false),
            task("c", false, true, false),
            task("d", true, false, false),
            task("e", true, true, false),
            task("f", false, false, true),
            task("g", true, true, true),
        ];
        let dealt = quadrants(&tasks);
        let titles = |q: Quadrant| -> Vec<&str> {
            dealt[q.index()].iter().map(|t| t.title.as_str()).collect()
        };
        assert_eq!(titles(Quadrant::Do), ["a", "e"]);
        assert_eq!(titles(Quadrant::Plan), ["c"]);
        assert_eq!(titles(Quadrant::Delegate), ["d"]);
        assert_eq!(titles(Quadrant::Later), ["b"]);
        assert_eq!(dealt.iter().map(Vec::len).sum::<usize>(), 5);
    }

    #[test]
    fn no_tasks_gives_four_empty_quadrants() {
        assert!(quadrants(&[]).iter().all(Vec::is_empty));
    }
}
