// SPDX-License-Identifier: GPL-3.0-or-later

use super::cause::{Cause, parse_typed_path};
use super::notices::NoticeKind;
use super::undo::UNDO_LIMIT;
use super::*;
use crate::app::work::Resolved;
use crate::state::clock::Moment;
use crate::testing::{diverged, machine, open_on, publish, session_on};
use crate::text;
use open_productivity_core::Connection;
use open_productivity_core::dates::Date;
use open_productivity_core::{
    Language, MotionPreference, Preferences, ThemePreference, Version, Weekday, this_device,
};
use std::fs;

struct Env {
    _tmp: tempfile::TempDir,
    dirs: Dirs,
    ws_parent: PathBuf,
}

fn env() -> Env {
    let tmp = tempfile::tempdir().unwrap();
    let dirs = Dirs {
        data: tmp.path().join("data"),
        config: tmp.path().join("config"),
    };
    let ws_parent = tmp.path().join("ws");
    fs::create_dir_all(&ws_parent).unwrap();
    Env {
        _tmp: tmp,
        dirs,
        ws_parent,
    }
}

impl Env {
    fn base(&self) -> &Path {
        self._tmp.path()
    }
}

fn open_name(session: &Session) -> Option<&str> {
    match &session.screen {
        Screen::Workspace(ws) => Some(&ws.name),
        Screen::Welcome | Screen::Conflict(_) => None,
    }
}

fn error_text(session: &Session) -> String {
    let notice = session.notice().expect("a notice");
    assert_eq!(notice.kind, NoticeKind::Error);
    notice.text(Language::Es)
}

#[test]
fn resolve_uses_home_when_set() {
    let dirs = Dirs::resolve(Some("/h".into()), Some("/d".into()), Some("/c".into())).unwrap();
    assert_eq!(dirs.data, PathBuf::from("/h/data"));
    assert_eq!(dirs.config, PathBuf::from("/h/config"));
}

#[test]
fn resolve_uses_system_folders_without_home_or_with_empty_home() {
    for home in [None, Some(OsString::new())] {
        let dirs = Dirs::resolve(home, Some("/d".into()), Some("/c".into())).unwrap();
        assert_eq!(dirs.data, PathBuf::from("/d/open-productivity"));
        assert_eq!(dirs.config, PathBuf::from("/c/open-productivity"));
    }
}

#[test]
fn resolve_fails_without_any_folder() {
    assert!(Dirs::resolve(None, None, Some("/c".into())).is_err());
    assert!(Dirs::resolve(None, Some("/d".into()), None).is_err());
}

#[test]
fn starts_on_welcome_without_a_previous_workspace() {
    let env = env();
    let session = Session::start(env.dirs.clone(), None);
    assert!(matches!(session.screen, Screen::Welcome));
    assert!(session.notice().is_none());
}

#[test]
fn create_opens_the_workspace_and_remembers_it() {
    let env = env();
    let root = env.ws_parent.join("My Notes");
    let mut session = Session::start(env.dirs.clone(), None);
    session.create(&root);

    assert_eq!(open_name(&session), Some("My Notes"));
    assert!(session.notice().is_none());
    for entry in ["workspace.json", "notes", "attachments", "data"] {
        assert!(root.join(entry).exists(), "{entry}");
    }
    assert_eq!(
        Preferences::load(&env.dirs.config).last_workspace,
        Some(root)
    );
    // The active database lives in the app data folder, not in the workspace.
    assert!(env.dirs.data.join("workspaces").exists());
}

#[test]
fn reopening_the_app_enters_the_last_workspace() {
    let env = env();
    let root = env.ws_parent.join("w");
    Session::start(env.dirs.clone(), None).create(&root);

    let session = Session::start(env.dirs.clone(), None);
    assert_eq!(open_name(&session), Some("w"));
    assert!(session.notice().is_none());
}

#[test]
fn create_on_an_existing_workspace_opens_it_unchanged() {
    let env = env();
    let root = env.ws_parent.join("w");
    Session::start(env.dirs.clone(), None).create(&root);
    let before = fs::read(root.join("workspace.json")).unwrap();

    let mut session = Session::start(env.dirs.clone(), None);
    session.leave();
    session.create(&root);
    assert_eq!(open_name(&session), Some("w"));
    assert_eq!(fs::read(root.join("workspace.json")).unwrap(), before);
}

#[test]
fn open_works_on_an_existing_workspace() {
    let env = env();
    let root = env.ws_parent.join("w");
    Session::start(env.dirs.clone(), None).create(&root);
    fs::remove_dir_all(&env.dirs.config).unwrap();

    let mut session = Session::start(env.dirs.clone(), None);
    session.open(&root);
    assert_eq!(open_name(&session), Some("w"));
    assert_eq!(
        Preferences::load(&env.dirs.config).last_workspace,
        Some(root)
    );
}

#[test]
fn create_over_other_files_shows_an_error_and_writes_nothing() {
    let env = env();
    let root = env.ws_parent.join("busy");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("a.txt"), "x").unwrap();

    let mut session = Session::start(env.dirs.clone(), None);
    session.create(&root);
    assert!(matches!(session.screen, Screen::Welcome));
    assert!(error_text(&session).contains("ya tiene otros archivos"));
    assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    assert!(!env.dirs.config.exists());
}

#[test]
fn open_a_plain_folder_shows_an_error_and_writes_nothing() {
    let env = env();
    let root = env.ws_parent.join("plain");
    fs::create_dir_all(&root).unwrap();

    let mut session = Session::start(env.dirs.clone(), None);
    session.open(&root);
    assert!(matches!(session.screen, Screen::Welcome));
    assert!(error_text(&session).contains("no es un workspace"));
    assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
    assert!(!env.dirs.config.exists());
}

#[test]
fn open_a_missing_folder_shows_an_error() {
    let env = env();
    let mut session = Session::start(env.dirs.clone(), None);
    session.open(&env.ws_parent.join("nope"));
    assert!(error_text(&session).contains("No se encontró la carpeta"));
}

