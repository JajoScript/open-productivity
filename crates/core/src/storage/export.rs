// SPDX-License-Identifier: GPL-3.0-or-later

//! Every task and group of a workspace as a JSON file. The types here are the file's own, not
//! `Task`'s, so that changing one does not silently change the other. Values are read as they
//! are saved (dates, times and the repetition rule as text), so nothing is lost by
//! interpreting it.

use std::collections::HashMap;
use std::io;
use std::path::Path;

use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime as Zoned};
use rusqlite::Connection;
use serde::Serialize;

use crate::fsutil::write_atomic;
use crate::workspace::Workspace;

const FORMAT: &str = "open-productivity-tasks";
const VERSION: u32 = 1;

/// Columns of `task` that are in the file, for steps too. A migration that adds one must put
/// it here or in `LEFT_OUT`; a test fails otherwise.
#[cfg(test)]
const EXPORTED: &[&str] = &[
    "id",
    "title",
    "created_at",
    "completed_at",
    "note",
    "due_date",
    "due_time",
    "urgent",
    "important",
    "group_id",
    "position",
    "repeat_rule",
    "repeat_from",
    "parent_id",
];

/// Columns of `task` that stay out: bookkeeping, deletion marks (deleted rows are not
/// exported), and `next_id`, a link to the task a repeating one created.
#[cfg(test)]
const LEFT_OUT: &[&str] = &["updated_at", "deleted_at", "next_id"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TasksExport {
    format: &'static str,
    version: u32,
    exported_at: String,
    workspace: WorkspaceEntry,
    groups: Vec<GroupEntry>,
    tasks: Vec<TaskEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct WorkspaceEntry {
    id: String,
    name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct GroupEntry {
    id: String,
    name: String,
    parent_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct TaskEntry {
    id: String,
    title: String,
    note: String,
    group_id: Option<String>,
    group: Option<String>,
    due_date: Option<String>,
    due_time: Option<String>,
    urgent: bool,
    important: bool,
    repeat: Option<RepeatEntry>,
    created_at: String,
    completed_at: Option<String>,
    steps: Vec<StepEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct RepeatEntry {
    rule: String,
    from: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct StepEntry {
    title: String,
    completed_at: Option<String>,
}

impl TasksExport {
    /// How many tasks the file has; steps are not counted.
    pub fn count(&self) -> usize {
        self.tasks.len()
    }

    /// Writes the whole file or nothing: an earlier file at `path` is replaced only once the
    /// new one is complete, and no temporary file is left behind on failure.
    pub fn write(&self, path: &Path) -> io::Result<()> {
        let mut text = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        text.push('\n');
        write_atomic(path, text.as_bytes())
    }
}

struct GroupRow {
    id: String,
    name: String,
    parent: Option<String>,
}

/// Reads everything in one transaction, so what is read is one moment of the workspace.
/// Nothing is written.
pub(crate) fn read(
    conn: &Connection,
    ws: &Workspace,
    now: &Zoned,
) -> rusqlite::Result<TasksExport> {
    let tx = conn.unchecked_transaction()?;
    let zone = now.time_zone();

    // Top level groups by position, each followed by its subgroups.
    let mut stmt = tx.prepare(
        "SELECT id, name, parent_id FROM task_group WHERE deleted_at IS NULL
         ORDER BY position, created_at, id",
    )?;
    let all = stmt
        .query_map([], |r| {
            Ok(GroupRow {
                id: r.get(0)?,
                name: r.get(1)?,
                parent: r.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut ordered: Vec<&GroupRow> = Vec::with_capacity(all.len());
    for top in all.iter().filter(|g| g.parent.is_none()) {
        ordered.push(top);
        ordered.extend(
            all.iter()
                .filter(|g| g.parent.as_deref() == Some(top.id.as_str())),
        );
    }
    let names: HashMap<&str, &GroupRow> = all.iter().map(|g| (g.id.as_str(), g)).collect();
    let path_of = |g: &GroupRow| match g.parent.as_deref().and_then(|p| names.get(p)) {
        Some(parent) => format!("{} / {}", parent.name, g.name),
        None => g.name.clone(),
    };

    let mut steps: HashMap<String, Vec<StepEntry>> = HashMap::new();
    let mut stmt = tx.prepare(
        "SELECT parent_id, title, completed_at FROM task
         WHERE parent_id IS NOT NULL AND deleted_at IS NULL
         ORDER BY position, created_at, id",
    )?;
    for row in stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, Option<i64>>(2)?,
        ))
    })? {
        let (parent, title, completed) = row?;
        steps.entry(parent).or_default().push(StepEntry {
            title,
            completed_at: completed.map(|ms| moment(ms, zone)),
        });
    }

    let mut tasks = Vec::new();
    // The inbox first, then each group in order. A task of a group that is not there is
    // exported as if it were in the inbox, as the application shows it.
    let containers = std::iter::once(None).chain(ordered.iter().map(|g| Some(g.id.as_str())));
    let mut stmt = tx.prepare(
        "SELECT id, title, note, due_date, due_time, urgent, important, repeat_rule,
                repeat_from, created_at, completed_at, group_id
         FROM task WHERE parent_id IS NULL AND deleted_at IS NULL
         ORDER BY completed_at IS NOT NULL, position, created_at, id",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, Option<String>>(11)?,
                TaskEntry {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    note: r.get(2)?,
                    group_id: None,
                    group: None,
                    due_date: r.get(3)?,
                    due_time: r.get(4)?,
                    urgent: r.get(5)?,
                    important: r.get(6)?,
                    repeat: repeat(r.get(7)?, r.get(8)?),
                    created_at: moment(r.get(9)?, zone),
                    completed_at: r.get::<_, Option<i64>>(10)?.map(|ms| moment(ms, zone)),
                    steps: Vec::new(),
                },
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut by_group: HashMap<Option<String>, Vec<TaskEntry>> = HashMap::new();
    for (group, mut task) in rows {
        let group = group.filter(|g| names.contains_key(g.as_str()));
        if let Some(g) = group.as_deref().and_then(|g| names.get(g)) {
            task.group_id = Some(g.id.clone());
            task.group = Some(path_of(g));
        }
        task.steps = steps.remove(&task.id).unwrap_or_default();
        by_group.entry(group).or_default().push(task);
    }
    for container in containers {
        tasks.extend(
            by_group
                .remove(&container.map(str::to_string))
                .unwrap_or_default(),
        );
    }

    let groups = ordered
        .iter()
        .map(|g| GroupEntry {
            id: g.id.clone(),
            name: g.name.clone(),
            parent_id: g.parent.clone(),
        })
        .collect();
    Ok(TasksExport {
        format: FORMAT,
        version: VERSION,
        exported_at: moment(now.timestamp().as_millisecond(), zone),
        workspace: WorkspaceEntry {
            id: ws.id.to_string(),
            name: ws.name.clone(),
        },
        groups,
        tasks,
    })
}

/// The rule as saved, even one that cannot be read.
fn repeat(rule: Option<String>, from: Option<String>) -> Option<RepeatEntry> {
    rule.map(|rule| RepeatEntry { rule, from })
}

/// RFC 3339 in the computer's zone, to the second.
fn moment(millis: i64, zone: &TimeZone) -> String {
    let at = Timestamp::from_millisecond(millis)
        .unwrap_or(Timestamp::UNIX_EPOCH)
        .to_zoned_datetime(zone.clone());
    at.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::{Database, Device};
    use uuid::Uuid;

    struct Fixture {
        _tmp: tempfile::TempDir,
        db: Database,
        ws: Workspace,
        db_file: std::path::PathBuf,
    }

    fn fixture() -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let mut ws = Workspace::create(&tmp.path().join("ws")).unwrap();
        ws.id = Uuid::nil();
        ws.name = "Personal".to_string();
        let device = Device {
            id: Uuid::now_v7(),
            name: "pc".to_string(),
        };
        let data = tmp.path().join("data");
        let db = Database::open(&data, &ws, &device).unwrap();
        let db_file = data
            .join("workspaces")
            .join(ws.id.to_string())
            .join("open-productivity.db");
        Fixture {
            _tmp: tmp,
            db,
            ws,
            db_file,
        }
    }

    impl Fixture {
        /// Everything saved in `task` and `task_group`, to see that nothing changed.
        fn dump(&self) -> String {
            let conn = Connection::open(&self.db_file).unwrap();
            ["task", "task_group"]
                .iter()
                .map(|table| {
                    let mut stmt = conn
                        .prepare(&format!(
                            "SELECT group_concat(quote(id) || quote(updated_at) || quote(deleted_at)) FROM {table}"
                        ))
                        .unwrap();
                    stmt.query_row([], |r| r.get::<_, Option<String>>(0)).unwrap()
                })
                .map(|rows| format!("{rows:?}"))
                .collect()
        }

        /// Rows written as they would be saved, with fixed ids and moments.
        fn sql(&self, sql: &str) {
            Connection::open(&self.db_file)
                .unwrap()
                .execute_batch(sql)
                .unwrap();
        }
    }

    fn at(text: &str) -> Zoned {
        text.parse().unwrap()
    }

    fn buenos_aires() -> Zoned {
        at("2026-12-29T09:15:00-03:00[America/Argentina/Buenos_Aires]")
    }

    // 2026-12-29T12:00:00Z and the minutes after it, in milliseconds.
    const NOON: i64 = 1_798_545_600_000;
    const MIN: i64 = 60_000;

    fn full_case(f: &Fixture) {
        f.sql(&format!(
            "INSERT INTO task_group (id, name, parent_id, position, created_at, updated_at, deleted_at) VALUES
               ('g-work', 'Trabajo', NULL, 1, 0, 0, NULL),
               ('g-home', 'Hogar', NULL, 0, 0, 0, NULL),
               ('g-kitchen', 'Cocina', 'g-home', 0, 0, 0, NULL),
               ('g-old', 'Vieja', NULL, 2, 0, 0, {del});
             INSERT INTO task (id, title, created_at, updated_at, completed_at, deleted_at, note,
                               due_date, due_time, urgent, important, group_id, position,
                               parent_id, repeat_rule, repeat_from) VALUES
               ('t-bread', 'Comprar pan', {c0}, 0, NULL, NULL, 'integral' || char(10) || 'y \"fresco\" \u{1F35E} ni\u{f1}o',
                '2026-12-30', '18:00', 1, 0, 'g-kitchen', 0, NULL,
                'FREQ=WEEKLY;INTERVAL=1;BYDAY=MO', 'due'),
               ('s-2', 'Pagar', {c2}, 0, NULL, NULL, '', NULL, NULL, 0, 0, NULL, 1, 't-bread', NULL, NULL),
               ('s-1', 'Ir al horno', {c1}, 0, {c3}, NULL, '', NULL, NULL, 0, 0, NULL, 0, 't-bread', NULL, NULL),
               ('s-gone', 'Paso borrado', {c1}, 0, NULL, {del}, '', NULL, NULL, 0, 0, NULL, 2, 't-bread', NULL, NULL),
               ('t-report', 'Informe', {c1}, 0, {c3}, NULL, '', NULL, NULL, 0, 0, 'g-work', 0, NULL, NULL, NULL),
               ('t-other', 'Otra en Hogar', {c2}, 0, NULL, NULL, '', NULL, NULL, 0, 0, 'g-home', 0, NULL, NULL, NULL),
               ('t-loose', 'Suelta', {c1}, 0, NULL, NULL, '', '2027-01-02', NULL, 0, 1, NULL, 0, NULL, NULL, NULL),
               ('t-odd', 'Regla rara', {c2}, 0, NULL, NULL, '', NULL, NULL, 0, 0, NULL, 1, NULL,
                'FREQ=SECONDLY;X=1', 'whenever'),
               ('t-done', 'Hecha', {c0}, 0, {c3}, NULL, '', NULL, NULL, 0, 0, NULL, 0, NULL, NULL, NULL),
               ('t-gone', 'Borrada', {c0}, 0, NULL, {del}, '', NULL, NULL, 0, 0, NULL, 2, NULL, NULL, NULL),
               ('t-lost', 'Sin grupo', {c3}, 0, NULL, NULL, '', NULL, NULL, 0, 0, 'g-old', 3, NULL, NULL, NULL);",
            del = NOON,
            c0 = NOON,
            c1 = NOON + MIN,
            c2 = NOON + 2 * MIN,
            c3 = NOON + 3 * MIN,
        ));
    }

    const FULL_CASE: &str = r#"{
  "format": "open-productivity-tasks",
  "version": 1,
  "exported_at": "2026-12-29T09:15:00-03:00",
  "workspace": {
    "id": "00000000-0000-0000-0000-000000000000",
    "name": "Personal"
  },
  "groups": [
    {
      "id": "g-home",
      "name": "Hogar",
      "parent_id": null
    },
    {
      "id": "g-kitchen",
      "name": "Cocina",
      "parent_id": "g-home"
    },
    {
      "id": "g-work",
      "name": "Trabajo",
      "parent_id": null
    }
  ],
  "tasks": [
    {
      "id": "t-loose",
      "title": "Suelta",
      "note": "",
      "group_id": null,
      "group": null,
      "due_date": "2027-01-02",
      "due_time": null,
      "urgent": false,
      "important": true,
      "repeat": null,
      "created_at": "2026-12-29T09:01:00-03:00",
      "completed_at": null,
      "steps": []
    },
    {
      "id": "t-odd",
      "title": "Regla rara",
      "note": "",
      "group_id": null,
      "group": null,
      "due_date": null,
      "due_time": null,
      "urgent": false,
      "important": false,
      "repeat": {
        "rule": "FREQ=SECONDLY;X=1",
        "from": "whenever"
      },
      "created_at": "2026-12-29T09:02:00-03:00",
      "completed_at": null,
      "steps": []
    },
    {
      "id": "t-lost",
      "title": "Sin grupo",
      "note": "",
      "group_id": null,
      "group": null,
      "due_date": null,
      "due_time": null,
      "urgent": false,
      "important": false,
      "repeat": null,
      "created_at": "2026-12-29T09:03:00-03:00",
      "completed_at": null,
      "steps": []
    },
    {
      "id": "t-done",
      "title": "Hecha",
      "note": "",
      "group_id": null,
      "group": null,
      "due_date": null,
      "due_time": null,
      "urgent": false,
      "important": false,
      "repeat": null,
      "created_at": "2026-12-29T09:00:00-03:00",
      "completed_at": "2026-12-29T09:03:00-03:00",
      "steps": []
    },
    {
      "id": "t-other",
      "title": "Otra en Hogar",
      "note": "",
      "group_id": "g-home",
      "group": "Hogar",
      "due_date": null,
      "due_time": null,
      "urgent": false,
      "important": false,
      "repeat": null,
      "created_at": "2026-12-29T09:02:00-03:00",
      "completed_at": null,
      "steps": []
    },
    {
      "id": "t-bread",
      "title": "Comprar pan",
      "note": "integral\ny \"fresco\" 🍞 niño",
      "group_id": "g-kitchen",
      "group": "Hogar / Cocina",
      "due_date": "2026-12-30",
      "due_time": "18:00",
      "urgent": true,
      "important": false,
      "repeat": {
        "rule": "FREQ=WEEKLY;INTERVAL=1;BYDAY=MO",
        "from": "due"
      },
      "created_at": "2026-12-29T09:00:00-03:00",
      "completed_at": null,
      "steps": [
        {
          "title": "Ir al horno",
          "completed_at": "2026-12-29T09:03:00-03:00"
        },
        {
          "title": "Pagar",
          "completed_at": null
        }
      ]
    },
    {
      "id": "t-report",
      "title": "Informe",
      "note": "",
      "group_id": "g-work",
      "group": "Trabajo",
      "due_date": null,
      "due_time": null,
      "urgent": false,
      "important": false,
      "repeat": null,
      "created_at": "2026-12-29T09:01:00-03:00",
      "completed_at": "2026-12-29T09:03:00-03:00",
      "steps": []
    }
  ]
}
"#;

    #[test]
    fn the_whole_file_of_a_case_with_everything() {
        let f = fixture();
        full_case(&f);
        let export = f.db.export_tasks(&f.ws, &buenos_aires()).unwrap();
        assert_eq!(export.count(), 7);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.json");
        export.write(&path).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), FULL_CASE);
    }

    #[test]
    fn what_is_written_is_valid_json_that_keeps_the_text() {
        let f = fixture();
        full_case(&f);
        let export = f.db.export_tasks(&f.ws, &buenos_aires()).unwrap();
        let value: serde_json::Value = serde_json::to_value(&export).unwrap();
        let note = &value["tasks"][5]["note"];
        assert_eq!(note, "integral\ny \"fresco\" 🍞 niño");
    }

    #[test]
    fn an_empty_workspace_has_the_frame_and_nothing_else() {
        let f = fixture();
        let export = f.db.export_tasks(&f.ws, &buenos_aires()).unwrap();
        assert_eq!(export.count(), 0);
        let value = serde_json::to_value(&export).unwrap();
        assert_eq!(value["groups"], serde_json::json!([]));
        assert_eq!(value["tasks"], serde_json::json!([]));
        assert_eq!(value["workspace"]["name"], "Personal");
    }

    #[test]
    fn moments_are_in_the_zone_of_now() {
        let f = fixture();
        full_case(&f);
        let created = |now: &Zoned| {
            let export = f.db.export_tasks(&f.ws, now).unwrap();
            let v = serde_json::to_value(&export).unwrap();
            (
                v["exported_at"].as_str().unwrap().to_string(),
                v["tasks"][5]["created_at"].as_str().unwrap().to_string(),
            )
        };
        let (exported, task) = created(&at("2026-12-29T12:15:00+00:00[UTC]"));
        assert_eq!(exported, "2026-12-29T12:15:00+00:00");
        assert_eq!(task, "2026-12-29T12:00:00+00:00");
        let (exported, task) = created(&at("2026-12-29T21:45:00+09:30[Australia/Darwin]"));
        assert_eq!(exported, "2026-12-29T21:45:00+09:30");
        assert_eq!(task, "2026-12-29T21:30:00+09:30");
    }

    #[test]
    fn exporting_is_not_a_change_and_modifies_nothing() {
        let f = fixture();
        full_case(&f);
        let before = f.db.state().unwrap();
        let rows = f.dump();
        for _ in 0..2 {
            f.db.export_tasks(&f.ws, &buenos_aires()).unwrap();
        }
        assert_eq!(f.db.state().unwrap(), before);
        assert_eq!(f.dump(), rows);
    }

    #[test]
    fn writing_replaces_an_earlier_file_and_leaves_no_temporary() {
        let f = fixture();
        full_case(&f);
        let export = f.db.export_tasks(&f.ws, &buenos_aires()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.json");
        fs::write(&path, "old").unwrap();
        export.write(&path).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), FULL_CASE);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_missing_folder_fails_and_creates_nothing() {
        let f = fixture();
        let export = f.db.export_tasks(&f.ws, &buenos_aires()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nowhere").join("out.json");
        assert!(export.write(&path).is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn a_failure_keeps_the_earlier_file_untouched() {
        use std::os::unix::fs::PermissionsExt;
        let f = fixture();
        let export = f.db.export_tasks(&f.ws, &buenos_aires()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.json");
        fs::write(&path, "old").unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o555)).unwrap();
        let denied = fs::File::create(dir.path().join("probe")).is_err();
        let result = export.write(&path);
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).unwrap();
        if !denied {
            // Running as a user that ignores permissions (root): nothing to check.
            return;
        }
        assert!(result.is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "old");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn every_column_of_task_is_exported_or_explicitly_left_out() {
        let f = fixture();
        let conn = Connection::open(&f.db_file).unwrap();
        let mut stmt = conn
            .prepare("SELECT name FROM pragma_table_info('task')")
            .unwrap();
        let mut columns: Vec<String> = stmt
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        columns.sort();
        let mut known: Vec<&str> = EXPORTED.iter().chain(LEFT_OUT).copied().collect();
        known.sort();
        assert_eq!(
            columns, known,
            "a column of `task` is not in the export: add it to the file, or to LEFT_OUT"
        );
    }
}
