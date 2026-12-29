// SPDX-License-Identifier: GPL-3.0-or-later

//! The board that some views of a list are drawn on: zones, each with a heading and its own
//! scroll, that take tasks dragged or moved from one to another. It is given the zones and
//! what to do when a task is dropped in one; it knows nothing of what a zone means. The zones
//! go in a grid (`columns` of them per row) or, as many columns as zones, side by side.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::{
    StyledExt as _,
    scroll::{Scrollbar, ScrollbarAxis},
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, KeyDownEvent, Point, Role, ScrollHandle, SharedString,
    TestSupportExt as _, Window, canvas, div, px, relative,
};

use open_productivity_core::TaskId;

use crate::app::view::AppView;
use crate::components::parts::{breakable_name, follow, label_text, title};
use crate::design::scale::*;
use crate::design::theme::{self, color};
use crate::screens::tasks::controls::row::{RowDetail, TaskRow};
use crate::screens::tasks::drag::{DragSource, Dragged, Mark};
use crate::screens::tasks::list::{box_id, row_id};
use crate::text;

/// What a row of the board says and shows of a task.
pub(crate) struct BoardRow {
    pub id: TaskId,
    /// Drawn struck out, with its box ticked.
    pub completed: bool,
    /// What a screen reader says of the row.
    pub said: String,
    pub title: String,
    pub detail: RowDetail,
}

/// What marks the head of a zone besides its name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Look {
    #[default]
    Plain,
    /// Late: a warning sign and the colour of errors.
    Late,
    /// Today: the square of the accent.
    Today,
}

pub(crate) struct Zone {
    pub name: String,
    /// What a screen reader calls it, if not its name.
    pub said_name: Option<String>,
    pub note: String,
    pub look: Look,
    /// Whether a task can be dropped in it.
    pub accepts: bool,
    /// What the zone says while a task is held over it.
    pub drop_label: String,
    pub rows: Vec<BoardRow>,
}

/// What a task does when dropped in a zone, or moved to it with the keyboard: the zone is
/// its place in `BoardSpec::zones`.
pub(crate) type OnDrop =
    Rc<dyn Fn(&mut AppView, TaskId, usize, &mut Window, &mut Context<AppView>)>;

pub(crate) struct BoardSpec {
    /// What a screen reader calls the board.
    pub name: String,
    pub zones: Vec<Zone>,
    /// Zones per row of the grid; one stacks them.
    pub columns: usize,
    /// The first zones, one above the other in the first column; the rest are columns beside
    /// it and `columns` is not used.
    pub stacked: usize,
    pub on_drop: OnDrop,
}

/// What the board remembers between frames.
#[derive(Default)]
pub(crate) struct BoardState {
    scrolls: Vec<ScrollHandle>,
    /// The tasks of each zone as last drawn, in order.
    pub shown: Vec<Vec<TaskId>>,
    columns: usize,
    stacked: usize,
    accepts: Vec<bool>,
    on_drop: Option<OnDrop>,
}

impl BoardState {
    /// The zone a task is in, as last drawn.
    pub fn zone_of(&self, id: TaskId) -> Option<usize> {
        self.shown.iter().position(|zone| zone.contains(&id))
    }

    /// Whether a task can be dropped in the zone, as last drawn.
    pub fn accepts(&self, zone: usize) -> bool {
        self.accepts.get(zone).copied().unwrap_or(false)
    }

    /// Nothing is on screen any more: what was kept of it goes.
    pub fn forget(&mut self) {
        if self.shown.is_empty() {
            return;
        }
        self.shown.clear();
        self.accepts.clear();
        self.on_drop = None;
        for scroll in &self.scrolls {
            scroll.set_offset(Point::default());
        }
    }

    fn scroll(&mut self, zone: usize) -> ScrollHandle {
        while self.scrolls.len() <= zone {
            self.scrolls.push(ScrollHandle::default());
        }
        self.scrolls[zone].clone()
    }

