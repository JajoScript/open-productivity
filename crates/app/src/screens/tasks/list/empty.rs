// SPDX-License-Identifier: GPL-3.0-or-later

//! A list with nothing pending: an illustration of squares and what it says, in place of
//! an empty page. Which one and its counts are decided by `core::empty_list`; this draws it.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::StyledExt as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, Entity, FontWeight, Pixels, Role, SharedString, Subscription,
    TestSupportExt as _, Window, canvas, div, px, relative,
};

use open_productivity_core::empty_list::{EmptyList, ListKind};
use open_productivity_core::{Group, Task};

use crate::app::view::AppView;
use crate::components::controls::button::{Action, Kind};
use crate::components::parts::{label_text, title};
use crate::components::scene_view::{Look, SceneView};
use crate::design::scale::*;
use crate::design::scenes::{MAX_FIREWORKS, Scene};
use crate::design::theme::{self, Palette, color};
use crate::screens::layout;
use crate::state::TaskList;
use crate::text;

/// Heights of the approved mock-up: the picture of each scene in a wide window and in a
/// narrow one (squares of 4 px and of 3 px).
const PICTURE: f32 = 368.;
const PICTURE_NARROW: f32 = 210.;
const HOW: f32 = 272.;
const HOW_NARROW: f32 = 174.;
/// What is under or beside a picture, measured on the mock-up: it is never given up for the
/// picture. The "Completed" row is counted apart.
const HOW_REST: f32 = 62. + 116. + 68.;
const HOW_REST_NARROW: f32 = 76. + 60. + 20.;
const MESSAGE_REST: f32 = 116.;
const MESSAGE_REST_NARROW: f32 = 95. + 20.;
const NEXT_ROW: f32 = 52.;
/// The row of "Completed" with the space around it, which stays reachable.
const COMPLETED_ROW: f32 = 82.;
/// A picture smaller than this tells nothing: it goes away.
const PICTURE_MIN: f32 = 96.;

/// How tall the picture of `scene` can be: its height in the mock-up, less what the window
/// lacks. The message and the button come first, so the picture shrinks and then goes.
/// `room` is the height of the list, if it is known. `next` is how many "up next" rows there are.
pub(super) fn picture_height(
    scene: Scene,
    narrow: bool,
    room: Option<f32>,
    next: usize,
) -> Option<f32> {
    let (wanted, rest) = match (scene, narrow) {
        (Scene::How, false) => (HOW, HOW_REST),
        (Scene::How, true) => (HOW_NARROW, HOW_REST_NARROW),
        (_, false) => (PICTURE, MESSAGE_REST.max(24. + NEXT_ROW * next as f32)),
        (_, true) => (PICTURE_NARROW, MESSAGE_REST_NARROW),
    };
    let Some(room) = room else {
        return Some(wanted);
    };
    let left = (room - rest - COMPLETED_ROW).min(wanted);
    (left >= PICTURE_MIN).then_some(left)
}

impl EmptyState {
    /// The view of the scene on screen, if there is one.
    #[cfg(test)]
    pub(crate) fn step(&self) -> i32 {
        self.step
    }

    #[cfg(test)]
    pub(crate) fn scene(&self) -> Option<Entity<SceneView>> {
        self.scene.clone()
    }
}

/// What the illustrations remember between frames.
#[derive(Default)]
pub(crate) struct EmptyState {
    scene: Option<Entity<SceneView>>,
    _watch: Option<Subscription>,
    /// What the list had pending when it was last drawn, to see its last task being completed.
    pending: Option<(TaskList, usize)>,
    /// The scene was mounted by completing the last task, and plays its celebration.
    celebrating: bool,
    /// The step of "how it works" that is on, as the last frame drew it.
    step: i32,
    /// What was said to a screen reader: only once for each thing.
    announced: Option<(TaskList, SharedString)>,
    /// The list was drawn in this frame, and a scene in it.
    listed: bool,
    shown: bool,
    /// Which scene of which list the view was last given.
    mounted: Option<(TaskList, Scene)>,
    /// The height of the list that the last layout was made for.
    room: Rc<Cell<f32>>,
}

