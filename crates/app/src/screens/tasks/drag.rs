// SPDX-License-Identifier: GPL-3.0-or-later

//! Dragging tasks and groups with the pointer: what follows it, where the drop would go,
//! the lists that scroll by themselves near their edges, and the drop.
//!
//! What is on screen is measured while it is drawn, and the destination comes out of those
//! measures (`drop_target`). The press and the release are followed on the window and not on
//! each element, so the release that ends a drag is not also a click on what is under it.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::component::StyledExt as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    Bounds, Context, DispatchPhase, Div, IntoElement, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    ScrollHandle, SharedString, TestSupportExt as _, WeakEntity, Window, canvas, div, point, px,
    relative, size,
};

use open_productivity_core::{GroupId, TaskId, TaskView};

use crate::app::view::AppView;
use crate::app::view::draw::inner_bounds;
use crate::design::fonts;
use crate::design::scale::*;
use crate::design::theme::{self, color};
use crate::screens::tasks::drop_target::{
    GroupMark, GroupPlace, Moving, Section, TaskPlace, TreeRow, autoscroll_velocity, group_place,
    task_place,
};
use crate::screens::tasks::list::Part;
use crate::state::{Section as Screen, TaskList};

/// Longest time one scroll step accounts for, so a stalled frame does not cause a jump.
const MAX_STEP: Duration = Duration::from_millis(50);
/// How long a task is held over a closed group before it opens.
const OPEN_AFTER: Duration = Duration::from_millis(700);
/// Thickness of the line of the destination.
const LINE: f32 = 2.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Dragged {
    Task(TaskId),
    Group(GroupId),
    /// A step of the task whose detail is open.
    Step(TaskId),
}

/// Something of the screen that a drop is measured against.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Mark {
    /// The whole window of the application.
    Root,
    /// What is seen of the list of tasks, and all of its content.
    ListView,
    Body,
    Heading(Part),
    List(Part),
    Row(Part, TaskId),
    /// What is seen of the panel, under its title.
    PanelView,
    Inbox,
    Group(GroupId),
    /// What is seen of the detail of a task, its list of steps and each of them.
    DetailView,
    Steps,
    Step(TaskId),
    /// A zone of the board, whole, and what is seen of its list of tasks.
    Zone(usize),
    ZoneRows(usize),
}

type Measure = (Mark, Bounds<Pixels>);

/// The measures of the last frame, in window space and in the order they were drawn.
#[derive(Clone, Default)]
pub(crate) struct Marks(Rc<RefCell<Vec<Measure>>>);

impl Marks {
    pub fn clear(&self) {
        self.0.borrow_mut().clear();
    }

    fn add(&self, mark: Mark, bounds: Bounds<Pixels>) {
        self.0.borrow_mut().push((mark, bounds));
    }

    fn get(&self, mark: Mark) -> Option<Bounds<Pixels>> {
        let marks = self.0.borrow();
        marks
            .iter()
            .find(|(other, _)| *other == mark)
            .map(|(_, bounds)| *bounds)
    }

    pub(crate) fn all(&self) -> Vec<Measure> {
        self.0.borrow().clone()
    }

