// SPDX-License-Identifier: GPL-3.0-or-later

//! Groups of tasks, in two levels, and what makes a group or a move acceptable.

use std::fmt;

use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GroupId(pub(crate) Uuid);

impl fmt::Display for GroupId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub id: GroupId,
    pub name: String,
    /// `None` at the top level.
    pub parent: Option<GroupId>,
    /// Among the groups with the same parent.
    pub position: i64,
}

#[derive(Debug)]
pub enum GroupError {
    EmptyName,
    /// Another group with the same parent has that name, whatever its case.
    DuplicateName,
    /// There are only two levels, and a group cannot be its own parent.
    TooDeep,
    /// A group with subgroups cannot go under another.
    HasSubgroups,
    /// There is no such group, or it was deleted.
    NotFound,
    Sqlite(rusqlite::Error),
}

impl fmt::Display for GroupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyName => write!(f, "the group has no name"),
            Self::DuplicateName => write!(f, "there is already a group with that name"),
            Self::TooDeep => write!(f, "a subgroup cannot have subgroups"),
            Self::HasSubgroups => write!(f, "a group with subgroups cannot go under another"),
            Self::NotFound => write!(f, "the group does not exist"),
            Self::Sqlite(e) => write!(f, "database error: {e}"),
        }
    }
}

impl std::error::Error for GroupError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Sqlite(e) => Some(e),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for GroupError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Sqlite(e)
    }
}

/// Refuses `name` if a group under `parent`, other than `except`, already has it.
pub(crate) fn check_name(
    groups: &[Group],
    name: &str,
    parent: Option<GroupId>,
    except: Option<GroupId>,
) -> Result<(), GroupError> {
    let name = name.to_lowercase();
    let taken = groups
        .iter()
        .any(|g| g.parent == parent && Some(g.id) != except && g.name.to_lowercase() == name);
    if taken {
        Err(GroupError::DuplicateName)
    } else {
        Ok(())
    }
}

/// The position after the last of the groups under `parent`.
pub(crate) fn next_position(groups: &[Group], parent: Option<GroupId>) -> i64 {
    let last = groups
        .iter()
        .filter(|g| g.parent == parent)
        .map(|g| g.position)
        .max();
    last.map_or(0, |p| p + 1)
}

/// The name trimmed; an empty one is refused.
pub(crate) fn group_name(name: &str) -> Result<&str, GroupError> {
    match name.trim() {
        "" => Err(GroupError::EmptyName),
        name => Ok(name),
    }
}

pub(crate) fn find_group(groups: &[Group], id: GroupId) -> Result<&Group, GroupError> {
    groups
        .iter()
        .find(|g| g.id == id)
        .ok_or(GroupError::NotFound)
}

/// The groups right under `parent`, in order, as `group::list` gives them.
pub(crate) fn children(groups: &[Group], parent: Option<GroupId>) -> Vec<GroupId> {
    groups
        .iter()
        .filter(|g| g.parent == parent)
        .map(|g| g.id)
        .collect()
}