fn kind_of(list: TaskList) -> ListKind {
    match list {
        TaskList::Today => ListKind::Today,
        TaskList::Inbox => ListKind::Inbox,
        TaskList::Scheduled => ListKind::Scheduled,
        TaskList::All => ListKind::All,
        TaskList::Group(id) => ListKind::Group(id),
    }
}

fn scene_of(found: &EmptyList) -> Scene {
    match found {
        EmptyList::FirstTask => Scene::How,
        EmptyList::DoneToday { .. } => Scene::Sunset,
        EmptyList::Summit { .. } => Scene::Summit,
        EmptyList::Asleep => Scene::Nap,
    }
}

impl AppView {
    /// What an empty list is: `None` if it has pending tasks.
    pub(super) fn empty_kind<'a>(
        &self,
        tasks: &'a [Task],
        groups: &[Group],
        list: TaskList,
        today: open_productivity_core::dates::Date,
    ) -> Option<EmptyList<'a>> {
        open_productivity_core::empty_list::empty_list(tasks, groups, kind_of(list), today)
    }

    /// Notes what the list has pending in this frame. Returns whether it had some before and
    /// the last was just completed. `going` is a task still on its way out.
    pub(super) fn track_pending(
        &mut self,
        list: TaskList,
        pending: usize,
        hidden: bool,
        going: bool,
    ) -> bool {
        self.empty.listed = !hidden;
        if hidden {
            // Out of sight, nothing is celebrated.
            self.empty.pending = None;
            return false;
        }
        let had = matches!(self.empty.pending, Some((was, n)) if was == list && n > 0);
        if pending > 0 || !going {
            self.empty.pending = Some((list, pending));
        }
        had && pending == 0
    }

    /// At the end of a frame: what was not drawn is forgotten, so that coming back to it
    /// finds the scene in calm and nothing keeps moving behind.
    pub(crate) fn end_of_frame_empty(&mut self) {
        if !std::mem::take(&mut self.empty.listed) {
            self.empty.pending = None;
        }
        if !std::mem::take(&mut self.empty.shown) {
            self.empty.scene = None;
            self.empty._watch = None;
            self.empty.celebrating = false;
            self.empty.announced = None;
            self.empty.mounted = None;
            self.empty.step = -1;
        }
    }

    /// The scene and its message, above the completed tasks of the list. `celebrate` says that
    /// the last task was just completed.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn empty_block(
        &mut self,
        list: TaskList,
        found: &EmptyList<'_>,
        celebrate: bool,
        hidden: bool,
        lay: &layout::Tasks,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let l = self.session.language();
        let p = theme::palette(cx);
        let scene = scene_of(found);
        let narrow = lay.pad_x <= MARGIN_NARROW;
        let pad = lay.pad_x;

        // What it says.
        let (heading, said, next): (String, String, Vec<(String, String)>) = match found {
            EmptyList::FirstTask => (text::first_task_title(l).into(), String::new(), Vec::new()),
            EmptyList::DoneToday {
                done,
                overdue,
                next,
            } => (
                text::done_today_title(l).into(),
                text::done_today_body(l, *done, *overdue),
                next.iter().map(|task| self.next_row(task, l)).collect(),
            ),
            EmptyList::Summit { done } => {
                let group = match list {
                    TaskList::Group(_) => Some(self.view_name(list)),
                    _ => None,
                };
                (
                    text::up_to_date_title(l, group.as_deref()),
                    text::up_to_date_body(l, *done, group.is_some()),
                    Vec::new(),
                )
            }
            EmptyList::Asleep => {
                let (title, body) = self.sleeping_message(list);
                (title.into(), body.into(), Vec::new())
            }
        };
        let next = if narrow { Vec::new() } else { next };

        // Said once, when it appears or changes: not at every frame.
        let line: SharedString = if said.is_empty() {
            heading.clone().into()
        } else {
            format!("{heading}. {said}").into()
        };
        if scene != Scene::How && self.empty.announced.as_ref() != Some(&(list, line.clone())) {
            self.empty.announced = Some((list, line.clone()));
            self.announcement = line.clone();
        }

        // The size of the picture.
        let viewport = self.task_scroll.bounds().size.height;
        let room = (f32::from(viewport) > 1.).then(|| f32::from(viewport));
        self.empty.room.set(room.unwrap_or(0.));
        let height = picture_height(scene, narrow, room, next.len());

        // The picture itself.
        let fireworks = match found {
            EmptyList::DoneToday { done, .. } | EmptyList::Summit { done } => {
                (*done).min(MAX_FIREWORKS)
            }
            _ => 0,
        };
        self.empty.shown = true;
        // Another scene, or the same one in another list, starts its own way: celebrating only
        // if the last task of this list was just completed.
        if self.empty.mounted != Some((list, scene)) {
            self.empty.mounted = Some((list, scene));
            self.empty.celebrating = celebrate && fireworks > 0;
        }
        let look = Look {
            scene,
            fireworks,
            celebrating: self.empty.celebrating,
            dark: theme::is_dark(cx),
            cell: if narrow { 3 } else { 4 },
            height: height.unwrap_or(0.),
            ink: color(p.ink),
            signal: color(p.signal),
            past: color(p.past),
        };
        let head = if scene == Scene::How && !narrow {
            62.
        } else {
            0.
        };
        let scrolled = -f32::from(self.task_scroll.offset().y);
        let visible = !hidden && scrolled < head + height.unwrap_or(0.) + 1.;
        let view = match self.empty.scene.clone() {
            Some(view) => {
                view.update(cx, |view, cx| view.show(look, window, cx));
                view
            }
            None => {
                let view = cx.new(|cx| SceneView::new(look, window, cx));
                // The labels of the steps follow the picture; the window is only told when the
                // step changes, not at every frame.
                self.empty._watch = Some(cx.observe(&view, |this, view, cx| {
                    let step = view.read(cx).step(cx);
                    if step != this.empty.step {
                        this.empty.step = step;
                        cx.notify();
                    }
                }));
                self.empty.scene = Some(view.clone());
                view
            }
        };
        view.update(cx, |view, cx| view.set_visible(visible, window, cx));
        let step = view.read(cx).step(cx);

        let picture = height.map(|height| {
            let said_picture = text::scene_description(l, scene);
            div()
                .id("empty-picture")
                .test_support()
                .role(Role::Image)
                .aria_label(said_picture)
                .relative()
                .flex_none()
                .h(px(height + 1.))
                .border_b_1()
                .border_color(color(p.rule))
                .child(view)
                .when(scene == Scene::How, |this| {
                    this.children([1., 2.].map(|third| {
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left(relative(third / 3.))
                            .w(px(1.))
                            .bg(color(p.rule))
                    }))
                })
        });

        let own = canvas_measure(self.task_scroll.clone(), self.empty.room.clone());
        let block = div()
            .id("tasks-empty")
            .test_support()
            .role(Role::Group)
            .aria_label(if scene == Scene::How {
                heading.clone().into()
            } else {
                line
            })
            .flex_none()
            .v_flex()
            .child(own);
        match scene {
            Scene::How => block
                .when(!narrow, |this| {
                    this.child(
                        div()
                            .flex_none()
                            .px(px(pad))
                            .pt(px(PANEL_PAD))
                            .pb(px(BLOCK_GAP))
                            .border_b_1()
                            .border_color(color(p.rule))
                            .child(
                                title(TEXT_VIEW_TITLE_COMPACT)
                                    .id("empty-title")
                                    .test_support()
                                    .role(Role::Heading)
                                    .aria_label(heading.clone())
                                    .child(heading),
                            ),
                    )
                })
                .children(picture)
                .child(self.steps(p, narrow, step, l))
                .child(
                    div()
                        .flex_none()
                        .px(px(pad))
                        .py(px(if narrow { ROW_PAD } else { 14. }))
                        .child(
                            Action::new(
                                "empty-first-task",
                                Kind::Primary,
                                text::first_task_button(l),
                            )
                            .hint("Ctrl+N")
                            .over(color(p.paper))
                            .on_press({
                                let app = cx.weak_entity();
                                move |window, cx| {
                                    app.update(cx, |this, cx| this.open_quick(window, cx)).ok();
                                }
                            }),
                        ),
                )
                .into_any_element(),
            _ => block
                .children(picture)
                .child(message(l, heading, said, next, narrow, pad, p))
                .into_any_element(),
        }
    }

    /// The title and the date of a task that comes next, and its group.
    fn next_row(&self, task: &Task, l: open_productivity_core::Language) -> (String, String) {
        let today = self.today();
        let mut parts = Vec::new();
        if let Some(due) = task.due {
            parts.push(text::due_short(l, due.date, due.time, today));
        }
        if let Some(group) = task.group {
            parts.push(self.group_path(group));
        }
        (task.title.clone(), parts.join(" · "))
    }

    /// What the lists said when they were empty, and still say asleep.
    pub(super) fn sleeping_message(&self, list: TaskList) -> (&'static str, &'static str) {
        let l = self.session.language();
        match list {
            TaskList::Today => (text::nothing_today_title(l), text::nothing_today_body(l)),
            TaskList::Scheduled => (
                text::nothing_scheduled_title(l),
                text::nothing_scheduled_body(l),
            ),
            TaskList::Inbox | TaskList::All => (text::no_tasks_title(l), text::no_tasks_body(l)),
            TaskList::Group(_) => (text::no_group_tasks_title(l), text::no_group_tasks_body(l)),
        }
    }

    /// The three steps of "how it works", with the one that is on marked.
    fn steps(
        &self,
        p: Palette,
        narrow: bool,
        step: i32,
        l: open_productivity_core::Language,
    ) -> impl IntoElement {
        div()
            .id("empty-steps")
            .test_support()
            .role(Role::List)
            .flex_none()
            .h_flex()
            .items_stretch()
            .border_b_1()
            .border_color(color(p.rule))
            .children((0..3).map(|i| {
                let (name, long, short) = text::first_step(l, i);
                let text = if narrow { short } else { long };
                div()
                    .id(("empty-step", i))
                    .test_support()
                    .role(Role::ListItem)
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .px(px(if narrow { ITEM_GAP } else { MARGIN }))
                    .py(px(if narrow { ROW_PAD } else { BLOCK_GAP }))
                    .when(i > 0, |this| this.border_l_1().border_color(color(p.rule)))
                    .when(step == i as i32, |this| {
                        this.child(
                            div()
                                .id("empty-step-now")
                                .test_support()
                                .absolute()
                                .top_0()
                                .left_0()
                                .right_0()
                                .h(px(4.))
                                .bg(color(p.signal)),
                        )
                    })
                    .child(title(TEXT_SECTION).mb(px(LABEL_GAP)).child(name))
                    .child(
                        div()
                            .text_size(px(if narrow { TEXT_SECONDARY } else { TEXT }))
                            .line_height(relative(1.4))
                            .text_color(color(p.ink_soft))
                            .child(text),
                    )
            }))
    }
}

