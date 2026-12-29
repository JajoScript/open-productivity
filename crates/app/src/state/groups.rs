// SPDX-License-Identifier: GPL-3.0-or-later

//! The groups of the open workspace.

use open_productivity_core::{Group, GroupError, GroupId, TaskView};

use super::Session;
use super::cause::Cause;
use super::notices::Notice;
use crate::state::TaskList;
use crate::text;

impl Session {
    /// The groups that are not deleted, the top level first and each level in its order.
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    pub fn group(&self, id: GroupId) -> Option<&Group> {
        self.groups.iter().find(|group| group.id == id)
    }

    /// Whether the subgroups of the group are shown. Kept on this computer.
    pub fn is_expanded(&self, id: GroupId) -> bool {
        let id = id.to_string();
        self.prefs.expanded_groups.contains(&id)
    }

    pub fn set_expanded(&mut self, id: GroupId, expanded: bool) {
        if self.is_expanded(id) == expanded {
            return;
        }
        let id = id.to_string();
        if expanded {
            self.prefs.expanded_groups.push(id);
        } else {
            self.prefs.expanded_groups.retain(|other| *other != id);
        }
        self.save_prefs();
    }

    /// How the list is shown, as it was left: a list if none was chosen, or if it is a group
    /// that is not there any more.
    pub fn task_view(&self, list: TaskList) -> TaskView {
        let Some(key) = self.view_key(list) else {
            return TaskView::List;
        };
        let view = self.prefs.task_view(&key);
        // A week saved for Today (by hand or by another version) is read as a list.
        if list == TaskList::Today && !view.fits_today() {
            return TaskView::List;
        }
        view
    }

    /// The views the list offers.
    pub fn task_views(&self, list: TaskList) -> Vec<TaskView> {
        TaskView::ALL
            .into_iter()
            .filter(|view| list != TaskList::Today || view.fits_today())
            .collect()
    }

    pub fn set_task_view(&mut self, list: TaskList, view: TaskView) {
        let Some(key) = self.view_key(list) else {
            return;
        };
        if self.prefs.set_task_view(&key, view) {
            self.save_prefs();
        }
    }

    /// What the view of a list is remembered by; none for a group that is gone.
    fn view_key(&self, list: TaskList) -> Option<String> {
        Some(match list {
            TaskList::Today => "today".into(),
            TaskList::Inbox => "inbox".into(),
            TaskList::Scheduled => "scheduled".into(),
            TaskList::All => "all".into(),
            TaskList::Group(id) => {
                self.group(id)?;
                id.to_string()
            }
        })
    }

    /// A refused name is for whoever asked to tell; a failure to save is told here.
    pub fn add_group(
        &mut self,
        name: &str,
        parent: Option<GroupId>,
    ) -> Result<GroupId, GroupError> {
        let db = self.database.as_mut().ok_or(GroupError::NotFound)?;
        let added = db.add_group(name, parent).map(|group| group.id);
        self.group_changed(added)
    }

    pub fn rename_group(&mut self, id: GroupId, name: &str) -> Result<(), GroupError> {
        let before = self.group(id).map(|group| group.name.clone());
        let db = self.database.as_mut().ok_or(GroupError::NotFound)?;
        match db.rename_group(id, name) {
            Ok(after) if Some(&after.name) == before.as_ref() => Ok(()),
            result => self.group_changed(result.map(|_| ())),
        }
    }

    /// `true` if the group is gone; its tasks are in the inbox then.
    pub fn delete_group(&mut self, id: GroupId) -> bool {
        let gone: Vec<GroupId> = self
            .groups
            .iter()
            .filter(|group| group.id == id || group.parent == Some(id))
            .map(|group| group.id)
            .collect();
        let Some(db) = &mut self.database else {
            return false;
        };
        let deleted = db.delete_group(id);
        let deleted = self.group_changed(deleted).is_ok();
        if deleted {
            // Only these: the others may be of another workspace.
            let mut views = false;
            for id in gone {
                self.set_expanded(id, false);
                views |= self.prefs.set_task_view(&id.to_string(), TaskView::List);
            }
            if views {
                self.save_prefs();
            }
        }
        deleted
    }

    fn group_changed<T>(&mut self, result: Result<T, GroupError>) -> Result<T, GroupError> {
        match &result {
            Ok(_) => self.task_saved(),
            Err(GroupError::EmptyName | GroupError::DuplicateName) => {}
            Err(e) => {
                self.show(Notice::warning(Cause::GroupNotSaved(e.to_string())));
                self.read_tasks();
            }
        }
        result
    }

    /// "Hogar › Cocina" for a subgroup, the name for a group.
    pub(super) fn group_path(&self, id: GroupId) -> String {
        let Some(group) = self.group(id) else {
            return String::new();
        };
        match group.parent.and_then(|parent| self.group(parent)) {
            Some(parent) => text::group_path(&parent.name, &group.name),
            None => group.name.clone(),
        }
    }

    /// Moves the group under `parent` at `index` among its new siblings. `true` if it was
    /// saved.
    pub fn move_group(&mut self, id: GroupId, parent: Option<GroupId>, index: usize) -> bool {
        let Some(db) = &mut self.database else {
            return false;
        };
        let moved = db.move_group(id, parent, index);
        // There is no field to say it beside: it is a notice.
        if matches!(moved, Err(GroupError::DuplicateName)) {
            self.show(Notice::warning(Cause::GroupNameTaken));
        }
        self.group_changed(moved).is_ok()
    }
}
