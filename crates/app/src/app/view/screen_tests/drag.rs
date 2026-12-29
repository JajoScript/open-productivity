// SPDX-License-Identifier: GPL-3.0-or-later

//! Dragging with the pointer: ordering rows, dropping them on the panel, ordering and nesting
//! groups, what cancels it and the lists that scroll by themselves.

use gpui_kit::test::TestEventExt as _;
use gpui_kit::{App, MouseButton, Point};
use open_productivity_core::{GroupId, TaskId};

use super::groups::{group, open, seed, shown};
use super::tasks::{add, click, has_focus, key, row};
use super::*;
use crate::design::scale::{CONTROL_GAP, GROUP_INDENT, ITEM_GAP, SUBGROUP_INDENT};
use crate::screens::tasks::task_panel::{group_chevron_id, group_row_id};
use crate::state::{Section, TaskList};

const FRAME: Duration = Duration::from_millis(16);

/// A point `fraction` of the way down an element, at its middle.
fn at(app: &mut Started, id: impl Into<ElementId>, fraction: f32) -> Point<Pixels> {
    let id = id.into();
    app.cx.update(|window, _| {
        let bounds = window.find(id).bounds();
        point(
            bounds.center().x,
            bounds.top() + bounds.size.height * fraction,
        )
    })
}

fn task_at(app: &mut Started, title: &str, fraction: f32) -> Point<Pixels> {
    let id = row(app, title);
    at(app, id, fraction)
}

fn group_at(app: &mut Started, name: &str, fraction: f32) -> Point<Pixels> {
    let id = group_row_id(group(app, name));
    at(app, id, fraction)
}

/// Presses at `from` and moves to `to`, without letting go.
pub(super) fn hold(app: &mut Started, from: Point<Pixels>, to: Point<Pixels>) {
    app.cx.update(|window, cx| {
        window.pointer_move(from, None, cx);
        window.pointer_down(from, MouseButton::Left, cx);
        // Past the threshold first, as a hand does.
        window.pointer_move(point(from.x, from.y + px(8.)), Some(MouseButton::Left), cx);
        window.pointer_move(to, Some(MouseButton::Left), cx);
    });
    app.frame();
}

fn move_to(app: &mut Started, to: Point<Pixels>) {
    app.cx.update(|window, cx| {
        window.pointer_move(to, Some(MouseButton::Left), cx);
    });
    app.frame();
}

pub(super) fn release(app: &mut Started, at: Point<Pixels>) {
    app.cx.update(|window, cx| {
        window.pointer_up(at, MouseButton::Left, cx);
    });
    app.cx.run_until_parked();
    app.frame();
}

pub(super) fn drag(app: &mut Started, from: Point<Pixels>, to: Point<Pixels>) {
    hold(app, from, to);
    release(app, to);
}

/// Lets `time` pass, delivering one display frame at a time.
pub(super) fn run_frames(app: &mut Started, time: Duration) {
    for _ in 0..time.as_millis() / FRAME.as_millis() {
        app.cx.executor().advance_clock(FRAME);
        app.cx.update(|window, cx| {
            window.simulate_next_frame(cx);
        });
        app.cx.run_until_parked();
    }
    app.frame();
}

fn dragging(app: &mut Started) -> bool {
    app.cx.update(|_, cx: &mut App| cx.has_active_drag())
}

/// Whether the line of a destination is drawn, and where.
pub(super) fn line(app: &mut Started) -> Option<Bounds<Pixels>> {
    app.present("drag-line")
        .then(|| app.cx.update(|window, _| window.find("drag-line").bounds()))
}

fn into(app: &mut Started) -> Option<Option<GroupId>> {
    app.view.read_with(app.cx, |v, _| v.drop_into())
}

fn said(app: &mut Started) -> String {
    app.view
        .read_with(app.cx, |v, _| v.announcement.to_string())
}

fn section(app: &mut Started) -> Section {
    app.view.read_with(app.cx, |v, _| v.session.section)
}

fn detail(app: &mut Started) -> Option<TaskId> {
    app.view.read_with(app.cx, |v, _| v.detail_id())
}