    /// A layer that measures the element it is put in, which has to be `relative`.
    pub fn measure(&self, mark: Mark) -> impl IntoElement + use<> {
        let marks = self.clone();
        canvas(
            move |bounds, _, _| marks.add(mark, bounds),
            |_, (), _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }
}

/// What a row needs to be dragged.
#[derive(Clone)]
pub(crate) struct DragSource {
    pub app: WeakEntity<AppView>,
    pub item: Dragged,
    pub title: SharedString,
}

impl DragSource {
    pub fn wire<E: StatefulInteractiveElement>(self, element: E) -> E {
        let Self { app, item, title } = self;
        element.on_drag(item, move |&item, offset, window, cx| {
            app.update(cx, |this, cx| this.start_drag(item, window, cx))
                .ok();
            let title = title.clone();
            cx.new(|_| Copy { title, offset })
        })
    }
}

/// The compact copy that follows the pointer.
struct Copy {
    title: SharedString,
    /// Where in the row the pointer took it.
    offset: Point<Pixels>,
}

impl Render for Copy {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette(cx);
        let pointer = window.mouse_position();
        let area = inner_bounds(window);
        // Under and right of the pointer, where it does not cover the destination. Near the
        // right edge it goes no further, and near the bottom it goes over the pointer.
        let x = (pointer.x + px(ITEM_GAP))
            .min(area.right() - px(DRAG_COPY_WIDTH))
            .max(area.left());
        let under = pointer.y + px(CONTROL_GAP);
        let y = if under + px(FIELD_HEIGHT) <= area.bottom() {
            under
        } else {
            pointer.y - px(CONTROL_GAP + FIELD_HEIGHT)
        };
        // The library draws it where the row was from the pointer.
        let drawn = pointer - self.offset;
        div().ml(x - drawn.x).mt(y - drawn.y).child(
            div()
                .id("drag-copy")
                .test_support()
                .w(px(DRAG_COPY_WIDTH))
                .h(px(FIELD_HEIGHT))
                .h_flex()
                .items_center()
                .px(px(ROW_PAD))
                .bg(color(p.sheet))
                .border_1()
                .border_color(color(p.ink))
                .text_color(color(p.ink))
                .font_family(fonts::BODY)
                .text_size(px(TEXT))
                .line_height(relative(1.4))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(self.title.clone()),
                ),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Target {
    /// A place among the tasks of the list.
    Order(TaskPlace),
    /// The end of a group, or of the inbox, from the panel.
    Into(Option<GroupId>),
    /// A place in the tree of groups.
    Tree(GroupPlace),
    /// The final place of a step among its siblings.
    Step(usize),
    /// A zone of the board.
    Zone(usize),
}

pub(crate) struct DragState {
    pub item: Dragged,
    pointer: Point<Pixels>,
    pub target: Option<Target>,
    /// Where the line of the destination goes, from the corner of the application.
    line: Option<Bounds<Pixels>>,
    /// When the previous scroll step ran.
    last_step: Instant,
    /// The closed group a task is held over, and since when.
    over_closed: Option<(GroupId, Instant)>,
}

/// Scrolls `handle` by what the pointer near an edge of `view` asks for in `elapsed`.
fn scroll_near_edge(
    handle: &ScrollHandle,
    view: Bounds<Pixels>,
    pointer: Point<Pixels>,
    elapsed: Duration,
) -> bool {
    if pointer.x < view.left() || pointer.x > view.right() {
        return false;
    }
    let velocity = autoscroll_velocity(
        f32::from(pointer.y),
        f32::from(view.top()),
        f32::from(view.bottom()),
    );
    let max = handle.max_offset().y;
    if velocity == 0. || max <= px(0.) {
        return false;
    }
    let mut offset = handle.offset();
    let y = (offset.y - px(velocity * elapsed.as_secs_f32())).clamp(-max, px(0.));
    if y == offset.y {
        return false;
    }
    offset.y = y;
    handle.set_offset(offset);
    true
}

impl AppView {
    fn start_drag(&mut self, item: Dragged, window: &mut Window, cx: &mut Context<Self>) {
        // What is moved takes the focus, to keep it after the drop.
        match item {
            Dragged::Task(id) => self.row_focus(id, cx).body.focus(window, cx),
            Dragged::Group(id) => self.group_focus(id, cx).row.focus(window, cx),
            Dragged::Step(id) => self.focus_step(id, window, cx),
        }
        self.panel.menu = None;
        let running = self.drag.is_some();
        self.drag = Some(DragState {
            item,
            pointer: window.mouse_position(),
            target: None,
            line: None,
            last_step: cx.background_executor().now(),
            over_closed: None,
        });
        self.retarget();
        if !running {
            self.schedule_step(window, cx);
        }
        cx.notify();
    }