/// An invisible canvas that asks for one more frame when the list is not the height the layout
/// was made for: the window may have been resized after what it measured.
fn canvas_measure(scroll: gpui_kit::ScrollHandle, used: Rc<Cell<f32>>) -> impl IntoElement {
    canvas(
        move |_, window, _| {
            let now: Pixels = scroll.bounds().size.height;
            if (f32::from(now) - used.get()).abs() > 0.5 {
                window.refresh();
            }
        },
        |_, (), _, _| {},
    )
    .absolute()
    .size_0()
}

/// The heading, what it says and, if there are any, the tasks that come next.
fn message(
    l: open_productivity_core::Language,
    heading: String,
    said: String,
    next: Vec<(String, String)>,
    narrow: bool,
    pad: f32,
    p: Palette,
) -> Div {
    let size = if narrow {
        TEXT_VIEW_TITLE_NARROW
    } else {
        TEXT_VIEW_TITLE_COMPACT
    };
    div()
        .flex_none()
        .h_flex()
        .flex_wrap()
        .items_start()
        .gap_x(px(40.))
        .gap_y(px(BLOCK_GAP))
        .px(px(pad))
        .py(px(if narrow { ITEM_GAP } else { PANEL_PAD }))
        .child(
            div()
                .flex_1()
                .min_w(px(280.))
                .v_flex()
                .items_start()
                .gap(px(CONTROL_GAP))
                .child(title(size).child(heading))
                .child(
                    div()
                        .max_w(px(LEAD_WIDTH))
                        .text_size(px(TEXT))
                        .line_height(relative(1.4))
                        .text_color(color(p.ink_soft))
                        .child(said),
                ),
        )
        .when(!next.is_empty(), |this| this.child(next_list(next, l, p)))
}