/// The group of a task, by name, and its position in it.
fn place(app: &mut Started, title: &str) -> (Option<String>, i64) {
    app.view.read_with(app.cx, |v, _| {
        let task = v.session.tasks().iter().find(|t| t.title == title).unwrap();
        let group = task
            .group
            .map(|id| v.session.group(id).unwrap().name.clone());
        (group, task.position)
    })
}

/// The tree as it is kept: each top group with its subgroups.
fn tree(app: &mut Started) -> Vec<(String, Vec<String>)> {
    app.view.read_with(app.cx, |v, _| {
        let groups = v.session.groups();
        groups
            .iter()
            .filter(|group| group.parent.is_none())
            .map(|top| {
                let under = groups
                    .iter()
                    .filter(|group| group.parent == Some(top.id))
                    .map(|group| group.name.clone())
                    .collect();
                (top.name.clone(), under)
            })
            .collect()
    })
}

fn of(tree: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
    tree.iter()
        .map(|(top, under)| {
            (
                top.to_string(),
                under.iter().map(|name| name.to_string()).collect(),
            )
        })
        .collect()
}

fn expand(app: &mut Started, name: &str) {
    let chevron = group_chevron_id(group(app, name));
    click(app, chevron);
}

fn go_to_group(app: &mut Started, name: &str) {
    let id = group_row_id(group(app, name));
    click(app, id);
}

#[gpui_kit::test]
fn rows_of_the_inbox_are_ordered_by_dragging(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = open(cx, &tmp, locale, BIG);
        add(&mut app, "Banco");
        add(&mut app, "Correo");
        add(&mut app, "Fotos");
        assert_eq!(shown(&mut app), ["Dentista", "Banco", "Correo", "Fotos"]);

        // Downwards, with the line under where it goes.
        let from = task_at(&mut app, "Dentista", 0.5);
        let to = task_at(&mut app, "Correo", 0.8);
        hold(&mut app, from, to);
        assert!(dragging(&mut app));
        assert!(app.present("drag-copy"));
        let under = row(&mut app, "Correo");
        let under = app.cx.update(|window, _| window.find(under).bounds());
        let drawn = line(&mut app).expect("a line");
        assert_eq!(drawn.size.height, px(2.));
        assert!(
            (drawn.center().y - under.bottom()).abs() <= px(2.),
            "{drawn:?}"
        );
        release(&mut app, to);
        assert!(!dragging(&mut app));
        assert!(!app.present("drag-line"));
        assert!(!app.present("drag-copy"));
        assert_eq!(shown(&mut app), ["Banco", "Correo", "Dentista", "Fotos"]);
        assert_eq!(said(&mut app), text::moved_to(language, "Dentista", 3, 4));
        let moved = row(&mut app, "Dentista");
        assert!(has_focus(&mut app, moved));
        // Letting go over a row does not open it.
        assert_eq!(detail(&mut app), None);

        // Upwards.
        let from = task_at(&mut app, "Fotos", 0.5);
        let to = task_at(&mut app, "Banco", 0.2);
        drag(&mut app, from, to);
        assert_eq!(shown(&mut app), ["Fotos", "Banco", "Correo", "Dentista"]);

        // Onto itself there is no line, nothing changes and nothing opens.
        let from = task_at(&mut app, "Banco", 0.3);
        let to = task_at(&mut app, "Banco", 0.9);
        hold(&mut app, from, to);
        assert!(line(&mut app).is_none());
        release(&mut app, to);
        assert_eq!(shown(&mut app), ["Fotos", "Banco", "Correo", "Dentista"]);
        assert_eq!(detail(&mut app), None);
    }
}

#[gpui_kit::test]
fn the_order_made_by_dragging_is_there_when_opened_again(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    add(&mut app, "Banco");
    let from = task_at(&mut app, "Banco", 0.5);
    let to = task_at(&mut app, "Dentista", 0.2);
    drag(&mut app, from, to);
    let from = group_at(&mut app, "Universidad", 0.5);
    let to = group_at(&mut app, "Hogar", 0.2);
    drag(&mut app, from, to);

    let mut again = Session::start(dirs(&tmp), None);
    again.open(&tmp.path().join("ws").join("Mine"));
    let inbox: Vec<_> = open_productivity_core::task_lists::inbox(again.tasks())
        .iter()
        .map(|task| task.title.clone())
        .collect();
    assert_eq!(inbox, ["Banco", "Dentista"]);
    assert_eq!(again.groups()[0].name, "Universidad");
}