    /// Follows the display's frames instead of a timer: short timers on Windows fire about
    /// every 30 ms, which looks jerky.
    fn schedule_step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.on_next_frame(window, |this, window, cx| {
            if this.drag_step(cx) {
                this.schedule_step(window, cx);
            }
        });
        // A frame has to be asked for: with the pointer still nothing else does.
        window.refresh();
    }

    /// Returns false once the drag is over, which ends the loop.
    fn drag_step(&mut self, cx: &mut Context<Self>) -> bool {
        let now = cx.background_executor().now();
        let Some(drag) = self.drag.as_mut() else {
            return false;
        };
        if !cx.has_active_drag() {
            self.drag = None;
            cx.notify();
            return false;
        }
        let (item, pointer) = (drag.item, drag.pointer);
        let elapsed = now.duration_since(drag.last_step).min(MAX_STEP);
        drag.last_step = now;

        let mut scrolled = false;
        if let Some(view) = self.marks.get(Mark::PanelView) {
            scrolled |= scroll_near_edge(&self.panel.scroll, view, pointer, elapsed);
        }
        if matches!(item, Dragged::Task(_)) && self.board_shown() {
            for zone in 0..self.board.shown.len() {
                if let (Some(view), Some(scroll)) = (
                    self.marks.get(Mark::ZoneRows(zone)),
                    self.board.scroll_of(zone),
                ) {
                    scrolled |= scroll_near_edge(scroll, view, pointer, elapsed);
                }
            }
        }
        if matches!(item, Dragged::Task(_))
            && self.ordered_list()
            && let Some(view) = self.marks.get(Mark::ListView)
        {
            scrolled |= scroll_near_edge(&self.task_scroll, view, pointer, elapsed);
        }
        if matches!(item, Dragged::Step(_))
            && let Some(view) = self.marks.get(Mark::DetailView)
            && let Some(detail) = &self.detail
        {
            scrolled |= scroll_near_edge(&detail.scroll, view, pointer, elapsed);
        }
        self.open_held_group(item, pointer, now, cx);
        if self.retarget() || scrolled {
            cx.notify();
        }
        true
    }

    fn open_held_group(
        &mut self,
        item: Dragged,
        pointer: Point<Pixels>,
        now: Instant,
        cx: &mut Context<Self>,
    ) {
        let over = matches!(item, Dragged::Task(_))
            .then(|| self.group_under(pointer))
            .flatten()
            .filter(|&id| {
                !self.session.is_expanded(id)
                    && self
                        .session
                        .groups()
                        .iter()
                        .any(|group| group.parent == Some(id))
            });
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        match (over, drag.over_closed) {
            (Some(id), Some((held, since))) if id == held => {
                if now.duration_since(since) >= OPEN_AFTER {
                    drag.over_closed = None;
                    self.session.set_expanded(id, true);
                    cx.notify();
                }
            }
            _ => drag.over_closed = over.map(|id| (id, now)),
        }
    }

    /// Whether the tasks of the list on screen are ordered by hand.
    fn ordered_list(&self) -> bool {
        matches!(self.list(), TaskList::Inbox | TaskList::Group(_)) && !self.board_shown()
    }

    /// Whether the list on screen is drawn on a board.
    pub(crate) fn board_shown(&self) -> bool {
        matches!(self.session.section, Screen::Tasks(list)
            if self.session.task_view(list) != TaskView::List)
    }

    fn group_under(&self, pointer: Point<Pixels>) -> Option<GroupId> {
        if !self.marks.get(Mark::PanelView)?.contains(&pointer) {
            return None;
        }
        self.marks
            .all()
            .into_iter()
            .find_map(|(mark, bounds)| match mark {
                Mark::Group(id) if bounds.contains(&pointer) => Some(id),
                _ => None,
            })
    }