    pub fn scroll_of(&self, zone: usize) -> Option<&ScrollHandle> {
        self.scrolls.get(zone)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Way {
    Left,
    Right,
    Up,
    Down,
}

impl Way {
    fn of(key: &str) -> Option<Way> {
        Some(match key {
            "left" => Way::Left,
            "right" => Way::Right,
            "up" => Way::Up,
            "down" => Way::Down,
            _ => return None,
        })
    }
}

/// The zone next to `zone` in a way, in a grid of `columns` with `count` zones in reading
/// order. None if there is no zone there.
///
/// With `stacked` zones, the first ones are one above the other and the rest are columns, one
/// row: from the first column a way right goes to the first day, and left comes back to the last
/// of the stack.
pub(crate) fn neighbour(
    zone: usize,
    way: Way,
    columns: usize,
    count: usize,
    stacked: usize,
) -> Option<usize> {
    if stacked > 0 {
        let next = if zone < stacked {
            match way {
                Way::Up => zone.checked_sub(1)?,
                Way::Down => (zone + 1 < stacked).then_some(zone + 1)?,
                Way::Right => stacked,
                Way::Left => return None,
            }
        } else {
            match way {
                Way::Left if zone == stacked => stacked - 1,
                Way::Left => zone - 1,
                Way::Right => zone + 1,
                Way::Up | Way::Down => return None,
            }
        };
        return (next < count).then_some(next);
    }
    let columns = columns.max(1);
    let next = match way {
        Way::Left => (!zone.is_multiple_of(columns)).then(|| zone - 1)?,
        Way::Right => (zone % columns + 1 < columns).then_some(zone + 1)?,
        Way::Up => zone.checked_sub(columns)?,
        Way::Down => zone + columns,
    };
    (next < count).then_some(next)
}

impl AppView {
    /// Draws the zones to fill the room it is given.
    pub(crate) fn draw_board(
        &mut self,
        spec: BoardSpec,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let l = self.session.language();
        let p = theme::palette(cx);
        let rule = color(p.rule);
        let count = spec.zones.len();
        let stacked = spec.stacked.min(count);
        // Beside the stack, one column for each of the others.
        let columns = if stacked > 0 {
            1 + count - stacked
        } else {
            spec.columns.clamp(1, count.max(1))
        };
        self.board.columns = columns;
        self.board.stacked = stacked;
        self.board.accepts = spec.zones.iter().map(|zone| zone.accepts).collect();
        self.board.on_drop = Some(spec.on_drop.clone());
        self.board.shown = spec
            .zones
            .iter()
            .map(|zone| zone.rows.iter().map(|row| row.id).collect())
            .collect();
        // The rows in reading order: what the up and down arrows walk along.
        let order: Vec<TaskId> = self.board.shown.iter().flatten().copied().collect();
        let focuses: Vec<_> = order.iter().map(|&id| self.row_focus(id, cx)).collect();
        let target = self.drag_zone();
        let dragged = self.dragged();
        let open_id = self.detail_id();

        let mut place = 0;
        let mut zones = Vec::with_capacity(count);
        for (at, zone) in spec.zones.into_iter().enumerate() {
            let scroll = self.board.scroll(at);
            let held = target == Some(at);
            let rows_of_zone = zone.rows.len();
            let mut rows = Vec::with_capacity(rows_of_zone);
            for row in zone.rows {
                let id = row.id;
                let (follows, drawn) =
                    follow(("board-row", at * 10_000 + place), &scroll, window, cx);
                let app = cx.weak_entity();
                let opener = app.clone();
                let previous = place.checked_sub(1).map(|i| focuses[i].clone());
                let next = focuses.get(place + 1).cloned();
                let focus = focuses[place].clone();
                place += 1;
                let source = DragSource {
                    app: app.clone(),
                    item: Dragged::Task(id),
                    title: row.title.clone().into(),
                };
                let task_row = TaskRow::new(
                    row_id(id),
                    box_id(id),
                    row.said,
                    text::complete_task(l, &row.title),
                    breakable_name(&row.title),
                    row.completed,
                    focus,
                )
                .neighbours(previous, next)
                .detail(row.detail)
                .open(open_id == Some(id))
                .drag(Some(source), dragged == Some(Dragged::Task(id)))
                .on_open(move |window, cx| {
                    opener
                        .update(cx, |this, cx| this.open_detail(id, window, cx))
                        .ok();
                })
                .on_press(move |window, cx| {
                    app.update(cx, |this, cx| this.toggle_task(id, window, cx))
                        .ok();
                });
                rows.push(
                    div()
                        .id(("board-item", at * 10_000 + place))
                        .role(Role::ListItem)
                        .track_focus(&follows)
                        .relative()
                        .flex_none()
                        .border_b_1()
                        .border_color(rule)
                        .child(
                            canvas(move |bounds, _, _| drawn.set(bounds), |_, (), _, _| {})
                                .absolute()
                                .size_full(),
                        )
                        .on_key_down(cx.listener(move |this, event, window, cx| {
                            this.key_on_board_task(id, event, window, cx)
                        }))
                        .child(task_row),
                );
            }

            // Beside the stack the days have a line on their left; in it, one above each zone.
            let (left_border, top_border) = if stacked > 0 {
                (at >= stacked, at > 0 && at < stacked)
            } else {
                (at % columns > 0, at >= columns)
            };
            let said_name = zone.said_name.as_deref().unwrap_or(&zone.name);
            let said = text::zone_name(l, said_name, &zone.note, rows_of_zone);
            let late = zone.look == Look::Late;
            let name_ink = if late { color(p.error) } else { color(p.ink) };
            let heading = div()
                .flex_none()
                .h_flex()
                .items_center()
                .gap(px(CONTROL_GAP))
                .px(px(ITEM_GAP))
                .py(px(ROW_PAD))
                .bg(color(p.sheet))
                .border_b_1()
                .border_color(rule)
                .when(late, |this| {
                    this.child(
                        Icon::new(IconName::TriangleAlert)
                            .size(px(ICON))
                            .flex_none()
                            .text_color(name_ink),
                    )
                })
                .when(zone.look == Look::Today, |this| {
                    this.child(div().flex_none().size(px(ICON_SMALL)).bg(color(p.signal)))
                })
                .child(
                    title(TEXT)
                        .flex_none()
                        .text_color(name_ink)
                        .child(zone.name),
                )
                .child(
                    label_text(p)
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(zone.note),
                )
                .child(
                    label_text(p)
                        .id(("zone-count", at))
                        .test_support()
                        .role(Role::Label)
                        .aria_label(rows_of_zone.to_string())
                        .flex_none()
                        .child(rows_of_zone.to_string()),
                );
            // A stacked zone with nothing in it takes the room of its words, not half the column.
            let slim = stacked > 0 && at < stacked && rows.is_empty() && !zone.accepts;
            let inside = if rows.is_empty() {
                div()
                    .id(("zone-empty", at))
                    .test_support()
                    .role(Role::Label)
                    .aria_label(text::zone_empty(l))
                    .px(px(ITEM_GAP))
                    .py(px(ITEM_GAP))
                    .text_size(px(TEXT_SECONDARY))
                    .text_color(color(p.ink_soft))
                    .child(text::zone_empty(l))
                    .into_any_element()
            } else {
                div()
                    .id(("zone-list", at))
                    .test_support()
                    .role(Role::List)
                    .aria_label(said.clone())
                    .v_flex()
                    .children(rows)
                    .into_any_element()
            };
            let drop_label = held.then(|| {
                div()
                    .id(("zone-drop", at))
                    .test_support()
                    .role(Role::Label)
                    .aria_label(zone.drop_label.clone())
                    .absolute()
                    .left(px(ITEM_GAP))
                    .right(px(ITEM_GAP))
                    .bottom(px(ITEM_GAP))
                    .h(px(FIELD_HEIGHT))
                    .h_flex()
                    .items_center()
                    .justify_center()
                    .bg(color(p.sheet))
                    .border_2()
                    .border_color(color(p.ink))
                    .text_color(color(p.ink))
                    .text_size(px(TEXT))
                    .line_height(relative(1.4))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child(SharedString::from(zone.drop_label))
            });
            let body = if slim {
                div()
                    .relative()
                    .child(self.marks.measure(Mark::ZoneRows(at)))
                    .child(inside)
                    .children(drop_label)
            } else {
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(self.marks.measure(Mark::ZoneRows(at)))
                    .child(
                        div()
                            .id(("zone-scroll", at))
                            .test_support()
                            // Out of the flow, so what it holds does not decide the height.
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&scroll)
                            .child(inside),
                    )
                    .child(
                        div().absolute().inset_0().child(
                            Scrollbar::new(&scroll)
                                .id(("zone-bar", at))
                                .axis(ScrollbarAxis::Vertical)
                                .viewport_from_layout(),
                        ),
                    )
                    .children(drop_label)
            };
            zones.push(
                div()
                    .id(("zone", at))
                    .test_support()
                    .role(Role::Group)
                    .aria_label(said)
                    .relative()
                    .v_flex()
                    .items_stretch()
                    .when(slim, |this| this.flex_none())
                    .when(!slim, |this| this.flex_1().min_h_0())
                    .min_w_0()
                    .border_color(rule)
                    .when(left_border, |this| this.border_l_1())
                    .when(top_border, |this| this.border_t_1())
                    .when(held, |this| this.bg(color(p.sheet)))
                    .child(self.marks.measure(Mark::Zone(at)))
                    .child(heading)
                    .child(body),
            );
        }

        let mut grid = div()
            .id("board")
            .test_support()
            .role(Role::Group)
            .aria_label(spec.name)
            .size_full()
            .v_flex()
            .items_stretch();
        let mut zones = zones.into_iter();
        if stacked > 0 {
            let stack: Vec<_> = zones.by_ref().take(stacked).collect();
            return grid
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .h_flex()
                        .items_stretch()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .v_flex()
                                .items_stretch()
                                .children(stack),
                        )
                        .children(zones),
                )
                .into_any_element();
        }
        loop {
            let line: Vec<_> = zones.by_ref().take(columns).collect();
            if line.is_empty() {
                break;
            }
            // `h_flex` centres: the zones have to fill the height of their row.
            grid = grid.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .h_flex()
                    .items_stretch()
                    .children(line),
            );
        }
        grid.into_any_element()
    }

    /// The zone a drop now would go into.
    pub(crate) fn drag_zone(&self) -> Option<usize> {
        match self.drag.as_ref()?.target? {
            crate::screens::tasks::drag::Target::Zone(zone) => Some(zone),
            _ => None,
        }
    }

    /// The keys of a row of the board that its controls do not take: the left and right
    /// arrows go to the zone beside, and with Alt the task goes there.
    fn key_on_board_task(
        &mut self,
        id: TaskId,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.picker.open.is_some() {
            return;
        }
        let m = &event.keystroke.modifiers;
        let Some(way) = Way::of(event.keystroke.key.as_str()) else {
            return;
        };
        if m.control || m.shift || m.platform {
            return;
        }
        let Some(zone) = self.board.zone_of(id) else {
            return;
        };
        let count = self.board.shown.len();
        let Some(to) = neighbour(zone, way, self.board.columns, count, self.board.stacked) else {
            // Nowhere to go there: the key is still the board's, not a scroll's.
            if m.alt || matches!(way, Way::Left | Way::Right) {
                cx.stop_propagation();
            }
            return;
        };
        if m.alt {
            cx.stop_propagation();
            self.move_to_zone(id, to, window, cx);
        } else if matches!(way, Way::Left | Way::Right) {
            cx.stop_propagation();
            // The row at the same height, or the last one if the zone has fewer.
            let at = self.board.shown[zone].iter().position(|&other| other == id);
            let target = &self.board.shown[to];
            if let Some(&row) = at
                .and_then(|at| target.get(at).or(target.last()))
                .or(target.first())
            {
                self.row_focus(row, cx).body.focus(window, cx);
            }
        }
    }

    /// Does what the board was told to do with a task dropped in `zone`, and keeps the
    /// focus on the task, wherever it went.
    pub(crate) fn move_to_zone(
        &mut self,
        id: TaskId,
        zone: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(on_drop) = self.board.on_drop.clone() else {
            return;
        };
        if !self.board.accepts(zone) {
            return;
        }
        // What is written in the detail is saved before, not over what the move changes.
        self.flush_detail(window, cx);
        on_drop(self, id, zone, window, cx);
        self.changed(cx);
        cx.notify();
        if self.task(id).is_some() {
            self.row_focus(id, cx).body.focus(window, cx);
        }
    }

    /// The zone under the pointer, as last drawn.
    pub(crate) fn zone_under(&self, pointer: Point<gpui_kit::Pixels>) -> Option<usize> {
        self.marks
            .all()
            .into_iter()
            .find_map(|(mark, bounds)| match mark {
                Mark::Zone(zone) if bounds.contains(&pointer) => Some(zone),
                _ => None,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_in_a_grid_of_two_by_two() {
        use Way::*;
        let n = |zone, way| neighbour(zone, way, 2, 4, 0);
        assert_eq!(n(0, Right), Some(1));
        assert_eq!(n(0, Down), Some(2));
        assert_eq!(n(0, Left), None);
        assert_eq!(n(0, Up), None);
        assert_eq!(n(1, Left), Some(0));
        assert_eq!(n(1, Right), None);
        assert_eq!(n(1, Down), Some(3));
        assert_eq!(n(3, Up), Some(1));
        assert_eq!(n(3, Left), Some(2));
        assert_eq!(n(3, Down), None);
        assert_eq!(n(2, Right), Some(3));
    }

    #[test]
    fn neighbours_stacked_and_in_columns() {
        use Way::*;
        // Stacked, one above the other: no zone beside.
        assert_eq!(neighbour(1, Up, 1, 4, 0), Some(0));
        assert_eq!(neighbour(1, Down, 1, 4, 0), Some(2));
        assert_eq!(neighbour(1, Left, 1, 4, 0), None);
        assert_eq!(neighbour(1, Right, 1, 4, 0), None);
        // In columns, one row: only left and right.
        assert_eq!(neighbour(1, Right, 3, 3, 0), Some(2));
        assert_eq!(neighbour(2, Right, 3, 3, 0), None);
        assert_eq!(neighbour(1, Up, 3, 3, 0), None);
        assert_eq!(neighbour(1, Down, 3, 3, 0), None);
        // A last row with fewer zones.
        assert_eq!(neighbour(2, Right, 2, 3, 0), None);
        assert_eq!(neighbour(1, Down, 2, 3, 0), None);
    }

    #[test]
    fn neighbours_with_a_stack_and_days_beside_it() {
        use Way::*;
        // Two zones in the first column, then three days: five zones.
        let n = |zone, way| neighbour(zone, way, 4, 5, 2);
        assert_eq!(n(0, Down), Some(1));
        assert_eq!(n(1, Up), Some(0));
        assert_eq!(n(0, Up), None);
        assert_eq!(n(1, Down), None);
        assert_eq!(n(0, Left), None);
        assert_eq!(n(1, Right), Some(2));
        assert_eq!(n(0, Right), Some(2));
        // From the first day, left is the zone with no date, the last of the stack.
        assert_eq!(n(2, Left), Some(1));
        assert_eq!(n(3, Left), Some(2));
        assert_eq!(n(2, Right), Some(3));
        assert_eq!(n(4, Right), None);
        assert_eq!(n(3, Up), None);
        assert_eq!(n(3, Down), None);
    }
}