#[gpui_kit::test]
fn a_click_and_a_wobble_still_open(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    let from = task_at(&mut app, "Dentista", 0.5);
    app.cx.update(|window, cx| {
        window.pointer_move(from, None, cx);
        window.pointer_down(from, MouseButton::Left, cx);
        window.pointer_move(point(from.x + px(1.), from.y), Some(MouseButton::Left), cx);
        assert!(!cx.has_active_drag());
    });
    release(&mut app, from);
    assert!(detail(&mut app).is_some());
    let home = group_at(&mut app, "Hogar", 0.5);
    app.cx.update(|window, cx| {
        window.pointer_move(home, None, cx);
        window.pointer_down(home, MouseButton::Left, cx);
        assert!(!cx.has_active_drag());
    });
    release(&mut app, home);
    let home = group(&mut app, "Hogar");
    assert_eq!(section(&mut app), Section::Tasks(TaskList::Group(home)));
}

#[gpui_kit::test]
fn the_box_and_completed_rows_do_not_drag(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    add(&mut app, "Banco");
    let check = super::tasks::mark(&mut app, "Dentista");
    let from = at(&mut app, check, 0.5);
    let to = task_at(&mut app, "Banco", 0.8);
    hold(&mut app, from, to);
    assert!(!dragging(&mut app));
    release(&mut app, to);
    assert_eq!(shown(&mut app), ["Dentista", "Banco"]);

    expand(&mut app, "Hogar");
    go_to_group(&mut app, "Cocina");
    click(&mut app, "tasks-completed-toggle");
    let from = task_at(&mut app, "Comprar gas", 0.5);
    let to = task_at(&mut app, "Limonero", 0.2);
    hold(&mut app, from, to);
    assert!(!dragging(&mut app));
    release(&mut app, to);
}

#[gpui_kit::test]
fn rows_change_of_section_in_a_group_even_to_the_empty_ones(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    go_to_group(&mut app, "Hogar");
    let cocina = Some("Cocina".to_string());

    // From the group's own into a subgroup, between its two.
    let from = task_at(&mut app, "Arriendo", 0.5);
    let to = task_at(&mut app, "Refrigerador", 0.2);
    drag(&mut app, from, to);
    assert_eq!(place(&mut app, "Arriendo"), (cocina.clone(), 1));
    assert_eq!(
        shown(&mut app),
        ["Ampolleta", "Limonero", "Arriendo", "Refrigerador"]
    );
    let moved = row(&mut app, "Arriendo");
    assert!(has_focus(&mut app, moved));

    // Into the empty one, on its heading.
    let from = task_at(&mut app, "Limonero", 0.5);
    let to = at(&mut app, ("tasks-day", 2_usize), 0.5);
    hold(&mut app, from, to);
    assert!(line(&mut app).is_some());
    release(&mut app, to);
    assert_eq!(place(&mut app, "Limonero"), (Some("Oficina".into()), 0));

    // Every one of the group's own leaves it, and one comes back to it.
    let from = task_at(&mut app, "Ampolleta", 0.5);
    let to = task_at(&mut app, "Refrigerador", 0.8);
    drag(&mut app, from, to);
    assert_eq!(place(&mut app, "Ampolleta").0, cocina);
    assert_eq!(
        shown(&mut app),
        ["Arriendo", "Refrigerador", "Ampolleta", "Limonero"]
    );
    let from = task_at(&mut app, "Ampolleta", 0.5);
    // With none of its own, the first heading is the one of "Cocina".
    let above = at(&mut app, ("tasks-day", 0_usize), 0.);
    let to = point(above.x, above.y - px(12.));
    hold(&mut app, from, to);
    assert!(line(&mut app).is_some());
    release(&mut app, to);
    assert_eq!(place(&mut app, "Ampolleta"), (Some("Hogar".into()), 0));
}