    /// The parts of the list that take tasks, as they are on screen.
    fn sections(&self) -> Vec<Section> {
        let own = match self.list() {
            TaskList::Group(id) => Some(id),
            _ => None,
        };
        let marks = self.marks.all();
        let mut sections: Vec<Section> = marks
            .iter()
            .filter_map(|&(mark, list)| {
                let Mark::List(part) = mark else { return None };
                let group = match part {
                    Part::Pending => own,
                    Part::Subgroup(id) => Some(id),
                    _ => return None,
                };
                let heading = self.marks.get(Mark::Heading(part));
                Some(Section {
                    group,
                    top: f32::from(heading.unwrap_or(list).top()),
                    bottom: f32::from(list.bottom()),
                    rows: marks
                        .iter()
                        .filter_map(|&(mark, row)| match mark {
                            Mark::Row(of, id) if of == part => {
                                Some((id, f32::from(row.top()), f32::from(row.bottom())))
                            }
                            _ => None,
                        })
                        .collect(),
                })
            })
            .collect();
        // A group with none of its own has no list for them: the room over the first
        // subgroup is theirs.
        if own.is_some()
            && self.marks.get(Mark::List(Part::Pending)).is_none()
            && let Some(body) = self.marks.get(Mark::Body)
            && let Some(first) = sections.first()
        {
            let bottom = first.top - BLOCK_GAP / 2.;
            sections.insert(
                0,
                Section {
                    group: own,
                    top: f32::from(body.top()),
                    bottom,
                    rows: Vec::new(),
                },
            );
        }
        sections
    }

    /// The destination under the pointer, and its line in window space.
    fn target_at(
        &self,
        item: Dragged,
        pointer: Point<Pixels>,
    ) -> Option<(Target, Option<Bounds<Pixels>>)> {
        let panel = self
            .marks
            .get(Mark::PanelView)
            .filter(|panel| panel.contains(&pointer));
        match (item, panel) {
            (Dragged::Step(id), None) => self.step_target(id, pointer),
            // The panel over the list is also over the detail.
            (Dragged::Step(_), Some(_)) => None,
            (Dragged::Task(id), Some(_)) => {
                let task = self.session.tasks().iter().find(|task| task.id == id)?;
                let group = match self.group_under(pointer) {
                    Some(group) => Some(group),
                    None => self
                        .marks
                        .get(Mark::Inbox)
                        .filter(|inbox| inbox.contains(&pointer))
                        .map(|_| None)?,
                };
                (task.group != group).then_some((Target::Into(group), None))
            }
            (Dragged::Task(id), None) if self.board_shown() => {
                // Where it already is, nothing would change.
                let zone = self.zone_under(pointer)?;
                // A zone that takes no task, like the late ones, is not a destination.
                if !self.board.accepts(zone) {
                    return None;
                }
                (self.board.zone_of(id) != Some(zone)).then_some((Target::Zone(zone), None))
            }
            (Dragged::Task(id), None) => {
                let view = self
                    .marks
                    .get(Mark::ListView)
                    .filter(|view| view.contains(&pointer))?;
                if !self.ordered_list() {
                    return None;
                }
                let place = task_place(&self.sections(), id, f32::from(pointer.y), BLOCK_GAP)?;
                let across =
                    self.marks.all().into_iter().find_map(|(mark, bounds)| {
                        matches!(mark, Mark::List(_)).then_some(bounds)
                    })?;
                let line = line_at(place.line, across.left(), across.right(), view);
                Some((Target::Order(place), Some(line)))
            }
            (Dragged::Group(id), Some(view)) => {
                let rows: Vec<(TreeRow, Bounds<Pixels>)> = self
                    .marks
                    .all()
                    .into_iter()
                    .filter_map(|(mark, bounds)| {
                        let Mark::Group(id) = mark else { return None };
                        let row = TreeRow {
                            id,
                            parent: self.session.group(id)?.parent,
                            top: f32::from(bounds.top()),
                            bottom: f32::from(bounds.bottom()),
                        };
                        Some((row, bounds))
                    })
                    .collect();
                let across = rows.first()?.1;
                let tree: Vec<TreeRow> = rows.iter().map(|(row, _)| *row).collect();
                let moving = Moving {
                    id,
                    groups: self
                        .session
                        .groups()
                        .iter()
                        .map(|group| (group.id, group.parent))
                        .collect(),
                };
                let place = group_place(
                    &tree,
                    &moving,
                    f32::from(pointer.x),
                    f32::from(pointer.y),
                    f32::from(view.bottom()),
                    f32::from(across.left()) + GROUP_INDENT + SUBGROUP_INDENT,
                )?;
                let line = match place.mark {
                    GroupMark::Line { y, nested } => {
                        let indent = GROUP_INDENT + if nested { SUBGROUP_INDENT } else { 0. };
                        Some(line_at(
                            y,
                            across.left() + px(indent),
                            across.right() - px(INLINE_GAP),
                            view,
                        ))
                    }
                    GroupMark::Into(_) => None,
                };
                Some((Target::Tree(place), line))
            }
            (Dragged::Group(_), None) => None,
        }
    }

