// SPDX-License-Identifier: GPL-3.0-or-later

//! From where the pointer is to where what is dragged would land. Pure: the geometry comes
//! measured, in window space, and nothing here draws.

use open_productivity_core::{GroupId, TaskId};

/// Distance from the edge of a list, in pixels, where it starts to scroll by itself.
const EDGE_ZONE: f32 = 48.;
/// Speed at the very edge, in pixels per second.
const MAX_SPEED: f32 = 1200.;

/// Signed speed in px/s (negative scrolls up) for a pointer at `y` over a view from `top` to
/// `bottom`. Grows with the closeness to the edge.
pub fn autoscroll_velocity(y: f32, top: f32, bottom: f32) -> f32 {
    // In a short view the two zones must not meet.
    let zone = EDGE_ZONE.min((bottom - top) / 3.);
    if zone <= 0. {
        return 0.;
    }
    let depth = |d: f32| (d / zone).clamp(0., 1.);
    if y < top + zone {
        -MAX_SPEED * depth(top + zone - y)
    } else if y > bottom - zone {
        MAX_SPEED * depth(y - (bottom - zone))
    } else {
        0.
    }
}

/// A part of a list that tasks can be ordered in.
#[derive(Clone, Debug, PartialEq)]
pub struct Section<T = TaskId, G = GroupId> {
    /// The group of its tasks; `None` is the inbox.
    pub group: Option<G>,
    /// From its heading to the end of its rows.
    pub top: f32,
    pub bottom: f32,
    /// Its rows in order, each from its top to its bottom.
    pub rows: Vec<(T, f32, f32)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TaskPlace<G = GroupId> {
    pub group: Option<G>,
    /// Final place among the pending of the group, without counting the task that moves.
    pub index: usize,
    /// Where the line of the destination goes.
    pub line: f32,
}

/// Where a task would land in a list. `sections` go from top to bottom, and `slack` is how
/// far past one it still counts. `None` where there is nowhere to drop it, or where dropping
/// it would change nothing.
pub fn task_place<T: Copy + PartialEq, G: Copy>(
    sections: &[Section<T, G>],
    moved: T,
    y: f32,
    slack: f32,
) -> Option<TaskPlace<G>> {
    let at = sections
        .iter()
        .rposition(|section| y >= section.top)
        .unwrap_or(0);
    let section = sections.get(at)?;
    if y < section.top - slack || y > section.bottom + slack {
        return None;
    }
    // Above the middle of a row is before it.
    let gap = section
        .rows
        .iter()
        .position(|&(_, top, bottom)| y < (top + bottom) / 2.)
        .unwrap_or(section.rows.len());
    let own = section.rows.iter().position(|&(id, ..)| id == moved);
    // Its own place is counted without it.
    let index = gap - usize::from(own.is_some_and(|own| own < gap));
    if own == Some(index) {
        return None;
    }
    let line = match section.rows.get(gap) {
        Some(&(_, top, _)) => top,
        None => section.rows.last().map_or(section.bottom, |&(.., end)| end),
    };
    Some(TaskPlace {
        group: section.group,
        index,
        line,
    })
}

/// A row of the tree of groups.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TreeRow<G = GroupId> {
    pub id: G,
    pub parent: Option<G>,
    pub top: f32,
    pub bottom: f32,
}

/// What is dragged out of the tree, and what of the whole tree matters to place it.
#[derive(Clone, Debug)]
pub struct Moving<G = GroupId> {
    pub id: G,
    /// Every group, shown or not, with its parent, each level in its order.
    pub groups: Vec<(G, Option<G>)>,
}

impl<G: Copy + PartialEq> Moving<G> {
    fn parent_of(&self, id: G) -> Option<G> {
        self.groups
            .iter()
            .find(|(other, _)| *other == id)
            .and_then(|(_, parent)| *parent)
    }

    fn has_subgroups(&self) -> bool {
        self.groups
            .iter()
            .any(|(_, parent)| *parent == Some(self.id))
    }

