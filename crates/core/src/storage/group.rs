// SPDX-License-Identifier: GPL-3.0-or-later

//! Groups of tasks, in two levels, and the queries behind them. The methods that run these
//! are on `Database`, the only one that can reach the connection.

use std::fmt;

use rusqlite::{Connection, Row, Transaction, params};
use uuid::Uuid;

use crate::storage::database::{now_millis, uuid_column};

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

/// The groups that are not deleted, by parent (the top level first) and then position.
pub(crate) fn list(conn: &Connection) -> rusqlite::Result<Vec<Group>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, parent_id, position FROM task_group WHERE deleted_at IS NULL
         ORDER BY parent_id, position, created_at, id",
    )?;
    let groups = stmt.query_map([], from_row)?;
    groups.collect()
}

fn from_row(r: &Row) -> rusqlite::Result<Group> {
    let parent: Option<String> = r.get(2)?;
    Ok(Group {
        id: GroupId(uuid_column(&r.get::<_, String>(0)?)?),
        name: r.get(1)?,
        parent: parent.map(|id| uuid_column(&id)).transpose()?.map(GroupId),
        position: r.get(3)?,
    })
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

/// A new group after its siblings, with `name` and `parent` as given: the caller has
/// already checked them.
pub(crate) fn insert(
    tx: &Transaction,
    groups: &[Group],
    name: &str,
    parent: Option<GroupId>,
) -> rusqlite::Result<Group> {
    let last = groups
        .iter()
        .filter(|g| g.parent == parent)
        .map(|g| g.position)
        .max();
    let group = Group {
        id: GroupId(Uuid::now_v7()),
        name: name.to_string(),
        parent,
        position: last.map_or(0, |p| p + 1),
    };
    tx.execute(
        "INSERT INTO task_group (id, name, parent_id, position, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![
            group.id.to_string(),
            group.name,
            group.parent.map(|p| p.to_string()),
            group.position,
            now_millis()
        ],
    )?;
    Ok(group)
}

pub(crate) fn write_name(tx: &Transaction, id: GroupId, name: &str) -> rusqlite::Result<()> {
    tx.execute(
        "UPDATE task_group SET name = ?2, updated_at = ?3 WHERE id = ?1",
        params![id.to_string(), name, now_millis()],
    )?;
    Ok(())
}

/// Puts `ids`, in this order, under `parent`; only the ones that move are written.
pub(crate) fn place(
    tx: &Transaction,
    ids: &[GroupId],
    parent: Option<GroupId>,
) -> rusqlite::Result<()> {
    let mut stmt = tx.prepare(
        "UPDATE task_group SET parent_id = ?2, position = ?3, updated_at = ?4
         WHERE id = ?1 AND (parent_id IS NOT ?2 OR position <> ?3)",
    )?;
    let parent = parent.map(|p| p.to_string());
    let now = now_millis();
    for (position, id) in ids.iter().enumerate() {
        stmt.execute(params![id.to_string(), parent, position as i64, now])?;
    }
    Ok(())
}

pub(crate) fn mark_deleted(tx: &Transaction, id: GroupId) -> rusqlite::Result<()> {
    let now = now_millis();
    tx.execute(
        "UPDATE task_group SET deleted_at = ?2, updated_at = ?2 WHERE id = ?1",
        params![id.to_string(), now],
    )?;
    Ok(())
}