#[test]
fn open_a_newer_format_shows_an_error() {
    let env = env();
    let root = env.ws_parent.join("future");
    fs::create_dir_all(&root).unwrap();
    let manifest = r#"{"format": 99, "id": "0190a0a0-0000-7000-8000-000000000000", "name": "f"}"#;
    fs::write(root.join("workspace.json"), manifest).unwrap();

    let mut session = Session::start(env.dirs.clone(), None);
    session.open(&root);
    assert!(matches!(session.screen, Screen::Welcome));
    assert!(error_text(&session).contains("versión más nueva"));
    assert_eq!(
        fs::read_to_string(root.join("workspace.json")).unwrap(),
        manifest
    );
}

#[test]
fn open_an_unreadable_manifest_shows_an_error() {
    let env = env();
    let root = env.ws_parent.join("broken");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("workspace.json"), "{ nope").unwrap();

    let mut session = Session::start(env.dirs.clone(), None);
    session.open(&root);
    assert!(error_text(&session).contains("no se puede leer"));
}

#[test]
fn disk_error_shows_its_detail() {
    let env = env();
    let root = env.ws_parent.join("file");
    fs::write(&root, "not a folder").unwrap();

    let mut session = Session::start(env.dirs.clone(), None);
    session.create(&root);
    assert!(matches!(session.screen, Screen::Welcome));
    assert!(session.notice().is_some());
}

#[test]
fn database_failure_stays_on_welcome_and_keeps_the_old_preference() {
    let env = env();
    let root = env.ws_parent.join("w");
    // A file where the data folder should be makes the database fail to open.
    fs::write(&env.dirs.data, "in the way").unwrap();

    let mut session = Session::start(env.dirs.clone(), None);
    session.create(&root);
    assert!(matches!(session.screen, Screen::Welcome));
    assert!(error_text(&session).contains("base de datos"));
    assert_eq!(Preferences::load(&env.dirs.config).last_workspace, None);
}

#[test]
fn preference_failure_keeps_the_workspace_open_with_a_warning() {
    let env = env();
    let root = env.ws_parent.join("w");
    fs::write(&env.dirs.config, "in the way").unwrap();

    let mut session = Session::start(env.dirs.clone(), None);
    session.create(&root);
    assert_eq!(open_name(&session), Some("w"));
    let notice = session.notice().unwrap();
    assert_eq!(notice.kind, NoticeKind::Warning);
    assert!(notice.text(Language::Es).contains("no se pudo guardar"));
}

#[test]
fn missing_last_workspace_warns_with_the_path_and_keeps_the_preference() {
    let env = env();
    let root = env.ws_parent.join("gone");
    Session::start(env.dirs.clone(), None).create(&root);
    fs::remove_dir_all(&root).unwrap();

    let session = Session::start(env.dirs.clone(), None);
    assert!(matches!(session.screen, Screen::Welcome));
    let notice = session.notice().unwrap();
    assert_eq!(notice.kind, NoticeKind::Warning);
    assert!(
        notice
            .text(Language::Es)
            .contains(&root.display().to_string())
    );
    assert_eq!(
        Preferences::load(&env.dirs.config).last_workspace,
        Some(root)
    );
}

fn recent(session: &Session) -> Vec<(String, PathBuf)> {
    session
        .recent_workspaces()
        .iter()
        .map(|r| (r.name.clone(), r.path.clone()))
        .collect()
}

fn saved_recent(env: &Env) -> Vec<(String, PathBuf)> {
    Preferences::load(&env.dirs.config)
        .recent_workspaces()
        .iter()
        .map(|r| (r.name.clone(), r.path.clone()))
        .collect()
}

#[test]
fn what_is_created_or_opened_goes_first_in_the_list_with_its_name_and_path() {
    let env = env();
    let (a, b) = (env.ws_parent.join("A"), env.ws_parent.join("B"));
    let mut session = Session::start(env.dirs.clone(), None);
    assert!(recent(&session).is_empty());
    session.create(&a);
    session.create(&b);
    let expected = vec![("B".to_string(), b.clone()), ("A".to_string(), a.clone())];
    assert_eq!(recent(&session), expected);
    assert_eq!(saved_recent(&env), expected);
    session.open(&a);
    assert_eq!(
        recent(&session),
        vec![("A".to_string(), a), ("B".to_string(), b)]
    );
}

#[test]
fn only_the_five_latest_are_kept() {
    let env = env();
    let mut session = Session::start(env.dirs.clone(), None);
    for n in 0..7 {
        session.create(&env.ws_parent.join(format!("W{n}")));
    }
    let names: Vec<_> = recent(&session).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["W6", "W5", "W4", "W3", "W2"]);
    assert_eq!(saved_recent(&env).len(), 5);
}

#[test]
fn a_workspace_that_failed_to_open_or_create_is_not_listed() {
    let env = env();
    let mut session = Session::start(env.dirs.clone(), None);
    session.open(&env.ws_parent.join("missing"));
    let plain = env.ws_parent.join("plain");
    fs::create_dir_all(&plain).unwrap();
    session.open(&plain);
    assert!(recent(&session).is_empty());
    assert!(saved_recent(&env).is_empty());
}

#[test]
fn a_failed_open_leaves_the_list_as_it_was_and_the_row_stays_when_the_folder_is_gone() {
    let env = env();
    let (a, b) = (env.ws_parent.join("A"), env.ws_parent.join("B"));
    let mut session = Session::start(env.dirs.clone(), None);
    session.create(&a);
    session.create(&b);
    session.leave();
    fs::remove_dir_all(&a).unwrap();
    // The list is not checked against the disk when it is shown.
    assert_eq!(recent(&session).len(), 2);
    session.open(&a);
    assert!(matches!(session.screen, Screen::Welcome));
    assert!(error_text(&session).contains(&a.display().to_string()));
    assert_eq!(recent(&session).len(), 2);
    assert_eq!(saved_recent(&env).len(), 2);
}

#[test]
fn taking_one_off_the_list_saves_it_and_leaves_the_folder_alone() {
    let env = env();
    let (a, b) = (env.ws_parent.join("A"), env.ws_parent.join("B"));
    let mut session = Session::start(env.dirs.clone(), None);
    session.create(&a);
    session.create(&b);
    session.leave();
    session.forget_recent(&a);
    assert_eq!(recent(&session), vec![("B".to_string(), b)]);
    assert_eq!(saved_recent(&env).len(), 1);
    assert!(a.join("workspace.json").exists());
    // What is not there changes nothing.
    session.forget_recent(&a);
    assert_eq!(recent(&session).len(), 1);
    assert!(session.notice().is_none());
    // It can be opened and listed again.
    session.open(&a);
    assert_eq!(recent(&session).len(), 2);
}