    /// The groups under `parent`, without the one that moves.
    fn siblings(&self, parent: Option<G>) -> impl Iterator<Item = G> + '_ {
        self.groups
            .iter()
            .filter(move |(id, other)| *other == parent && *id != self.id)
            .map(|(id, _)| *id)
    }

    fn index_of(&self, parent: Option<G>, id: G) -> usize {
        self.siblings(parent).take_while(|&o| o != id).count()
    }

    /// Whether it is already at `index` under `parent`.
    fn is_there(&self, parent: Option<G>, index: usize) -> bool {
        parent == self.parent_of(self.id)
            && index
                == self
                    .groups
                    .iter()
                    .filter(|(_, other)| *other == parent)
                    .take_while(|(id, _)| *id != self.id)
                    .count()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GroupMark<G = GroupId> {
    /// A line at a height, indented as a subgroup or not.
    Line { y: f32, nested: bool },
    /// The row of the group it goes into.
    Into(G),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroupPlace<G = GroupId> {
    pub parent: Option<G>,
    /// Among its new siblings, without counting the group that moves.
    pub index: usize,
    pub mark: GroupMark<G>,
}

/// Where a group would land. `rows` are those of the tree as drawn, `end` how far under it
/// still counts, and `nested_x` where the indent of a subgroup starts.
pub fn group_place<G: Copy + PartialEq>(
    rows: &[TreeRow<G>],
    moving: &Moving<G>,
    x: f32,
    y: f32,
    end: f32,
    nested_x: f32,
) -> Option<GroupPlace<G>> {
    let first = rows.first()?;
    let last = rows.last()?;
    if y < first.top || y > end {
        return None;
    }
    let place = |parent, index, mark| {
        (!moving.is_there(parent, index)).then_some(GroupPlace {
            parent,
            index,
            mark,
        })
    };
    let line = |y, parent: Option<G>, index| {
        place(
            parent,
            index,
            GroupMark::Line {
                y,
                nested: parent.is_some(),
            },
        )
    };
    if y >= last.bottom {
        return line(last.bottom, None, moving.siblings(None).count());
    }
    // What is between two rows belongs to the one over it.
    let row = rows.iter().rfind(|row| y >= row.top)?;
    // Onto itself or into what hangs from it there is nowhere to go.
    if row.id == moving.id || row.parent == Some(moving.id) {
        return None;
    }
    let nested = row.parent.is_some();
    let deep = moving.has_subgroups();
    let third = (row.bottom - row.top) / 3.;
    if y < row.top + third {
        if nested && deep {
            return None;
        }
        return line(row.top, row.parent, moving.index_of(row.parent, row.id));
    }
    if y <= row.bottom - third {
        if nested || deep || moving.parent_of(moving.id) == Some(row.id) {
            return None;
        }
        return place(
            Some(row.id),
            moving.siblings(Some(row.id)).count(),
            GroupMark::Into(row.id),
        );
    }
    // After the row.
    let shown_under = |id: G| {
        rows.iter()
            .rfind(|other| other.parent == Some(id) && other.id != moving.id)
    };
    match row.parent {
        None => match shown_under(row.id) {
            // Under an open group, the first of its subgroups.
            Some(_) if !deep => line(row.bottom, Some(row.id), 0),
            under => line(
                under.map_or(row.bottom, |under| under.bottom),
                None,
                moving.index_of(None, row.id) + 1,
            ),
        },
        Some(parent) => {
            let is_last = moving.siblings(Some(parent)).last() == Some(row.id);
            // After the last one, how far right the pointer is says the level.
            if is_last && (x < nested_x || deep) {
                line(row.bottom, None, moving.index_of(None, parent) + 1)
            } else if deep {
                None
            } else {
                line(
                    row.bottom,
                    Some(parent),
                    moving.index_of(Some(parent), row.id) + 1,
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rows of 40 from `top`, under a heading of 20.
    fn section(of: Option<u32>, top: f32, tasks: &[u32]) -> Section<u32, u32> {
        let rows: Vec<_> = tasks
            .iter()
            .enumerate()
            .map(|(i, &n)| {
                let at = top + 20. + 40. * i as f32;
                (n, at, at + 40.)
            })
            .collect();
        Section {
            group: of,
            top,
            bottom: top + 20. + 40. * tasks.len() as f32,
            rows,
        }
    }

    fn place(
        sections: &[Section<u32, u32>],
        moved: u32,
        y: f32,
    ) -> Option<(Option<u32>, usize, f32)> {
        task_place(sections, moved, y, 16.).map(|at| (at.group, at.index, at.line))
    }

    #[test]
    fn a_task_goes_before_or_after_the_row_under_it() {
        let list = [section(None, 0., &[1, 2, 3, 4])];
        // Upwards: before the first.
        assert_eq!(place(&list, 3, 25.), Some((None, 0, 20.)));
        // Downwards one is taken off, as it leaves its place.
        assert_eq!(place(&list, 1, 135.), Some((None, 2, 140.)));
        assert_eq!(place(&list, 1, 170.), Some((None, 3, 180.)));
        // Next to itself nothing would change.
        assert_eq!(place(&list, 2, 65.), None);
        assert_eq!(place(&list, 2, 95.), None);
        assert_eq!(place(&list, 2, 105.), None);
    }

    #[test]
    fn a_task_changes_of_section_and_the_empty_ones_take_it() {
        let sections = [
            section(None, 0., &[1, 2]),
            section(Some(1), 120., &[]),
            section(Some(2), 160., &[3]),
        ];
        assert_eq!(place(&sections, 1, 130.), Some((Some(1), 0, 140.)));
        assert_eq!(place(&sections, 1, 185.), Some((Some(2), 0, 180.)));
        assert_eq!(place(&sections, 1, 215.), Some((Some(2), 1, 220.)));
        // Past the last one there is a little room, and then nothing.
        assert_eq!(place(&sections, 1, 230.), Some((Some(2), 1, 220.)));
        assert_eq!(place(&sections, 1, 240.), None);
        assert_eq!(place(&sections, 1, -30.), None);
        assert_eq!(place(&[], 1, 10.), None);
    }

    /// Hogar(1) with Cocina(2) and Oficina(3), Universidad(4), and Viajes(5); rows of 30.
    /// Each group with its parent.
    type Parents = Vec<(u32, Option<u32>)>;

    fn tree() -> (Vec<TreeRow<u32>>, Parents) {
        let groups = vec![(1, None), (4, None), (5, None), (2, Some(1)), (3, Some(1))];
        let rows = [1, 2, 3, 4, 5]
            .iter()
            .enumerate()
            .map(|(i, &n)| TreeRow {
                id: n,
                parent: (n == 2 || n == 3).then_some(1),
                top: 30. * i as f32,
                bottom: 30. * (i + 1) as f32,
            })
            .collect();
        (rows, groups)
    }

    fn drop_group(moved: u32, x: f32, y: f32) -> Option<(Option<u32>, usize, GroupMark<u32>)> {
        let (rows, groups) = tree();
        let moving = Moving { id: moved, groups };
        group_place(&rows, &moving, x, y, 300., 30.).map(|p| (p.parent, p.index, p.mark))
    }

    fn line(y: f32, nested: bool) -> GroupMark<u32> {
        GroupMark::Line { y, nested }
    }

    #[test]
    fn a_group_goes_before_after_or_into_another() {
        let home = Some(1);
        // Top, middle and bottom thirds of Universidad (90..120).
        assert_eq!(drop_group(5, 50., 95.), Some((None, 1, line(90., false))));
        assert_eq!(
            drop_group(5, 50., 105.),
            Some((Some(4), 0, GroupMark::Into(4)))
        );
        assert_eq!(drop_group(1, 50., 115.), Some((None, 1, line(120., false))));
        // Between subgroups, and as the first of an open group.
        assert_eq!(drop_group(5, 50., 65.), Some((home, 1, line(60., true))));
        assert_eq!(drop_group(5, 50., 25.), Some((home, 0, line(30., true))));
        // Into a group that has subgroups: at their end.
        assert_eq!(drop_group(5, 50., 15.), Some((home, 2, GroupMark::Into(1))));
    }

    #[test]
    fn after_the_last_subgroup_the_pointer_says_the_level() {
        let home = Some(1);
        assert_eq!(drop_group(5, 40., 85.), Some((home, 2, line(90., true))));
        assert_eq!(drop_group(5, 20., 85.), Some((None, 1, line(90., false))));
        // Oficina, the last, out of Hogar after Cocina's row: Cocina is then the last.
        assert_eq!(drop_group(3, 20., 55.), Some((None, 1, line(60., false))));
        assert_eq!(drop_group(3, 40., 55.), None);
        // Under the tree: the end of the top level.
        assert_eq!(drop_group(2, 50., 200.), Some((None, 3, line(150., false))));
        assert_eq!(drop_group(5, 50., 200.), None);
        assert_eq!(drop_group(2, 50., 400.), None);
        assert_eq!(drop_group(2, 50., -5.), None);
    }

    #[test]
    fn where_it_cannot_go_and_where_it_already_is_have_no_place() {
        // Hogar has subgroups: it only moves in the top level.
        assert_eq!(drop_group(1, 50., 105.), None);
        assert_eq!(drop_group(1, 50., 45.), None);
        assert_eq!(drop_group(1, 50., 15.), None);
        assert_eq!(drop_group(1, 50., 135.), None);
        assert_eq!(drop_group(1, 50., 145.), Some((None, 2, line(150., false))));
        // Nothing goes into a subgroup.
        assert_eq!(drop_group(5, 50., 45.), None);
        // Into its own parent, or right where it is.
        assert_eq!(drop_group(2, 50., 15.), None);
        assert_eq!(drop_group(2, 50., 65.), None);
        assert_eq!(drop_group(4, 50., 125.), None);
    }
}