fn next_list(
    next: Vec<(String, String)>,
    l: open_productivity_core::Language,
    p: Palette,
) -> impl IntoElement {
    div()
        .id("empty-next")
        .test_support()
        .flex_1()
        .min_w(px(280.))
        .max_w(px(380.))
        .v_flex()
        .child(label_text(p).pb(px(LABEL_GAP)).child(text::next_up(l)))
        .children(next.into_iter().enumerate().map(|(i, (name, detail))| {
            div()
                .id(("empty-next-row", i))
                .test_support()
                .role(Role::ListItem)
                .aria_label(if detail.is_empty() {
                    name.clone()
                } else {
                    format!("{name}, {detail}")
                })
                .v_flex()
                .gap(px(HAIR_GAP))
                .py(px(ROW_PAD))
                .border_t_1()
                .border_color(color(p.rule))
                .child(
                    div()
                        .text_size(px(TEXT))
                        .font_weight(FontWeight::BOLD)
                        .child(name),
                )
                .when(!detail.is_empty(), |this| {
                    this.child(label_text(p).child(detail))
                })
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_has_the_height_of_the_mock_up_when_there_is_room() {
        assert_eq!(picture_height(Scene::Sunset, false, None, 1), Some(368.));
        assert_eq!(picture_height(Scene::Nap, true, None, 0), Some(210.));
        assert_eq!(picture_height(Scene::How, false, Some(900.), 0), Some(272.));
        assert_eq!(picture_height(Scene::How, true, Some(900.), 0), Some(174.));
    }

    #[test]
    fn with_less_room_the_picture_shrinks_first_and_then_goes() {
        let tall = picture_height(Scene::Sunset, false, Some(500.), 1).unwrap();
        let short = picture_height(Scene::Sunset, false, Some(400.), 1).unwrap();
        assert!(short < tall && tall < 368.);
        // Below what the message and the "Completed" row need there is no picture.
        assert_eq!(picture_height(Scene::Sunset, false, Some(250.), 1), None);
        assert_eq!(picture_height(Scene::How, false, Some(330.), 0), None);
        assert_eq!(picture_height(Scene::Nap, true, Some(100.), 0), None);
    }

    #[test]
    fn the_rest_of_the_list_never_gets_less_than_the_message() {
        for scene in [Scene::How, Scene::Sunset, Scene::Summit, Scene::Nap] {
            for narrow in [false, true] {
                for room in (0..900).step_by(10) {
                    let room = room as f32;
                    if let Some(h) = picture_height(scene, narrow, Some(room), 3) {
                        assert!(h >= PICTURE_MIN, "{scene:?} {narrow} {room}");
                        assert!(h + COMPLETED_ROW < room, "{scene:?} {narrow} {room}");
                    }
                }
            }
        }
    }
}