#[gpui_kit::test]
fn a_row_dropped_on_the_panel_goes_to_the_end_of_it(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = open(cx, &tmp, locale, BIG);
        add(&mut app, "Banco");
        // To a group: its row is marked, with no line.
        let from = task_at(&mut app, "Dentista", 0.5);
        let to = group_at(&mut app, "Universidad", 0.5);
        hold(&mut app, from, to);
        let university = group(&mut app, "Universidad");
        assert_eq!(into(&mut app), Some(Some(university)));
        assert!(line(&mut app).is_none());
        release(&mut app, to);
        assert_eq!(place(&mut app, "Dentista"), (Some("Universidad".into()), 1));
        assert_eq!(said(&mut app), text::moved_to(language, "Dentista", 2, 2));
        assert_eq!(shown(&mut app), ["Banco"]);
        // It left the list: the focus went on to the one in its place.
        let next = row(&mut app, "Banco");
        assert!(has_focus(&mut app, next));

        // To a subgroup, from All.
        expand(&mut app, "Hogar");
        key(&mut app, "ctrl-4");
        let from = task_at(&mut app, "Banco", 0.5);
        let to = group_at(&mut app, "Oficina", 0.5);
        drag(&mut app, from, to);
        assert_eq!(place(&mut app, "Banco"), (Some("Oficina".into()), 0));

        // To the inbox, from All.
        let from = task_at(&mut app, "Banco", 0.5);
        let to = at(&mut app, "nav-inbox", 0.5);
        hold(&mut app, from, to);
        assert_eq!(into(&mut app), Some(None));
        release(&mut app, to);
        assert_eq!(place(&mut app, "Banco").0, None);

        // Where it already is, and on the lists that are not places, there is nothing.
        for target in ["nav-inbox", "nav-today", "nav-scheduled", "nav-all"] {
            let from = task_at(&mut app, "Banco", 0.5);
            let to = at(&mut app, target, 0.5);
            let before = place(&mut app, "Banco");
            app.view.update(app.cx, |v, _| v.announcement = "".into());
            hold(&mut app, from, to);
            assert_eq!(into(&mut app), None, "{target}");
            assert!(line(&mut app).is_none());
            release(&mut app, to);
            assert_eq!(place(&mut app, "Banco"), before);
            assert_eq!(said(&mut app), "");
        }
        // And All is not ordered by hand.
        let from = task_at(&mut app, "Informe", 0.5);
        let to = task_at(&mut app, "Banco", 0.2);
        hold(&mut app, from, to);
        assert!(line(&mut app).is_none());
        release(&mut app, to);
        assert_eq!(section(&mut app), Section::Tasks(TaskList::All));
    }
}

#[gpui_kit::test]
fn a_row_of_today_can_be_dropped_on_a_group(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    key(&mut app, "ctrl-1");
    add(&mut app, "Hoy mismo");
    let from = task_at(&mut app, "Hoy mismo", 0.5);
    let to = group_at(&mut app, "Universidad", 0.5);
    drag(&mut app, from, to);
    assert_eq!(place(&mut app, "Hoy mismo").0, Some("Universidad".into()));
    // Still of today.
    assert_eq!(shown(&mut app), ["Hoy mismo"]);
}

#[gpui_kit::test]
fn a_closed_group_opens_under_a_row_held_over_it(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    let from = task_at(&mut app, "Dentista", 0.5);
    let to = group_at(&mut app, "Hogar", 0.5);
    hold(&mut app, from, to);
    run_frames(&mut app, Duration::from_millis(500));
    let office = group(&mut app, "Oficina");
    assert!(!app.present(group_row_id(office)));
    run_frames(&mut app, Duration::from_millis(400));
    assert!(app.present(group_row_id(office)));
    let to = group_at(&mut app, "Oficina", 0.5);
    move_to(&mut app, to);
    release(&mut app, to);
    assert_eq!(place(&mut app, "Dentista").0, Some("Oficina".into()));
}

