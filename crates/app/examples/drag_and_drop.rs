// SPDX-License-Identifier: GPL-3.0-or-later

//! Drag-and-drop feasibility example: a three-column board where cards are reordered
//! and moved between columns. Run it with
//! `cargo run -p open-productivity-app --example drag_and_drop`.

#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

// The crate root is the example file itself, so the module path is explicit.
#[path = "drag_and_drop/board.rs"]
mod board;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::{ActiveTheme as _, StyledExt as _, TitleBar};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Bounds, Context, DragMoveEvent, FocusHandle, KeyDownEvent, Pixels, Point, ScrollHandle,
    Task, TestSupportExt as _, Window, WindowBounds, canvas, div, px, size,
};

use crate::board::{Board, Card, CardId, Position, autoscroll_velocity, drop_index};

const TITLE: &str = "Arrastrar y soltar";
const GAP: f32 = 8.;
/// Nominal time between auto-scroll steps.
const TICK: Duration = Duration::from_millis(16);

/// The drag payload: which card is being moved.
#[derive(Clone, Copy)]
struct Dragged(CardId);

/// What follows the cursor.
struct Preview {
    card: Card,
    width: Pixels,
}

impl Render for Preview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        card_face(&self.card, cx)
            .w(self.width)
            .opacity(0.92)
            .shadow_lg()
            .border_color(cx.theme().primary)
    }
}

fn card_face(card: &Card, cx: &App) -> gpui_kit::Div {
    let theme = cx.theme();
    div()
        .v_flex()
        .gap_1()
        .px_3()
        .py_2()
        .rounded_md()
        .border_1()
        .border_color(theme.border)
        .bg(theme.secondary)
        .text_color(theme.foreground)
        .child(div().font_semibold().child(card.title.clone()))
        .children((0..card.extra_lines).map(|n| {
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(format!("Detalle {}", n + 1))
        }))
}

/// Measured geometry, filled while painting.
#[derive(Default)]
struct Layout {
    /// Card bounds in scroll-content space (independent of the scroll offset).
    cards: HashMap<CardId, Bounds<Pixels>>,
    /// Whole-column bounds, header included.
    columns: Vec<Bounds<Pixels>>,
}

struct DragState {
    card: CardId,
    pointer: Point<Pixels>,
    target: Option<Position>,
    /// Drives auto-scroll; dropping it stops the timer.
    _tick: Task<()>,
}

struct DragDemo {
    board: Board,
    drag: Option<DragState>,
    scrolls: Vec<ScrollHandle>,
    layout: Rc<RefCell<Layout>>,
    focus: FocusHandle,
}