#[test]
fn a_file_from_before_the_list_shows_the_last_workspace_once_it_is_open() {
    let env = env();
    let root = env.ws_parent.join("Old");
    Session::start(env.dirs.clone(), None).create(&root);
    // The file as an earlier version wrote it: no list.
    fs::write(
        env.dirs.config.join("preferences.json"),
        format!(r#"{{"last_workspace": {:?}}}"#, root.display().to_string()),
    )
    .unwrap();
    let session = Session::new(env.dirs.clone(), None);
    assert!(recent(&session).is_empty());
    let mut session = Session::start(env.dirs.clone(), None);
    assert_eq!(open_name(&session), Some("Old"));
    assert_eq!(recent(&session), vec![("Old".to_string(), root.clone())]);
    assert_eq!(saved_recent(&env), vec![("Old".to_string(), root)]);
    session.leave();
    assert_eq!(recent(&session).len(), 1);
}

#[test]
fn a_damaged_entry_in_the_file_does_not_cost_the_rest() {
    let env = env();
    let root = env.ws_parent.join("Good");
    Session::start(env.dirs.clone(), None).create(&root);
    let file = env.dirs.config.join("preferences.json");
    let path = root.display().to_string();
    fs::write(
        &file,
        format!(
            r#"{{"future": true, "recent_workspaces": [{{"name": 5}}, {{"name": "Good", "path": {path:?}}}]}}"#
        ),
    )
    .unwrap();

    let mut session = Session::new(env.dirs.clone(), None);
    assert_eq!(recent(&session), vec![("Good".to_string(), root)]);
    session.set_theme(ThemePreference::Dark);
    let after = fs::read_to_string(&file).unwrap();
    assert!(after.contains(r#""future": true"#), "{after}");
    assert!(
        after.contains("Good") && !after.contains(r#""name": 5"#),
        "{after}"
    );
}

#[test]
fn a_workspace_waiting_for_a_choice_is_listed_only_once_a_version_is_chosen() {
    let env = env();
    let (_a, _b, root) = diverged(env.base());
    // A computer that never had it is asked about both versions.
    let mut at_a = session_on(&machine(env.base(), "c"));
    at_a.open(&root);
    assert!(matches!(at_a.screen, Screen::Conflict(_)));
    assert!(recent(&at_a).is_empty());
    at_a.cancel_conflict();
    assert!(recent(&at_a).is_empty());
    at_a.open(&root);
    at_a.choose(0);
    assert_eq!(recent(&at_a).len(), 1);
    assert_eq!(recent(&at_a)[0].1, root);
}

#[test]
fn a_failure_saving_the_list_applies_the_change_and_warns() {
    let env = env();
    let a = env.ws_parent.join("A");
    let mut session = Session::start(env.dirs.clone(), None);
    session.create(&a);
    session.leave();
    fs::remove_dir_all(&env.dirs.config).unwrap();
    fs::write(&env.dirs.config, "in the way").unwrap();
    session.forget_recent(&a);
    assert!(recent(&session).is_empty());
    let notice = session.notice().expect("a warning");
    assert_eq!(notice.kind, NoticeKind::Warning);
    assert!(notice.text(Language::Es).contains("no se pudo guardar"));
}

#[test]
fn leaving_keeps_the_last_workspace() {
    let env = env();
    let root = env.ws_parent.join("w");
    let mut session = Session::start(env.dirs.clone(), None);
    session.create(&root);
    session.leave();
    assert!(matches!(session.screen, Screen::Welcome));
    assert!(session.notice().is_none());
    assert_eq!(
        Preferences::load(&env.dirs.config).last_workspace,
        Some(root)
    );
}

#[test]
fn a_failed_open_keeps_the_current_workspace() {
    let env = env();
    let root = env.ws_parent.join("w");
    let mut session = Session::start(env.dirs.clone(), None);
    session.create(&root);
    session.open(&env.ws_parent.join("nope"));
    assert_eq!(open_name(&session), Some("w"));
    assert!(session.notice().is_some());
}

#[test]
fn the_tasks_of_a_workspace_are_not_kept_for_the_next_one() {
    let env = env();
    let mut session = Session::start(env.dirs.clone(), None);
    session.create(&env.ws_parent.join("A"));
    assert!(session.add_task("one"));
    session.create(&env.ws_parent.join("B"));
    assert!(session.tasks().is_empty());
}

#[test]
fn completing_a_task_that_repeats_adds_the_next_one_to_the_list_and_reopening_takes_it_out() {
    use open_productivity_core::recurrence::{self, Every, Recurrence};

    let env = env();
    let mut session = Session::start(env.dirs.clone(), None);
    session.create(&env.ws_parent.join("A"));
    let today = jiff::ZonedDateTime::now().date();
    let id = session.add_task_on("one", Some(today)).unwrap();
    let rule = Recurrence {
        interval: 1,
        every: Every::Days,
        from: recurrence::From::Due,
    };
    let db = session.database.as_mut().unwrap();
    db.set_task_recurrence(&id, Some(rule), today).unwrap();
    // Not a change, but it reads the list again, where the rule is now.
    session.set_task_completed(&id, false, &jiff::ZonedDateTime::now());
    assert_eq!(session.tasks().len(), 1);

    session.set_task_completed(&id, true, &jiff::ZonedDateTime::now());
    let tasks = session.tasks();
    assert_eq!(tasks.len(), 2);
    let next = tasks.iter().find(|t| t.completed_at.is_none()).unwrap();
    assert_ne!(next.id, id);
    assert!(next.due.unwrap().date > today);

    session.set_task_completed(&id, false, &jiff::ZonedDateTime::now());
    assert_eq!(session.tasks().len(), 1);
    assert!(session.tasks()[0].completed_at.is_none());
}

#[test]
fn creating_a_task_from_a_line_keeps_it_whole_and_tells_it_only_if_asked() {
    let env = env();
    let mut session = Session::start(env.dirs.clone(), Some("es".into()));
    session.create(&env.ws_parent.join("Mine"));
    let home = session.add_group("Hogar", None).unwrap();
    let today = Date::constant(2026, 12, 12);
    let read = open_productivity_core::quick_add::parse(
        "Comprar pan mañana 18:00 #hogar",
        &[],
        today,
        Language::Es,
        session.groups(),
    );
    assert!(session.create_task(&read, today, false).is_some());
    assert!(session.toast().is_none());
    let task = session.tasks().last().unwrap().clone();
    assert_eq!(task.title, "Comprar pan");
    assert_eq!(task.group, Some(home));
    let due = task.due.unwrap();
    assert_eq!(due.date, Date::constant(2026, 12, 13));
    assert!(due.time.is_some());
    let (_, cause) = session.create_task(&read, today, true).unwrap();
    assert!(matches!(cause, Cause::Created { place: Some(ref place), .. } if place == "Hogar"));
    // What was done is said at the bottom, not among the problems of the top.
    assert!(session.notices().is_empty());
    assert!(matches!(
        session.toast().map(|toast| &toast.notice.cause),
        Some(Cause::Created { .. })
    ));
    assert!(!session.toast().unwrap().undo, "creating is not undone");
    // Going to another list does not take it away: it goes by itself.
    session.go_to(Section::Tasks(TaskList::Today));
    assert!(session.toast().is_some());
    // Nothing but data is no task, and no error.
    let only_data = open_productivity_core::quick_add::parse(
        "mañana #hogar",
        &[],
        today,
        Language::Es,
        session.groups(),
    );
    let count = session.tasks().len();
    assert!(session.create_task(&only_data, today, true).is_none());
    assert_eq!(session.tasks().len(), count);
    assert!(session.notices().is_empty());
}

#[test]
fn picker_failure_is_shown() {
    let env = env();
    let mut session = Session::start(env.dirs.clone(), None);
    session.picker_failed();
    let notice = session.notice().unwrap();
    assert_eq!(notice.kind, NoticeKind::Warning);
    assert_eq!(notice.cause, Cause::PickerFailed);
}

fn abs(rest: &str) -> PathBuf {
    // A root that is absolute on both Linux and Windows.
    std::env::temp_dir().join(rest)
}

#[test]
fn typed_path_is_trimmed() {
    let p = abs("w");
    let typed = format!("  {}\t ", p.display());
    assert_eq!(parse_typed_path(&typed, None), Ok(p));
}

#[test]
fn typed_tilde_is_the_home_folder() {
    let home = abs("home");
    assert_eq!(parse_typed_path("~", Some(&home)), Ok(home.clone()));
    assert_eq!(parse_typed_path(" ~/ ", Some(&home)), Ok(home.clone()));
    assert_eq!(parse_typed_path("~/x/y", Some(&home)), Ok(home.join("x/y")));
}

#[test]
fn typed_tilde_without_home_is_an_error() {
    assert_eq!(parse_typed_path("~/x", None), Err(Cause::PathNoHome));
}

#[test]
fn typed_empty_or_relative_paths_are_errors() {
    let home = abs("home");
    assert_eq!(parse_typed_path("", Some(&home)), Err(Cause::PathEmpty));
    assert_eq!(parse_typed_path("  ", Some(&home)), Err(Cause::PathEmpty));
    for rel in ["notes", "./notes", "../notes", "~user/x", "a/b"] {
        assert_eq!(
            parse_typed_path(rel, Some(&home)),
            Err(Cause::PathNotAbsolute(rel.to_string())),
            "{rel}"
        );
    }
}

#[test]
fn typed_absolute_path_is_kept() {
    let p = abs("some/dir");
    assert_eq!(parse_typed_path(p.to_str().unwrap(), None), Ok(p));
}

#[test]
fn effective_language_prefers_the_saved_one() {
    assert_eq!(
        effective_language(Some(Language::En), Some("es-CL")),
        Language::En
    );
    assert_eq!(
        effective_language(Some(Language::Es), Some("en-US")),
        Language::Es
    );
    assert_eq!(effective_language(Some(Language::Es), None), Language::Es);
}

#[test]
fn effective_language_falls_back_to_the_system() {
    for es in ["es", "es-CL", "es_ES", "ES-mx", "es_ES.UTF-8"] {
        assert_eq!(effective_language(None, Some(es)), Language::Es, "{es}");
    }
    for en in ["en", "en-US", "fr-FR", "de", "esperanto", "", "C"] {
        assert_eq!(effective_language(None, Some(en)), Language::En, "{en}");
    }
    assert_eq!(effective_language(None, None), Language::En);
}

#[test]
fn session_language_uses_the_given_system_locale() {
    let env = env();
    let es = Session::start(env.dirs.clone(), Some("es-CL".into()));
    let en = Session::start(env.dirs.clone(), Some("ja-JP".into()));
    assert_eq!(es.language(), Language::Es);
    assert_eq!(en.language(), Language::En);
    assert_eq!(es.saved_language(), None);
}

#[test]
fn preferences_are_saved_at_once_and_read_back() {
    let env = env();
    let mut session = Session::start(env.dirs.clone(), None);
    session.set_language(Some(Language::Es));
    session.set_theme(ThemePreference::Dark);
    session.set_sidebar_collapsed(true);
    session.set_motion(MotionPreference::Still);
    assert!(session.notice().is_none());

    let loaded = Preferences::load(&env.dirs.config);
    assert_eq!(loaded.motion, MotionPreference::Still);
    assert_eq!(loaded.language, Some(Language::Es));
    assert_eq!(loaded.theme, ThemePreference::Dark);
    assert!(loaded.sidebar_collapsed);

    let again = Session::start(env.dirs.clone(), Some("en".into()));
    assert_eq!(again.language(), Language::Es);
    assert_eq!(again.theme(), ThemePreference::Dark);
    assert!(again.sidebar_collapsed());
    assert_eq!(again.motion(), MotionPreference::Still);

    let mut session = again;
    session.set_language(None);
    assert_eq!(session.language(), Language::En);
    assert_eq!(Preferences::load(&env.dirs.config).language, None);
}

#[test]
fn a_failed_save_applies_the_change_and_warns() {
    let env = env();
    fs::write(&env.dirs.config, "in the way").unwrap();
    let mut session = Session::start(env.dirs.clone(), None);
    session.set_theme(ThemePreference::Light);
    session.set_language(Some(Language::Es));
    session.set_sidebar_collapsed(true);
    session.set_motion(MotionPreference::Still);
    assert_eq!(session.motion(), MotionPreference::Still);
    assert_eq!(session.theme(), ThemePreference::Light);
    assert_eq!(session.language(), Language::Es);
    assert!(session.sidebar_collapsed());
    let notice = session.notice().unwrap();
    assert_eq!(notice.kind, NoticeKind::Warning);
    assert!(matches!(notice.cause, Cause::SettingNotSaved(_)));
}

#[test]
fn a_notice_follows_the_language_it_is_drawn_in() {
    let env = env();
    let mut session = Session::start(env.dirs.clone(), None);
    session.open(&env.ws_parent.join("nope"));
    let notice = session.notice().cloned().unwrap();
    assert!(
        notice
            .text(Language::Es)
            .contains("No se encontró la carpeta")
    );
    assert!(notice.text(Language::En).contains("was not found"));
}

#[test]
fn the_first_weekday_belongs_to_the_workspace() {
    let env = env();
    let (a, b) = (env.ws_parent.join("a"), env.ws_parent.join("b"));
    let mut session = Session::start(env.dirs.clone(), None);
    // Nothing open: the default, and setting does nothing.
    assert_eq!(session.first_weekday(), Weekday::Monday);
    session.set_first_weekday(Weekday::Friday);
    assert_eq!(session.first_weekday(), Weekday::Monday);

    session.create(&a);
    assert_eq!(session.first_weekday(), Weekday::Monday);
    session.set_first_weekday(Weekday::Sunday);
    assert_eq!(session.first_weekday(), Weekday::Sunday);
    assert!(session.notice().is_none());

    session.leave();
    session.create(&b);
    assert_eq!(session.first_weekday(), Weekday::Monday);
    session.set_first_weekday(Weekday::Wednesday);

    session.open(&a);
    assert_eq!(session.first_weekday(), Weekday::Sunday);
    // Kept after restarting.
    let session = Session::start(env.dirs.clone(), None);
    assert_eq!(session.first_weekday(), Weekday::Sunday);
}

/// Makes writes to the workspace settings fail (or work again).
fn break_settings(session: &Session, broken: bool) {
    let (from, to) = if broken {
        ("setting", "setting_away")
    } else {
        ("setting_away", "setting")
    };
    let Screen::Workspace(ws) = &session.screen else {
        panic!("no workspace is open");
    };
    let file = session
        .dirs
        .data
        .join("workspaces")
        .join(ws.id.to_string())
        .join("open-productivity.db");
    Connection::open(file)
        .unwrap()
        .execute_batch(&format!("ALTER TABLE {from} RENAME TO {to}"))
        .unwrap();
}

#[test]
fn a_failed_first_weekday_save_is_not_applied_and_says_so() {
    let env = env();
    let mut session = Session::start(env.dirs.clone(), None);
    session.create(&env.ws_parent.join("w"));
    break_settings(&session, true);
    session.set_first_weekday(Weekday::Friday);
    assert_eq!(session.first_weekday(), Weekday::Monday);
    let notice = session.notice().unwrap();
    assert_eq!(notice.kind, NoticeKind::Warning);
    assert!(matches!(notice.cause, Cause::FirstWeekdayNotSaved(_)));
    assert!(
        notice
            .text(Language::En)
            .starts_with("Could not save the first day")
    );
}

#[test]
fn a_later_successful_save_clears_failed_save_notices() {
    let env = env();
    let mut session = Session::start(env.dirs.clone(), None);
    session.create(&env.ws_parent.join("w"));

    break_settings(&session, true);
    session.set_first_weekday(Weekday::Friday);
    assert!(session.notice().is_some());
    break_settings(&session, false);
    session.set_first_weekday(Weekday::Friday);
    assert!(session.notice().is_none());
    assert_eq!(session.first_weekday(), Weekday::Friday);

    // A failed preferences save is cleared by a preferences save that works.
    let config = env.dirs.config.clone();
    fs::remove_dir_all(&config).unwrap();
    fs::write(&config, "in the way").unwrap();
    session.set_theme(ThemePreference::Dark);
    assert!(matches!(
        session.notice().unwrap().cause,
        Cause::SettingNotSaved(_)
    ));
    fs::remove_file(&config).unwrap();
    session.set_theme(ThemePreference::Light);
    assert!(session.notice().is_none());
}

#[test]
fn a_successful_save_keeps_notices_of_other_kinds() {
    let env = env();
    let mut session = Session::start(env.dirs.clone(), None);
    session.picker_failed();
    session.set_theme(ThemePreference::Dark);
    session.set_sidebar_collapsed(true);
    assert_eq!(session.notice().unwrap().cause, Cause::PickerFailed);

    session.path_error(Cause::PathEmpty);
    session.set_language(Some(Language::En));
    assert_eq!(session.notice().unwrap().cause, Cause::PathEmpty);
}

#[test]
fn a_workspace_always_opens_on_home() {
    let env = env();
    let (a, b) = (env.ws_parent.join("a"), env.ws_parent.join("b"));
    let mut session = Session::start(env.dirs.clone(), None);
    assert_eq!(session.section, Section::Home);
    session.create(&a);
    session.go_to(Section::Settings);
    assert_eq!(session.section, Section::Settings);
    session.leave();
    assert_eq!(session.section, Section::Home);
    session.create(&b);
    session.go_to(Section::Settings);
    // A failed open keeps what is shown.
    session.open(&env.ws_parent.join("nope"));
    assert_eq!(session.section, Section::Settings);
    session.open(&a);
    assert_eq!(session.section, Section::Home);
}

fn change_day(session: &mut Session, day: Weekday) {
    session.set_first_weekday(day);
    let failed = session
        .notices()
        .iter()
        .any(|n| matches!(n.cause, Cause::FirstWeekdayNotSaved(_)));
    assert!(!failed);
    assert_eq!(session.first_weekday(), day);
}

fn loaded_from(session: &Session) -> Option<String> {
    session.notices().iter().find_map(|n| match &n.cause {
        Cause::Loaded { device, .. } => Some(device.clone()),
        _ => None,
    })
}

fn versions_of(session: &Session) -> &[Version] {
    match &session.screen {
        Screen::Conflict(screen) => &screen.versions,
        _ => panic!("no conflict on screen"),
    }
}

#[test]
fn a_new_computer_recovers_the_workspace_and_says_where_it_came_from() {
    let env = env();
    let (a, b) = (machine(env.base(), "a"), machine(env.base(), "b"));
    let root = env.ws_parent.join("Shared");
    let mut at_a = session_on(&a);
    at_a.create(&root);
    change_day(&mut at_a, Weekday::Wednesday);
    publish(&mut at_a);

    let at_b = open_on(&b, &root);
    assert_eq!(open_name(&at_b), Some("Shared"));
    assert_eq!(at_b.first_weekday(), Weekday::Wednesday);
    assert_eq!(loaded_from(&at_b).as_deref(), Some("a"));
    let notice = at_b.notice().unwrap();
    assert_eq!(notice.kind, NoticeKind::Info);
    // The date is in the sentence, in the language of the interface.
    assert!(
        notice
            .text(Language::Es)
            .starts_with("Se cargaron los cambios de a, del ")
    );
    assert!(
        notice
            .text(Language::En)
            .starts_with("Loaded the changes from a, made on ")
    );
}

#[test]
fn changes_go_and_come_back_and_a_computer_that_is_up_to_date_hears_nothing() {
    let env = env();
    let (a, b) = (machine(env.base(), "a"), machine(env.base(), "b"));
    let root = env.ws_parent.join("Shared");
    let mut at_a = session_on(&a);
    at_a.create(&root);
    change_day(&mut at_a, Weekday::Wednesday);
    publish(&mut at_a);

    let mut at_b = open_on(&b, &root);
    change_day(&mut at_b, Weekday::Thursday);
    publish(&mut at_b);

    let again = open_on(&a, &root);
    assert_eq!(again.first_weekday(), Weekday::Thursday);
    assert_eq!(loaded_from(&again).as_deref(), Some("b"));
    // Nothing to publish: what A has is what B published.
    assert!(!again.is_dirty());

    let at_b = open_on(&b, &root);
    assert_eq!(at_b.first_weekday(), Weekday::Thursday);
    assert!(at_b.notice().is_none());
}

#[test]
fn what_was_not_published_is_published_when_the_workspace_is_opened_again() {
    let env = env();
    let a = machine(env.base(), "a");
    let root = env.ws_parent.join("w");
    let mut session = session_on(&a);
    session.create(&root);
    change_day(&mut session, Weekday::Friday);
    assert!(session.is_dirty());
    // The application closed before it could.
    let mut again = open_on(&a, &root);
    assert_eq!(again.first_weekday(), Weekday::Friday);
    assert!(again.is_dirty());
    publish(&mut again);
    assert!(!again.is_dirty());
}

#[test]
fn a_change_is_pending_once_and_only_if_it_changed_something() {
    let env = env();
    let mut session = session_on(&machine(env.base(), "a"));
    session.create(&env.ws_parent.join("w"));
    assert!(!session.is_dirty() && session.take_publish_job().is_none());
    session.set_first_weekday(Weekday::Sunday);
    assert!(session.is_dirty());
    assert!(session.take_publish_job().is_some());
    assert!(session.take_publish_job().is_none());
    // Saving what was already there is not a change.
    session.set_first_weekday(Weekday::Sunday);
    assert!(!session.is_dirty());
    session.set_first_weekday(Weekday::Monday);
    session.leave();
    assert!(
        !session.is_dirty(),
        "nothing is pending without a workspace"
    );
}

#[test]
fn two_computers_that_both_changed_are_asked_before_entering() {
    let env = env();
    let (a, _b, root) = diverged(env.base());
    let at_a = open_on(&a, &root);
    assert!(matches!(at_a.screen, Screen::Conflict(_)));
    assert_eq!(versions_of(&at_a).len(), 2);
    assert_eq!(versions_of(&at_a).iter().filter(|v| v.local).count(), 1);
    assert!(at_a.notices().is_empty());
    assert!(!at_a.is_dirty());
}

#[test]
fn the_workspace_is_remembered_only_once_a_version_is_chosen() {
    let env = env();
    let (_a, _b, root) = diverged(env.base());
    // A third computer, which never had it: it sees both versions and none is its own.
    let c = machine(env.base(), "c");
    let mut at_c = open_on(&c, &root);
    assert_eq!(versions_of(&at_c).len(), 2);
    assert!(versions_of(&at_c).iter().all(|v| !v.local));
    assert_eq!(Preferences::load(&c.dirs.config).last_workspace, None);
    at_c.cancel_conflict();
    assert_eq!(Preferences::load(&c.dirs.config).last_workspace, None);
    let mut at_c = open_on(&c, &root);
    at_c.choose(0);
    assert_eq!(open_name(&at_c), Some("Shared"));
    assert_eq!(Preferences::load(&c.dirs.config).last_workspace, Some(root));
}

#[test]
fn each_choice_enters_the_workspace_and_the_other_computer_gets_it_without_asking() {
    for choose_local in [true, false] {
        let env = env();
        let (a, b, root) = diverged(env.base());
        let mut at_a = open_on(&a, &root);
        let index = versions_of(&at_a)
            .iter()
            .position(|v| v.local == choose_local)
            .unwrap();
        at_a.choose(index);
        assert_eq!(open_name(&at_a), Some("Shared"));
        let expected = if choose_local {
            Weekday::Wednesday
        } else {
            Weekday::Thursday
        };
        assert_eq!(at_a.first_weekday(), expected);
        assert_eq!(
            Preferences::load(&a.dirs.config).last_workspace,
            Some(root.clone())
        );
        // The result is in no copy: it goes out at once.
        publish(&mut at_a);

        let at_b = open_on(&b, &root);
        assert_eq!(
            open_name(&at_b),
            Some("Shared"),
            "no question: {choose_local}"
        );
        assert_eq!(at_b.first_weekday(), expected);
        assert_eq!(loaded_from(&at_b).as_deref(), Some("a"));
    }
}

#[test]
fn cancelling_the_conflict_changes_nothing() {
    let env = env();
    let (a, _b, root) = diverged(env.base());
    let mut at_a = open_on(&a, &root);
    let before = versions_of(&at_a).to_vec();
    at_a.cancel_conflict();
    assert!(matches!(at_a.screen, Screen::Welcome));
    assert!(at_a.notices().is_empty());

    // The same question again, with the same versions, and no backup was made.
    let again = open_on(&a, &root);
    assert_eq!(versions_of(&again), before.as_slice());
    let workspaces = a.dirs.data.join("workspaces");
    for entry in fs::read_dir(workspaces).unwrap() {
        assert!(!entry.unwrap().path().join("backups").exists());
    }
}

#[test]
fn a_version_can_be_chosen_once_and_only_among_those_shown() {
    let env = env();
    let (a, _b, root) = diverged(env.base());
    let mut at_a = open_on(&a, &root);
    assert!(at_a.choose_version(2).is_none());
    let request = at_a.choose_version(0).expect("the first version");
    // Pressed again while it is loading: nothing, and it cannot be cancelled either.
    assert!(at_a.choose_version(1).is_none());
    at_a.cancel_conflict();
    assert!(matches!(&at_a.screen, Screen::Conflict(s) if s.resolving));
    let resolved = crate::app::work::resolve_job(request);
    at_a.finish_resolve(resolved, &Moment::now());
    assert_eq!(open_name(&at_a), Some("Shared"));
}

#[test]
fn a_failure_loading_the_version_leaves_the_conflict_to_choose_again() {
    let env = env();
    let (a, _b, root) = diverged(env.base());
    let mut at_a = open_on(&a, &root);
    let request = at_a.choose_version(0).unwrap();
    at_a.finish_resolve(
        Resolved::Failed {
            conflict: request.conflict,
            cause: Cause::DamagedCopy,
        },
        &Moment::now(),
    );
    let Screen::Conflict(screen) = &at_a.screen else {
        panic!("still the conflict");
    };
    assert!(!screen.resolving);
    let notice = at_a.notice().unwrap();
    assert_eq!(
        (notice.kind, &notice.cause),
        (NoticeKind::Error, &Cause::DamagedCopy)
    );
    assert!(at_a.choose_version(1).is_some(), "it can be chosen again");
}

fn write_bad_copy(root: &Path, name: &str) -> String {
    let id = this_device(&root.parent().unwrap().join(format!("id-{name}")))
        .unwrap()
        .id;
    fs::write(
        root.join("data").join(format!("{id}.db")),
        b"not a database",
    )
    .unwrap();
    format!("data/{id}.db")
}

#[test]
fn a_damaged_copy_is_told_by_name_and_the_workspace_opens_anyway() {
    let env = env();
    let a = machine(env.base(), "a");
    let root = env.ws_parent.join("w");
    let mut first = session_on(&a);
    first.create(&root);
    let file = write_bad_copy(&root, "x");
    let session = open_on(&a, &root);
    assert_eq!(open_name(&session), Some("w"));
    let notice = session.notice().unwrap();
    assert_eq!(notice.kind, NoticeKind::Warning);
    assert!(notice.text(Language::Es).contains(&file));
    assert!(notice.text(Language::Es).contains("dañada"));
    assert!(notice.text(Language::En).contains("damaged"));
}

#[test]
fn several_copies_with_problems_are_one_sentence_and_show_with_the_loaded_notice() {
    let env = env();
    let (a, b) = (machine(env.base(), "a"), machine(env.base(), "b"));
    let root = env.ws_parent.join("w");
    let mut at_a = session_on(&a);
    at_a.create(&root);
    change_day(&mut at_a, Weekday::Saturday);
    publish(&mut at_a);
    for name in ["x", "y", "z"] {
        write_bad_copy(&root, name);
    }
    let at_b = open_on(&b, &root);
    assert_eq!(at_b.first_weekday(), Weekday::Saturday);
    let kinds: Vec<_> = at_b.notices().iter().map(|n| n.kind).collect();
    assert_eq!(kinds, [NoticeKind::Info, NoticeKind::Warning]);
    assert_eq!(at_b.notices()[1].cause, Cause::CopyProblems { count: 3 });
    assert!(at_b.notices()[1].text(Language::Es).contains("3 copias"));
}

#[test]
fn the_problems_of_the_copies_are_also_shown_with_the_conflict() {
    let env = env();
    let (a, _b, root) = diverged(env.base());
    let file = write_bad_copy(&root, "x");
    let at_a = open_on(&a, &root);
    assert!(matches!(at_a.screen, Screen::Conflict(_)));
    assert!(at_a.notice().unwrap().text(Language::Es).contains(&file));
}

#[test]
fn without_this_computers_identity_nothing_can_be_opened() {
    let env = env();
    let mut session = Session::with_device(env.dirs.clone(), None, Err("the disk is full".into()));
    let told = |session: &Session| {
        let notice = session.notice().unwrap();
        assert_eq!(notice.kind, NoticeKind::Error);
        notice.text(Language::En)
    };
    assert!(told(&session).contains("the disk is full"));
    session.create(&env.ws_parent.join("w"));
    assert!(matches!(session.screen, Screen::Welcome));
    assert!(session.opening().is_none());
    assert!(told(&session).contains("no workspace can be opened"));
    assert!(!env.ws_parent.join("w").exists());
}

#[test]
fn the_last_workspace_is_reopened_once_and_in_the_background() {
    let env = env();
    let root = env.ws_parent.join("w");
    Session::start(env.dirs.clone(), None).create(&root);
    let mut session = Session::new(env.dirs.clone(), None);
    // Nothing is read until the opening is started and run.
    assert!(matches!(session.screen, Screen::Welcome));
    let started = session.begin_last_workspace().expect("a last workspace");
    assert!(session.opening().is_some());
    assert!(session.begin_last_workspace().is_none());
    let opened = crate::app::work::open_job(started.request);
    assert!(session.finish_open(started.token, opened, &Moment::now()));
    assert_eq!(open_name(&session), Some("w"));
    assert!(session.opening().is_none());
}

#[test]
fn the_result_of_an_opening_that_was_cancelled_or_replaced_is_dropped() {
    let env = env();
    let (a, b) = (env.ws_parent.join("a"), env.ws_parent.join("b"));
    let mut session = session_on(&machine(env.base(), "m"));
    let first = session.begin_create(&a).unwrap();
    session.reveal_opening(first.token);
    assert!(session.opening().unwrap().visible);
    session.cancel_opening();
    assert!(session.opening().is_none());
    let late = crate::app::work::open_job(first.request);
    assert!(!session.finish_open(first.token, late, &Moment::now()));
    assert!(matches!(session.screen, Screen::Welcome));

    // A second opening while the first is slow: the second wins.
    let slow = session.begin_create(&a).unwrap();
    let fast = session.begin_create(&b).unwrap();
    assert!(!session.opening().unwrap().visible);
    session.reveal_opening(slow.token);
    assert!(!session.opening().unwrap().visible, "only the current one");
    let fast_done = crate::app::work::open_job(fast.request);
    assert!(session.finish_open(fast.token, fast_done, &Moment::now()));
    let slow_done = crate::app::work::open_job(slow.request);
    assert!(!session.finish_open(slow.token, slow_done, &Moment::now()));
    assert_eq!(open_name(&session), Some("b"));
}

#[test]
fn a_failure_while_starting_says_it_was_the_last_workspace() {
    let env = env();
    let root = env.ws_parent.join("gone");
    let a = machine(env.base(), "a");
    let mut first = session_on(&a);
    first.create(&root);
    fs::remove_dir_all(&root).unwrap();
    let mut session = session_on(&a);
    let started = session.begin_last_workspace().unwrap();
    let opened = crate::app::work::open_job(started.request);
    assert!(session.finish_open(started.token, opened, &Moment::now()));
    let notice = session.notice().unwrap();
    assert_eq!(notice.kind, NoticeKind::Warning);
    assert!(matches!(notice.cause, Cause::LastWorkspaceFailed { .. }));
}

#[test]
fn a_failed_publication_is_told_and_a_later_one_that_works_clears_it() {
    let env = env();
    let mut session = session_on(&machine(env.base(), "a"));
    session.picker_failed();
    session.publish_failed();
    session.publish_failed();
    let causes: Vec<_> = session.notices().iter().map(|n| n.cause.clone()).collect();
    assert_eq!(causes, [Cause::PickerFailed, Cause::PublishFailed]);
    assert_eq!(session.notices()[1].kind, NoticeKind::Warning);
    session.publish_succeeded();
    assert_eq!(session.notices().len(), 1);
    // The other notices are still there.
    assert_eq!(session.notice().unwrap().cause, Cause::PickerFailed);
}

#[test]
fn the_errors_of_the_core_have_a_text_a_person_understands() {
    use open_productivity_core::DatabaseError as E;
    let errors = [
        E::NewerSchema {
            found: 9,
            supported: 2,
        },
        E::OtherWorkspace,
        E::WorkspaceUnavailable,
        E::StaleArrival,
        E::InvalidChoice,
        E::DamagedCopy("integrity check".into()),
        E::NotInWal,
        E::UpgradeBackup("disk full".into()),
        E::Io(std::io::Error::other("disk")),
    ];
    for error in &errors {
        let cause = Cause::from(error);
        for l in Language::ALL {
            let text = text::cause(l, &cause);
            // No Rust: the technical wording stays in stderr.
            assert!(!text.contains("WAL") && !text.contains("arrival"), "{text}");
            assert!(!text.is_empty());
        }
    }
    assert_eq!(
        Cause::from(&E::OtherWorkspace),
        Cause::DatabaseOtherWorkspace
    );
    assert_eq!(Cause::from(&E::DamagedCopy("x".into())), Cause::DamagedCopy);
}

// ---------------------------------------------------------------------------------------
// What was done and what can be undone

#[test]
fn what_was_done_goes_to_the_notice_at_the_bottom_and_problems_to_the_top() {
    let env = env();
    let mut session = Session::start(env.dirs.clone(), None);
    session.create(&env.ws_parent.join("A"));
    let id = session.add_task_on("one", None).unwrap();
    session.set_task_completed(&id, true, &jiff::ZonedDateTime::now());
    assert!(session.notices().is_empty());
    let toast = session.toast().unwrap().clone();
    assert_eq!(
        toast.notice.cause,
        Cause::Completed {
            title: "one".into()
        }
    );
    assert!(toast.undo);
    // A new one replaces it, and says so with a new number.
    session.set_task_completed(&id, false, &jiff::ZonedDateTime::now());
    let next = session.toast().unwrap();
    assert!(next.seq > toast.seq);
    assert_eq!(
        next.notice.cause,
        Cause::Reopened {
            title: "one".into()
        }
    );
    // A problem is not an event: it stays among the notices of the top.
    session.picker_failed();
    assert_eq!(session.notices().len(), 1);
    assert!(session.toast().is_some());
    session.dismiss_notice(0);
    assert!(session.notices().is_empty());
    assert!(session.toast().is_some(), "closing one leaves the other");
}

#[test]
fn only_the_last_twenty_actions_are_kept_and_undone_from_the_last() {
    let env = env();
    let mut session = Session::start(env.dirs.clone(), None);
    session.create(&env.ws_parent.join("A"));
    let now = Moment::now();
    let ids: Vec<_> = (0..UNDO_LIMIT + 3)
        .map(|n| session.add_task_on(&format!("t{n}"), None).unwrap())
        .collect();
    for id in &ids {
        session.set_task_completed(id, true, &now.zoned());
    }
    assert_eq!(session.undo_count(), UNDO_LIMIT);
    for id in ids.iter().rev().take(UNDO_LIMIT) {
        assert_eq!(session.undo_last(&now), vec![*id]);
    }
    assert!(!session.can_undo());
    assert!(session.undo_last(&now).is_empty());
    assert_eq!(
        session
            .tasks()
            .iter()
            .filter(|t| t.completed_at.is_some())
            .count(),
        3
    );
}

#[test]
fn opening_another_workspace_forgets_what_could_be_undone() {
    let env = env();
    let mut session = Session::start(env.dirs.clone(), None);
    let root = env.ws_parent.join("A");
    session.create(&root);
    let id = session.add_task_on("one", None).unwrap();
    session.delete_task(&id);
    assert!(session.can_undo() && session.toast().is_some());
    session.leave();
    assert!(!session.can_undo() && session.toast().is_none());
    session.open(&root);
    assert!(!session.can_undo(), "also when it is the same one");
    assert!(session.undo_last(&Moment::now()).is_empty());
    assert!(session.tasks().is_empty());
}
