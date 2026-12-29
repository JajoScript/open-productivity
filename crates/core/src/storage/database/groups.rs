// SPDX-License-Identifier: GPL-3.0-or-later

//! Groups of tasks.

use super::Database;
use crate::domain::group::{
    Group, GroupError, GroupId, check_name, children, find_group, group_name,
};
use crate::storage::{group, task};

impl Database {
    /// The groups that are not deleted, by parent (the top level first) and then position.
    pub fn groups(&self) -> Result<Vec<Group>, rusqlite::Error> {
        group::list(&self.conn)
    }

    /// Trims the name and puts the group after its siblings.
    pub fn add_group(&mut self, name: &str, parent: Option<GroupId>) -> Result<Group, GroupError> {
        let name = group_name(name)?;
        self.try_apply(|tx| {
            let groups = group::list(tx)?;
            if let Some(parent) = parent {
                let parent = find_group(&groups, parent)?;
                if parent.parent.is_some() {
                    return Err(GroupError::TooDeep);
                }
            }
            check_name(&groups, name, parent, None)?;
            Ok((group::insert(tx, &groups, name, parent)?, true))
        })
    }

    /// Saving the name it already has is not a change.
    pub fn rename_group(&mut self, id: GroupId, name: &str) -> Result<Group, GroupError> {
        let name = group_name(name)?;
        self.try_apply(|tx| {
            let groups = group::list(tx)?;
            let mut renamed = find_group(&groups, id)?.clone();
            if renamed.name == name {
                return Ok((renamed, false));
            }
            check_name(&groups, name, renamed.parent, Some(id))?;
            group::write_name(tx, id, name)?;
            renamed.name = name.to_string();
            Ok((renamed, true))
        })
    }

    /// Moves a group under `parent` (`None`: the top level), where it ends up at `index`
    /// among its new siblings, itself not counted; past the last one puts it at the end.
    /// Leaving it where it is is not a change.
    pub fn move_group(
        &mut self,
        id: GroupId,
        parent: Option<GroupId>,
        index: usize,
    ) -> Result<(), GroupError> {
        self.try_apply(|tx| {
            let groups = group::list(tx)?;
            let moved = find_group(&groups, id)?;
            let same = moved.parent == parent;
            if let Some(to) = parent {
                if to == id || find_group(&groups, to)?.parent.is_some() {
                    return Err(GroupError::TooDeep);
                }
                if groups.iter().any(|g| g.parent == Some(id)) {
                    return Err(GroupError::HasSubgroups);
                }
            }
            if !same {
                check_name(&groups, &moved.name, parent, Some(id))?;
            }
            let mut siblings = children(&groups, parent);
            let before = siblings.iter().position(|g| *g == id);
            siblings.retain(|g| *g != id);
            let index = index.min(siblings.len());
            if before == Some(index) {
                return Ok(((), false));
            }
            siblings.insert(index, id);
            group::place(tx, &siblings, parent)?;
            if !same {
                let mut left = children(&groups, moved.parent);
                left.retain(|g| *g != id);
                group::place(tx, &left, moved.parent)?;
            }
            Ok(((), true))
        })
    }

    /// Marks the group and its subgroups as deleted. No task is deleted: theirs go to the
    /// end of the inbox, the group's own first and then each subgroup's, in their order.
    pub fn delete_group(&mut self, id: GroupId) -> Result<(), GroupError> {
        self.try_apply(|tx| {
            let groups = group::list(tx)?;
            let parent = find_group(&groups, id)?.parent;
            let mut inbox = task::in_group(tx, None)?;
            for gone in std::iter::once(id).chain(children(&groups, Some(id))) {
                inbox.extend(task::in_group(tx, Some(gone))?);
                task::release_deleted(tx, gone)?;
                group::mark_deleted(tx, gone)?;
            }
            task::place(tx, &inbox, None)?;
            let mut left = children(&groups, parent);
            left.retain(|g| *g != id);
            group::place(tx, &left, parent)?;
            Ok(((), true))
        })
    }
}