#[gpui_kit::test]
fn groups_are_ordered_nested_and_taken_out_by_dragging(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = open(cx, &tmp, locale, BIG);
        // Before another.
        let from = group_at(&mut app, "Universidad", 0.5);
        let to = group_at(&mut app, "Hogar", 0.2);
        hold(&mut app, from, to);
        assert!(line(&mut app).is_some());
        release(&mut app, to);
        assert_eq!(
            tree(&mut app),
            of(&[("Universidad", &[]), ("Hogar", &["Cocina", "Oficina"])])
        );
        assert_eq!(
            said(&mut app),
            text::moved_to(language, "Universidad", 1, 2)
        );
        let moved = group_row_id(group(&mut app, "Universidad"));
        assert!(has_focus(&mut app, moved));

        // Into another, which opens.
        let from = group_at(&mut app, "Universidad", 0.5);
        let to = group_at(&mut app, "Hogar", 0.5);
        hold(&mut app, from, to);
        let home = group(&mut app, "Hogar");
        assert_eq!(into(&mut app), Some(Some(home)));
        release(&mut app, to);
        assert_eq!(
            tree(&mut app),
            of(&[("Hogar", &["Cocina", "Oficina", "Universidad"])])
        );
        let nested = group_row_id(group(&mut app, "Universidad"));
        assert!(app.present(nested.clone()));

        // Among subgroups: the line has their indent.
        let from = group_at(&mut app, "Universidad", 0.5);
        let to = group_at(&mut app, "Cocina", 0.2);
        hold(&mut app, from, to);
        let cocina = group_row_id(group(&mut app, "Cocina"));
        let left = app
            .cx
            .update(|window, _| window.find(cocina).bounds().left());
        let drawn = line(&mut app).unwrap();
        release(&mut app, to);
        assert_eq!(
            tree(&mut app),
            of(&[("Hogar", &["Universidad", "Cocina", "Oficina"])])
        );

        // Out, after the last one, by how far left the pointer is.
        let from = group_at(&mut app, "Universidad", 0.5);
        let last = group_at(&mut app, "Oficina", 0.85);
        let panel = app
            .cx
            .update(|window, _| window.find("task-panel").bounds());
        let to = point(panel.left() + px(GROUP_INDENT), last.y);
        hold(&mut app, from, to);
        let out = line(&mut app).unwrap();
        assert_eq!(drawn.left() - out.left(), px(SUBGROUP_INDENT), "{left:?}");
        release(&mut app, to);
        assert_eq!(
            tree(&mut app),
            of(&[("Hogar", &["Cocina", "Oficina"]), ("Universidad", &[])])
        );

        // A subgroup to the empty room under the tree.
        let from = group_at(&mut app, "Cocina", 0.5);
        let below = group_at(&mut app, "Universidad", 1.);
        drag(&mut app, from, point(below.x, below.y + px(40.)));
        assert_eq!(
            tree(&mut app),
            of(&[
                ("Hogar", &["Oficina"]),
                ("Universidad", &[]),
                ("Cocina", &[])
            ])
        );
    }
}

#[gpui_kit::test]
fn a_group_is_dragged_in_the_panel_over_the_list_without_closing_it(cx: &mut TestAppContext) {
    for window in [SMALL, MEDIUM] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = open(cx, &tmp, "es", window);
        click(&mut app, "lists");
        let from = group_at(&mut app, "Universidad", 0.5);
        let to = group_at(&mut app, "Hogar", 0.2);
        hold(&mut app, from, to);
        assert!(dragging(&mut app));
        assert!(app.present("task-panel"));
        release(&mut app, to);
        app.frame();
        assert!(app.present("task-panel"));
        assert_eq!(tree(&mut app)[0].0, "Universidad");
    }
}

