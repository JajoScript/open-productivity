// SPDX-License-Identifier: GPL-3.0-or-later

//! Every task and group of a workspace as a JSON file. The types here are the file's own, not
//! `Task`'s, so that changing one does not silently change the other. Values are read as they
//! are saved (dates, times and the repetition rule as text), so nothing is lost by
//! interpreting it.

use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde::Serialize;

pub(crate) const FORMAT: &str = "open-productivity-tasks";
/// 2: tasks have `progress`.
pub(crate) const VERSION: u32 = 2;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TasksExport {
    pub(crate) format: &'static str,
    pub(crate) version: u32,
    pub(crate) exported_at: String,
    pub(crate) workspace: WorkspaceEntry,
    pub(crate) groups: Vec<GroupEntry>,
    pub(crate) tasks: Vec<TaskEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct WorkspaceEntry {
    pub(crate) id: String,
    pub(crate) name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct GroupEntry {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) parent_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct TaskEntry {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) note: String,
    pub(crate) group_id: Option<String>,
    pub(crate) group: Option<String>,
    pub(crate) due_date: Option<String>,
    pub(crate) due_time: Option<String>,
    pub(crate) urgent: bool,
    pub(crate) important: bool,
    /// As saved: `todo` or `doing`; a completed task keeps the one it had.
    pub(crate) progress: String,
    pub(crate) repeat: Option<RepeatEntry>,
    pub(crate) created_at: String,
    pub(crate) completed_at: Option<String>,
    pub(crate) steps: Vec<StepEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct RepeatEntry {
    pub(crate) rule: String,
    pub(crate) from: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct StepEntry {
    pub(crate) title: String,
    pub(crate) completed_at: Option<String>,
}

impl TasksExport {
    /// How many tasks the file has; steps are not counted.
    pub fn count(&self) -> usize {
        self.tasks.len()
    }
}

/// The rule as saved, even one that cannot be read.
pub(crate) fn repeat(rule: Option<String>, from: Option<String>) -> Option<RepeatEntry> {
    rule.map(|rule| RepeatEntry { rule, from })
}

/// RFC 3339 in the computer's zone, to the second.
pub(crate) fn moment(millis: i64, zone: &TimeZone) -> String {
    let at = Timestamp::from_millisecond(millis)
        .unwrap_or(Timestamp::UNIX_EPOCH)
        .to_zoned_datetime(zone.clone());
    at.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()
}