    /// Where a step would land, only among its siblings.
    fn step_target(
        &self,
        id: TaskId,
        pointer: Point<Pixels>,
    ) -> Option<(Target, Option<Bounds<Pixels>>)> {
        let view = self
            .marks
            .get(Mark::DetailView)
            .filter(|view| view.contains(&pointer))?;
        let list = self.marks.get(Mark::Steps)?;
        let section: Section = Section {
            group: None,
            top: f32::from(list.top()),
            bottom: f32::from(list.bottom()),
            rows: self
                .marks
                .all()
                .into_iter()
                .filter_map(|(mark, row)| match mark {
                    Mark::Step(id) => Some((id, f32::from(row.top()), f32::from(row.bottom()))),
                    _ => None,
                })
                .collect(),
        };
        let place = task_place(&[section], id, f32::from(pointer.y), BLOCK_GAP)?;
        let line = line_at(place.line, list.left(), list.right(), view);
        Some((Target::Step(place.index), Some(line)))
    }

    /// Looks again for the destination. `true` if what is marked changed.
    fn retarget(&mut self) -> bool {
        let Some(drag) = &self.drag else {
            return false;
        };
        let (target, line) = self
            .target_at(drag.item, drag.pointer)
            .map_or((None, None), |(target, line)| (Some(target), line));
        let origin = self.marks.get(Mark::Root).map(|root| root.origin);
        let line = line.map(|mut line| {
            line.origin -= origin.unwrap_or_default();
            line
        });
        let Some(drag) = self.drag.as_mut() else {
            return false;
        };
        let changed = drag.target != target || drag.line != line;
        drag.target = target;
        drag.line = line;
        changed
    }

    pub(crate) fn cancel_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_active_drag(window);
        self.drag = None;
        cx.notify();
    }

    fn drop_dragged(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.retarget();
        let Some(drag) = self.drag.take() else {
            return;
        };
        cx.stop_active_drag(window);
        cx.notify();
        let Some(target) = drag.target else {
            return;
        };
        match (drag.item, target) {
            (Dragged::Task(id), Target::Order(place)) => {
                self.drop_task(id, place.group, Some(place.index), window, cx)
            }
            (Dragged::Task(id), Target::Into(group)) => self.drop_task(id, group, None, window, cx),
            (Dragged::Task(id), Target::Zone(zone)) => self.move_to_zone(id, zone, window, cx),
            (Dragged::Group(id), Target::Tree(place)) => self.drop_group(id, place, window, cx),
            (Dragged::Step(id), Target::Step(index)) => {
                self.move_step(id, index, cx);
                self.focus_step(id, window, cx);
            }
            _ => {}
        }
    }