#[gpui_kit::test]
fn a_group_with_subgroups_only_moves_in_the_top_level(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    let before = tree(&mut app);
    let from = group_at(&mut app, "Hogar", 0.5);
    let to = group_at(&mut app, "Universidad", 0.5);
    hold(&mut app, from, to);
    assert_eq!(into(&mut app), None);
    assert!(line(&mut app).is_none());
    release(&mut app, to);
    assert_eq!(tree(&mut app), before);
    // A press that ends as a drop does not open the group.
    assert_eq!(section(&mut app), Section::Tasks(TaskList::Inbox));
    let from = group_at(&mut app, "Hogar", 0.5);
    let to = group_at(&mut app, "Universidad", 0.85);
    drag(&mut app, from, to);
    assert_eq!(
        tree(&mut app),
        of(&[("Universidad", &[]), ("Hogar", &["Cocina", "Oficina"])])
    );
}

#[gpui_kit::test]
fn a_group_is_not_moved_next_to_one_of_its_name(cx: &mut TestAppContext) {
    for (locale, language) in [("es", Language::Es), ("en-US", Language::En)] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = open(cx, &tmp, locale, BIG);
        app.view.update(app.cx, |v, _| {
            v.session.add_group("cocina", None).unwrap();
        });
        app.view.update(app.cx, |_, cx| cx.notify());
        app.frame();
        let before = tree(&mut app);
        let from = group_at(&mut app, "cocina", 0.5);
        let to = group_at(&mut app, "Hogar", 0.5);
        drag(&mut app, from, to);
        assert_eq!(tree(&mut app), before);
        let told = app.view.read_with(app.cx, |v, _| {
            v.session
                .notices()
                .iter()
                .map(|notice| notice.text(language))
                .collect::<Vec<_>>()
        });
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(
            told[0],
            text::cause(language, &crate::state::cause::Cause::GroupNameTaken)
        );
    }
}

#[gpui_kit::test]
fn escape_cancels_the_drag_and_leaves_the_detail_open(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    add(&mut app, "Banco");
    let banco = row(&mut app, "Banco");
    click(&mut app, banco);
    let shown_detail = detail(&mut app);
    assert!(shown_detail.is_some());
    let from = task_at(&mut app, "Dentista", 0.5);
    let to = task_at(&mut app, "Banco", 0.8);
    hold(&mut app, from, to);
    assert!(line(&mut app).is_some());
    key(&mut app, "escape");
    assert!(!dragging(&mut app));
    assert!(line(&mut app).is_none());
    assert_eq!(detail(&mut app), shown_detail);
    release(&mut app, to);
    assert_eq!(shown(&mut app), ["Dentista", "Banco"]);
    assert_eq!(detail(&mut app), shown_detail);
    assert!(app.present("task-panel"));
    // With nothing dragged, Esc closes the detail as always.
    key(&mut app, "escape");
    assert_eq!(detail(&mut app), None);
}

#[gpui_kit::test]
fn letting_go_outside_the_window_changes_nothing(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", BIG);
    add(&mut app, "Banco");
    let from = task_at(&mut app, "Dentista", 0.5);
    let outside = point(px(BIG.0 + 50.), px(300.));
    drag(&mut app, from, outside);
    assert!(!dragging(&mut app));
    assert_eq!(shown(&mut app), ["Dentista", "Banco"]);
    assert_eq!(detail(&mut app), None);
}

#[gpui_kit::test]
fn with_the_panel_hidden_the_list_is_still_ordered(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    let mut app = open(cx, &tmp, "es", SMALL);
    add(&mut app, "Banco");
    assert!(!app.present("task-panel"));
    let from = task_at(&mut app, "Banco", 0.5);
    let to = task_at(&mut app, "Dentista", 0.2);
    drag(&mut app, from, to);
    assert!(!app.present("task-panel"));
    assert_eq!(shown(&mut app), ["Banco", "Dentista"]);
}