impl DragDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let board = Board::demo();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            scrolls: board.columns.iter().map(|_| ScrollHandle::new()).collect(),
            layout: Rc::new(RefCell::new(Layout {
                columns: vec![Bounds::default(); board.columns.len()],
                ..Default::default()
            })),
            board,
            drag: None,
            focus,
        }
    }

    fn start_drag(
        &mut self,
        card: CardId,
        pointer: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Esc is delivered to the focused element.
        window.focus(&self.focus, cx);
        let tick = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                if !matches!(this.update(cx, |this, cx| this.tick(cx)), Ok(true)) {
                    break;
                }
            }
        });
        self.drag = Some(DragState {
            card,
            pointer,
            target: None,
            _tick: tick,
        });
        self.update_target();
        cx.notify();
    }

    fn column_at(&self, pointer: Point<Pixels>) -> Option<usize> {
        self.layout
            .borrow()
            .columns
            .iter()
            .position(|bounds| bounds.contains(&pointer))
    }

    /// Top and height of a card in window space, right now (follows the scroll offset).
    fn card_slot(&self, column: usize, id: CardId) -> Option<(Pixels, Pixels)> {
        let content = *self.layout.borrow().cards.get(&id)?;
        Some((
            content.origin.y + self.scrolls[column].offset().y,
            content.size.height,
        ))
    }

    fn update_target(&mut self) {
        let Some(pointer) = self.drag.as_ref().map(|d| d.pointer) else {
            return;
        };
        let target = self.column_at(pointer).map(|column| {
            let slots: Vec<(f32, f32)> = self.board.columns[column]
                .cards
                .iter()
                .filter_map(|card| self.card_slot(column, card.id))
                .map(|(top, height)| (f32::from(top), f32::from(height)))
                .collect();
            Position {
                column,
                index: drop_index(&slots, f32::from(pointer.y)),
            }
        });
        if let Some(drag) = self.drag.as_mut() {
            drag.target = target;
        }
    }

    fn drag_moved(&mut self, pointer: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(drag) = self.drag.as_mut() {
            drag.pointer = pointer;
            self.update_target();
            cx.notify();
        }
    }

    /// One auto-scroll step. Returns false once the drag is over, which ends the timer.
    fn tick(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(pointer) = self.drag.as_ref().map(|d| d.pointer) else {
            return false;
        };
        if !cx.has_active_drag() {
            // Dropped outside every column, so no drop handler ran.
            self.drag = None;
            cx.notify();
            return false;
        }
        if let Some(column) = self.column_at(pointer) {
            let handle = &self.scrolls[column];
            let max = handle.max_offset().y;
            let viewport = handle.bounds();
            let velocity = autoscroll_velocity(
                f32::from(pointer.y),
                f32::from(viewport.top()),
                f32::from(viewport.bottom()),
            );
            if max > px(0.) && velocity != 0. {
                let mut offset = handle.offset();
                let y = (offset.y - px(velocity * TICK.as_secs_f32())).clamp(-max, px(0.));
                if y != offset.y {
                    offset.y = y;
                    handle.set_offset(offset);
                    self.update_target();
                    cx.notify();
                }
            }
        }
        true
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_active_drag(window);
        self.drag = None;
        cx.notify();
    }

    fn drop_card(&mut self, card: CardId, cx: &mut Context<Self>) {
        let target = self.drag.take().and_then(|d| d.target);
        if let Some(to) = target {
            self.board.move_card(card, to);
        }
        cx.notify();
    }

    /// The indicator is hidden where dropping would change nothing.
    fn indicator(&self, column: usize) -> Option<Pixels> {
        let drag = self.drag.as_ref()?;
        let to = drag.target.filter(|t| t.column == column)?;
        if self.board.is_noop(drag.card, to) {
            return None;
        }
        let cards = &self.board.columns[column].cards;
        let gap = px(GAP);
        let y = match cards.get(to.index) {
            Some(next) => self.card_slot(column, next.id)?.0 - gap / 2.,
            None => match cards.last() {
                Some(last) => {
                    let (top, height) = self.card_slot(column, last.id)?;
                    top + height + gap / 2.
                }
                None => self.scrolls[column].bounds().top() + gap,
            },
        };
        let viewport = self.scrolls[column].bounds();
        Some(y.clamp(viewport.top(), viewport.bottom()))
    }

    fn column(&self, index: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let column = &self.board.columns[index];
        let handle = self.scrolls[index].clone();
        let layout = self.layout.clone();
        let view = cx.entity().downgrade();
        let dragging = self.drag.as_ref().map(|d| d.card);
        let column_top = self.layout.borrow().columns[index].top();

        let cards = column.cards.iter().map(|card| {
            let id = card.id;
            let seen = layout.clone();
            let drag_layout = layout.clone();
            let scroll = handle.clone();
            let preview = card.clone();
            let view = view.clone();
            card_face(card, cx)
                .id(("card", id.0 as usize))
                .test_support()
                .relative()
                .flex_none()
                .when(dragging == Some(id), |this| this.opacity(0.35))
                .on_drag(Dragged(id), move |_, _, window, cx| {
                    let pointer = window.mouse_position();
                    let width = seen_width(&drag_layout, id);
                    view.update(cx, |this, cx| this.start_drag(id, pointer, window, cx))
                        .ok();
                    cx.new(|_| Preview {
                        card: preview.clone(),
                        width,
                    })
                })
                .child(
                    canvas(
                        move |bounds, _, _| {
                            let mut content = bounds;
                            content.origin.y -= scroll.offset().y;
                            seen.borrow_mut().cards.insert(id, content);
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .size_full(),
                )
        });
        let column_bounds = self.layout.clone();

        div()
            .id(("column", index))
            .test_support()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .v_flex()
            .rounded_lg()
            .border_1()
            .border_color(theme.border)
            .bg(theme.muted)
            .on_drop(cx.listener(move |this, dragged: &Dragged, _, cx| {
                this.drop_card(dragged.0, cx);
            }))
            .child(div().px_3().py_2().font_semibold().child(format!(
                "{} ({})",
                column.title,
                column.cards.len()
            )))
            .child(
                div()
                    .id(("list", index))
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .v_flex()
                    .gap(px(GAP))
                    .p_2()
                    .overflow_y_scroll()
                    .track_scroll(&handle)
                    .children(cards),
            )
            .children(self.indicator(index).map(|y| {
                // Absolute, so showing it never moves a card.
                div()
                    .absolute()
                    .top(y - column_top - px(1.5))
                    .left(px(8.))
                    .right(px(8.))
                    .h(px(3.))
                    .rounded_full()
                    .bg(theme.primary)
            }))
            .child(
                canvas(
                    move |bounds, _, _| column_bounds.borrow_mut().columns[index] = bounds,
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
    }
}

fn seen_width(layout: &Rc<RefCell<Layout>>, id: CardId) -> Pixels {
    layout
        .borrow()
        .cards
        .get(&id)
        .map_or(px(240.), |bounds| bounds.size.width)
}

impl Render for DragDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // A drop outside the columns ends the drag without reaching any handler.
        if self.drag.is_some() && !cx.has_active_drag() {
            self.drag = None;
        }
        let columns: Vec<_> = (0..self.board.columns.len())
            .map(|i| self.column(i, cx))
            .collect();
        div()
            .size_full()
            .v_flex()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && cx.has_active_drag() {
                    this.cancel(window, cx);
                }
            }))
            .child(TitleBar::new().child(TITLE))
            .child(
                div()
                    .id("board")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .h_flex()
                    .items_stretch()
                    .gap_4()
                    .p_4()
                    .on_drag_move(cx.listener(|this, event: &DragMoveEvent<Dragged>, _, cx| {
                        this.drag_moved(event.event.position, cx);
                    }))
                    .children(columns),
            )
    }
}

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);

            // Closing the window ends the program.
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let mut options = TitleBar::window_options();
            if let Some(titlebar) = options.titlebar.as_mut() {
                titlebar.title = Some(TITLE.into());
            }
            options.window_bounds = Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(1100.), px(720.)),
                cx,
            )));

            gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| DragDemo::new(window, cx))
            })
            .detach_and_log_err(cx);
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::base::Root;
    use gpui_kit::test::{TestEventExt as _, TestWindowExt as _};
    use gpui_kit::{Entity, MouseButton, TestAppContext, WindowHandle, point};

    fn open(cx: &mut TestAppContext) -> (WindowHandle<Root>, Entity<DragDemo>) {
        cx.update(gpui_kit::init);
        let mut view = None;
        let handle = cx.open_window(size(px(1100.), px(720.)), |window, cx| {
            let v = cx.new(|cx| DragDemo::new(window, cx));
            view = Some(v.clone());
            Root::new(v, window, cx)
        });
        (handle, view.unwrap())
    }

    fn column(view: &Entity<DragDemo>, cx: &TestAppContext, column: usize) -> Vec<u32> {
        cx.read(|cx| {
            view.read(cx).board.columns[column]
                .cards
                .iter()
                .map(|c| c.id.0)
                .collect()
        })
    }

    fn total(view: &Entity<DragDemo>, cx: &TestAppContext) -> usize {
        (0..3).map(|c| column(view, cx, c).len()).sum()
    }

    /// Window-space centre of a card, after a fresh frame.
    fn card_center(window: &mut Window, id: u32, cx: &mut App) -> Point<Pixels> {
        window.render_frame(cx);
        window.find(("card", id as usize)).bounds().center()
    }

    /// A point `fraction` (0 = top, 1 = bottom) of the way down a card.
    fn card_at(window: &mut Window, id: u32, fraction: f32, cx: &mut App) -> Point<Pixels> {
        window.render_frame(cx);
        let bounds = window.find(("card", id as usize)).bounds();
        point(
            bounds.center().x,
            bounds.top() + bounds.size.height * fraction,
        )
    }

    #[gpui_kit::test]
    fn cards_have_different_heights_and_counts_show_in_titles(cx: &mut TestAppContext) {
        let (handle, view) = open(cx);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let heights: std::collections::HashSet<_> = (1..=3)
                .map(|id| f32::from(window.find(("card", id as usize)).bounds().size.height) as i32)
                .collect();
            assert_eq!(heights.len(), 3, "{heights:?}");
        })
        .unwrap();
        assert_eq!(column(&view, cx, 0).len(), 30);
        assert_eq!(column(&view, cx, 1).len(), 4);
        assert!(column(&view, cx, 2).is_empty());
        cx.read(|cx| assert!(view.read(cx).scrolls[0].max_offset().y > px(0.)));
    }

    #[gpui_kit::test]
    fn dragging_within_a_column_reorders_it(cx: &mut TestAppContext) {
        let (handle, view) = open(cx);
        cx.update_window(handle.into(), |_, window, cx| {
            // Card 1 below the middle of card 3: lands after it.
            let from = card_center(window, 1, cx);
            let to = card_at(window, 3, 0.8, cx);
            window.drag(from, to, cx);
        })
        .unwrap();
        assert_eq!(&column(&view, cx, 0)[..4], [2, 3, 1, 4]);
        // And back up, above the middle of card 2.
        cx.update_window(handle.into(), |_, window, cx| {
            let from = card_center(window, 1, cx);
            let to = card_at(window, 2, 0.2, cx);
            window.drag(from, to, cx);
        })
        .unwrap();
        assert_eq!(&column(&view, cx, 0)[..4], [1, 2, 3, 4]);
        assert_eq!(total(&view, cx), 34);
    }

    #[gpui_kit::test]
    fn dragging_to_another_column_and_to_the_empty_one(cx: &mut TestAppContext) {
        let (handle, view) = open(cx);
        cx.update_window(handle.into(), |_, window, cx| {
            let from = card_center(window, 2, cx);
            let to = card_at(window, 102, 0.8, cx);
            window.drag(from, to, cx);
        })
        .unwrap();
        assert_eq!(column(&view, cx, 1), [101, 102, 2, 103, 104]);
        assert_eq!(column(&view, cx, 0).len(), 29);
        cx.update_window(handle.into(), |_, window, cx| {
            let from = card_center(window, 3, cx);
            window.render_frame(cx);
            // Anywhere in the empty column's body, not just near the header.
            let to = window.find(("list", 2usize)).bounds().center();
            window.drag(from, to, cx);
        })
        .unwrap();
        assert_eq!(column(&view, cx, 2), [3]);
        assert_eq!(total(&view, cx), 34);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.find(("card", 3usize)).visible());
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn dropping_next_to_itself_changes_nothing(cx: &mut TestAppContext) {
        let (handle, view) = open(cx);
        let before = column(&view, cx, 0);
        cx.update_window(handle.into(), |_, window, cx| {
            let from = card_center(window, 2, cx);
            let to = card_at(window, 2, 0.9, cx);
            window.drag(from, to, cx);
        })
        .unwrap();
        assert_eq!(column(&view, cx, 0), before);
    }

    #[gpui_kit::test]
    fn the_indicator_shows_the_target_and_hides_next_to_the_dragged_card(cx: &mut TestAppContext) {
        let (handle, view) = open(cx);
        cx.update_window(handle.into(), |_, window, cx| {
            let from = card_center(window, 2, cx);
            window.pointer_move(from, None, cx);
            window.pointer_down(from, MouseButton::Left, cx);
            let heights = |window: &mut Window| -> Vec<f32> {
                (1..=5)
                    .map(|id| f32::from(window.find(("card", id as usize)).bounds().top()))
                    .collect()
            };
            let before = heights(window);
            let away = card_at(window, 4, 0.8, cx);
            window.pointer_move(point(from.x, from.y + px(6.)), Some(MouseButton::Left), cx);
            window.pointer_move(away, Some(MouseButton::Left), cx);
            assert!(cx.has_active_drag());
            let target = view.read(cx).drag.as_ref().unwrap().target;
            assert_eq!(
                target,
                Some(Position {
                    column: 0,
                    index: 4
                })
            );
            assert!(view.read(cx).indicator(0).is_some());
            // The line is an overlay: no card moved.
            assert_eq!(heights(window), before);
            // Next to the dragged card itself: no line, and the original stays dimmed in place.
            let beside = card_at(window, 2, 0.9, cx);
            window.pointer_move(beside, Some(MouseButton::Left), cx);
            assert!(view.read(cx).indicator(0).is_none());
            window.pointer_up(beside, MouseButton::Left, cx);
        })
        .unwrap();
        assert!(cx.read(|cx| view.read(cx).drag.is_none()));
    }

    #[gpui_kit::test]
    fn escape_cancels_the_drag(cx: &mut TestAppContext) {
        let (handle, view) = open(cx);
        let before = column(&view, cx, 0);
        cx.update_window(handle.into(), |_, window, cx| {
            let from = card_center(window, 1, cx);
            let to = card_at(window, 102, 0.5, cx);
            window.pointer_down(from, MouseButton::Left, cx);
            for step in 1..=4 {
                let x = from.x + (to.x - from.x) * (step as f32 / 4.);
                let y = from.y + (to.y - from.y) * (step as f32 / 4.);
                window.pointer_move(point(x, y), Some(MouseButton::Left), cx);
            }
            assert!(cx.has_active_drag());
            assert!(view.read(cx).drag.as_ref().unwrap().target.is_some());
            window.press("escape", cx);
            assert!(!cx.has_active_drag());
            assert!(view.read(cx).drag.is_none());
            assert!(view.read(cx).indicator(1).is_none());
            window.pointer_up(to, MouseButton::Left, cx);
        })
        .unwrap();
        assert_eq!(column(&view, cx, 0), before);
        assert_eq!(column(&view, cx, 1), [101, 102, 103, 104]);
    }

    #[gpui_kit::test]
    fn dropping_outside_the_columns_cancels(cx: &mut TestAppContext) {
        let (handle, view) = open(cx);
        let before = column(&view, cx, 0);
        cx.update_window(handle.into(), |_, window, cx| {
            let from = card_center(window, 1, cx);
            // The padding around the board is not part of any column.
            window.drag(from, point(px(4.), px(400.)), cx);
            assert!(!cx.has_active_drag());
            assert!(view.read(cx).drag.is_none());
        })
        .unwrap();
        assert_eq!(column(&view, cx, 0), before);
        assert_eq!(total(&view, cx), 34);
    }

    #[gpui_kit::test]
    fn a_click_does_not_start_a_drag(cx: &mut TestAppContext) {
        let (handle, view) = open(cx);
        let before = column(&view, cx, 0);
        cx.update_window(handle.into(), |_, window, cx| {
            window.click(("card", 1usize), cx);
            assert!(!cx.has_active_drag());
            // A wobble under the drag threshold is still a click.
            let at = card_center(window, 1, cx);
            window.pointer_down(at, MouseButton::Left, cx);
            window.pointer_move(point(at.x + px(1.), at.y), Some(MouseButton::Left), cx);
            assert!(!cx.has_active_drag());
            assert!(view.read(cx).drag.is_none());
            window.pointer_up(at, MouseButton::Left, cx);
        })
        .unwrap();
        assert_eq!(column(&view, cx, 0), before);
    }

    #[gpui_kit::test]
    fn the_long_column_scrolls_by_itself_near_the_edge_and_stops_on_drop(cx: &mut TestAppContext) {
        let (handle, view) = open(cx);
        let offset = |cx: &TestAppContext| cx.read(|cx| view.read(cx).scrolls[0].offset().y);
        let (viewport, from) = cx
            .update_window(handle.into(), |_, window, cx| {
                let from = card_center(window, 1, cx);
                window.render_frame(cx);
                let viewport = window.find(("list", 0usize)).bounds();
                (viewport, from)
            })
            .unwrap();
        let near_bottom = point(from.x, viewport.bottom() - px(10.));
        cx.update_window(handle.into(), |_, window, cx| {
            window.pointer_down(from, MouseButton::Left, cx);
            window.pointer_move(point(from.x, from.y + px(20.)), Some(MouseButton::Left), cx);
            window.pointer_move(near_bottom, Some(MouseButton::Left), cx);
            assert!(cx.has_active_drag());
        })
        .unwrap();
        assert_eq!(offset(cx), px(0.));
        // The pointer stays still while time passes.
        cx.executor().advance_clock(Duration::from_millis(300));
        cx.run_until_parked();
        let down = offset(cx);
        assert!(down < px(-50.), "{down:?}");
        // The target follows the content.
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let drag = view.read(cx).drag.as_ref().unwrap();
            assert!(drag.target.unwrap().index > 5, "{:?}", drag.target);
        })
        .unwrap();
        // It reaches the end and stops there.
        cx.executor().advance_clock(Duration::from_secs(10));
        cx.run_until_parked();
        let max = cx.read(|cx| view.read(cx).scrolls[0].max_offset().y);
        assert_eq!(offset(cx), -max);
        // Dragging back to the top edge scrolls the other way.
        cx.update_window(handle.into(), |_, window, cx| {
            window.pointer_move(
                point(from.x, viewport.top() + px(4.)),
                Some(MouseButton::Left),
                cx,
            );
        })
        .unwrap();
        cx.executor().advance_clock(Duration::from_millis(300));
        cx.run_until_parked();
        assert!(offset(cx) > -max);
        // Away from both edges nothing moves.
        let middle = point(from.x, viewport.center().y);
        cx.update_window(handle.into(), |_, window, cx| {
            window.pointer_move(middle, Some(MouseButton::Left), cx);
        })
        .unwrap();
        let rest = offset(cx);
        cx.executor().advance_clock(Duration::from_millis(300));
        cx.run_until_parked();
        assert_eq!(offset(cx), rest);
        // Back to the edge, then release: scrolling stops and the timer is gone.
        cx.update_window(handle.into(), |_, window, cx| {
            window.pointer_move(near_bottom, Some(MouseButton::Left), cx);
        })
        .unwrap();
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        assert!(offset(cx) < rest);
        cx.update_window(handle.into(), |_, window, cx| {
            window.pointer_up(near_bottom, MouseButton::Left, cx);
        })
        .unwrap();
        assert!(cx.read(|cx| view.read(cx).drag.is_none()));
        let stopped = offset(cx);
        cx.executor().advance_clock(Duration::from_secs(2));
        cx.run_until_parked();
        assert_eq!(offset(cx), stopped);
        assert_eq!(total(&view, cx), 34);
    }

    #[gpui_kit::test]
    fn escape_stops_the_auto_scroll(cx: &mut TestAppContext) {
        let (handle, view) = open(cx);
        let from = cx
            .update_window(handle.into(), |_, window, cx| card_center(window, 1, cx))
            .unwrap();
        let bottom = cx
            .update_window(handle.into(), |_, window, _| {
                window.find(("list", 0usize)).bounds().bottom() - px(10.)
            })
            .unwrap();
        cx.update_window(handle.into(), |_, window, cx| {
            window.pointer_down(from, MouseButton::Left, cx);
            window.pointer_move(point(from.x, from.y + px(20.)), Some(MouseButton::Left), cx);
            window.pointer_move(point(from.x, bottom), Some(MouseButton::Left), cx);
            window.press("escape", cx);
        })
        .unwrap();
        let stopped = cx.read(|cx| view.read(cx).scrolls[0].offset().y);
        cx.executor().advance_clock(Duration::from_secs(2));
        cx.run_until_parked();
        assert_eq!(cx.read(|cx| view.read(cx).scrolls[0].offset().y), stopped);
    }
}