    fn drop_task(
        &mut self,
        id: TaskId,
        group: Option<GroupId>,
        index: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(task) = self.session.tasks().iter().find(|task| task.id == id) else {
            return;
        };
        let name = task.title.clone();
        if self.session.move_task(&id, group, index) {
            let count = self
                .session
                .tasks()
                .iter()
                .filter(|task| task.completed_at.is_none() && task.group == group)
                .count();
            let at = index.unwrap_or(count.saturating_sub(1));
            self.announce_move(&name, at, count);
        }
        self.changed(cx);
        // If it left the list, the focus goes on by the rule of the rows.
        let shown = self.shown_rows();
        if shown.iter().any(|(_, other)| *other == id) {
            self.rows = shown;
            self.row_focus(id, cx).body.focus(window, cx);
        }
    }

    fn drop_group(
        &mut self,
        id: GroupId,
        place: GroupPlace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(name) = self.session.group(id).map(|group| group.name.clone()) else {
            return;
        };
        if self.session.move_group(id, place.parent, place.index) {
            if let Some(parent) = place.parent {
                self.session.set_expanded(parent, true);
            }
            let count = self
                .session
                .groups()
                .iter()
                .filter(|group| group.parent == place.parent)
                .count();
            self.announce_move(&name, place.index, count);
        }
        self.changed(cx);
        self.group_focus(id, cx).row.focus(window, cx);
    }

    /// The task or the group that is being dragged.
    pub(crate) fn dragged(&self) -> Option<Dragged> {
        self.drag.as_ref().map(|drag| drag.item)
    }

    /// The group (or the inbox, `Some(None)`) that a drop now would go into.
    pub(crate) fn drop_into(&self) -> Option<Option<GroupId>> {
        match self.drag.as_ref()?.target? {
            Target::Into(group) => Some(group),
            Target::Tree(GroupPlace {
                mark: GroupMark::Into(group),
                ..
            }) => Some(Some(group)),
            _ => None,
        }
    }

    pub(crate) fn drag_line(&self, cx: &Context<Self>) -> Option<Div> {
        let line = self.drag.as_ref()?.line?;
        Some(
            div()
                .absolute()
                .top(line.top())
                .left(line.left())
                .w(line.size.width)
                .h(line.size.height)
                .child(
                    div()
                        .id("drag-line")
                        .test_support()
                        .size_full()
                        .bg(color(theme::palette(cx).ink)),
                ),
        )
    }

    /// The last layer of the application: measures it and follows the pointer during a drag.
    pub(crate) fn drag_layer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let marks = self.marks.clone();
        let app = cx.weak_entity();
        canvas(
            move |bounds, _, _| marks.add(Mark::Root, bounds),
            move |_, (), window, _| {
                let moved = app.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase != DispatchPhase::Capture || !cx.has_active_drag() {
                        return;
                    }
                    moved
                        .update(cx, |this, cx| {
                            if let Some(drag) = this.drag.as_mut() {
                                drag.pointer = event.position;
                                this.retarget();
                                cx.notify();
                            }
                        })
                        .ok();
                });
                let dropped = app.clone();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture || !cx.has_active_drag() {
                        return;
                    }
                    dropped
                        .update(cx, |this, cx| {
                            if let Some(drag) = this.drag.as_mut() {
                                drag.pointer = event.position;
                                this.drop_dragged(window, cx);
                                // Being the last to capture, every press is already
                                // forgotten: nothing under the pointer takes a click.
                                cx.stop_propagation();
                            }
                        })
                        .ok();
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }
}

/// A line centred at `y`, kept inside `view`.
fn line_at(y: f32, left: Pixels, right: Pixels, view: Bounds<Pixels>) -> Bounds<Pixels> {
    let top = px(y - LINE / 2.)
        .max(view.top())
        .min(view.bottom() - px(LINE));
    Bounds::new(point(left, top), size(right - left, px(LINE)))
}