#[gpui_kit::test]
fn the_list_and_the_panel_scroll_by_themselves_near_their_edges(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    seed(&tmp);
    {
        let mut session = Session::start(dirs(&tmp), None);
        session.create(&tmp.path().join("ws").join("Mine"));
        for n in 0..30 {
            session
                .add_task_in(&format!("Tarea {n}"), None, None)
                .unwrap();
            session.add_group(&format!("Grupo {n}"), None).unwrap();
        }
    }
    let mut app = open(cx, &tmp, "es", BIG);
    let offsets = |app: &mut Started| {
        app.view.read_with(app.cx, |v, _| {
            (v.task_scroll.offset().y, v.panel.scroll.offset().y)
        })
    };
    let list = app
        .cx
        .update(|window, _| window.find("tasks-list").bounds());
    let from = task_at(&mut app, "Dentista", 0.5);
    let near = point(list.center().x, list.bottom() - px(8.));
    hold(&mut app, from, near);
    assert_eq!(offsets(&mut app).0, px(0.));
    // The pointer stays still while time passes.
    run_frames(&mut app, Duration::from_millis(300));
    assert!(offsets(&mut app).0 < px(-50.), "{:?}", offsets(&mut app));
    assert_eq!(offsets(&mut app).1, px(0.));
    // The destination follows what is under the pointer.
    let drawn = line(&mut app).expect("a line");
    assert!(drawn.top() > list.center().y);
    // Back to the top edge.
    let down = offsets(&mut app).0;
    move_to(&mut app, point(near.x, list.top() + px(4.)));
    run_frames(&mut app, Duration::from_millis(100));
    assert!(offsets(&mut app).0 > down);
    key(&mut app, "escape");
    let stopped = offsets(&mut app);
    run_frames(&mut app, Duration::from_secs(1));
    assert_eq!(offsets(&mut app), stopped);
    release(&mut app, near);

    // The panel, with a group.
    let panel = app
        .cx
        .update(|window, _| window.find("task-panel").bounds());
    let from = group_at(&mut app, "Hogar", 0.5);
    let near = point(panel.center().x, panel.bottom() - px(8.));
    let list_offset = offsets(&mut app).0;
    hold(&mut app, from, near);
    run_frames(&mut app, Duration::from_millis(300));
    assert!(offsets(&mut app).1 < px(-50.), "{:?}", offsets(&mut app));
    assert_eq!(offsets(&mut app).0, list_offset);
    release(&mut app, near);
}

/// Holds what is at `from` against the far corner and each far edge: the copy stays whole
/// inside the window.
fn copy_stays_inside(app: &mut Started, from: Point<Pixels>, window: (f32, f32), what: &str) {
    let (w, h) = window;
    for to in [
        point(px(w - 4.), from.y),
        point(from.x, px(h - 4.)),
        point(px(w - 4.), px(h - 4.)),
    ] {
        hold(app, from, to);
        let copy = app.cx.update(|window, _| window.find("drag-copy").bounds());
        assert!(
            copy.left() >= px(0.)
                && copy.top() >= px(0.)
                && copy.right() <= px(w)
                && copy.bottom() <= px(h),
            "{what} at {to:?}: {copy:?}"
        );
        // Under the pointer there is the destination.
        assert!(!copy.contains(&to), "{what} covers the pointer at {to:?}");
        key(app, "escape");
        release(app, to);
    }
}

#[gpui_kit::test]
fn the_copy_of_a_task_or_a_group_stays_inside_the_window(cx: &mut TestAppContext) {
    for window in [BIG, SMALL] {
        let tmp = tempfile::tempdir().unwrap();
        seed(&tmp);
        let mut app = open(cx, &tmp, "es", window);
        let from = task_at(&mut app, "Dentista", 0.5);
        copy_stays_inside(&mut app, from, window, "a task");
        // Away from the edges it goes right under the pointer, as before.
        let to = point(from.x - px(80.), from.y + px(40.));
        hold(&mut app, from, to);
        let copy = app.cx.update(|window, _| window.find("drag-copy").bounds());
        let under = point(to.x + px(ITEM_GAP), to.y + px(CONTROL_GAP));
        // To the pixel: the layout rounds.
        assert!(
            (copy.left() - under.x).abs() < px(1.) && (copy.top() - under.y).abs() < px(1.),
            "{copy:?} and not at {under:?}"
        );
        key(&mut app, "escape");
        release(&mut app, to);
        if !app.present("task-panel") {
            click(&mut app, "lists");
        }
        let from = group_at(&mut app, "Hogar", 0.5);
        copy_stays_inside(&mut app, from, window, "a group");
    }
}
