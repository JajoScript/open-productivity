// SPDX-License-Identifier: GPL-3.0-or-later

//! The controls that know about tasks and groups: the row of a task, the row of a group of
//! the panel and the field that says where a task is.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::accesskit::Toggled;
use gpui_kit::base::{Button as Pressable, Popup};
use gpui_kit::component::{Icon, IconName, StyledExt as _, tooltip::Tooltip};
use gpui_kit::prelude::*;
use gpui_kit::{
    AccessibleAction, Anchor, AnyElement, App, Bounds, ClickEvent, Div, ElementId, FocusHandle,
    FontWeight, Hsla, KeyDownEvent, KeyboardButton, MouseButton, Pixels, Role, SharedString,
    TestSupportExt as _, Window, canvas, div, px, relative,
};

use crate::components::controls::disclosure::chevron;
use crate::components::controls::glyph::Glyph;
use crate::components::controls::{Line, OnPress, focus_line, focus_visible, wire_press};
use crate::design::scale::*;
use crate::design::theme::{self, Palette, color};
use crate::design::ticks::{Ticker, check_square};
use crate::screens::tasks::drag::DragSource;

/// A mark of a task, as an icon with its name.
fn mark_icon(id: &'static str, name: SharedString, glyph: Glyph, ink: Hsla) -> impl IntoElement {
    div()
        .id(id)
        .test_support()
        .role(Role::Image)
        .aria_label(name)
        .child(glyph.draw(ink))
}

/// What a row says of a task besides its title.
#[derive(Clone, Default)]
pub struct RowDetail {
    /// The group the task is in, where the list does not say it.
    pub place: Option<SharedString>,
    /// When it is due, and whether that day is already past.
    pub due: Option<(SharedString, bool)>,
    /// How many of its steps are done, as "2/5", and a number that grows with it.
    pub steps: Option<(usize, SharedString)>,
    /// How it repeats, when it is pending and does.
    pub repeats: Option<SharedString>,
    /// The name of each mark the task has.
    pub urgent: Option<SharedString>,
    pub important: Option<SharedString>,
}

/// The focus of the two controls of a row.
#[derive(Clone)]
pub struct RowFocus {
    /// The box.
    pub check: FocusHandle,
    /// The rest of the row.
    pub body: FocusHandle,
}

impl RowFocus {
    pub fn new(cx: &mut App) -> Self {
        Self {
            check: cx.focus_handle(),
            body: cx.focus_handle(),
        }
    }
}

/// The up and down arrows move to the rows around, staying on the same control.
fn walk(
    previous: Option<FocusHandle>,
    next: Option<FocusHandle>,
) -> impl Fn(&KeyDownEvent, &mut Window, &mut App) {
    move |event, window, cx| {
        let target = match event.keystroke.key.as_str() {
            "up" => &previous,
            "down" => &next,
            _ => return,
        };
        // With a modifier it is another thing, for whoever is above.
        if event.keystroke.modifiers.modified() {
            return;
        }
        if let Some(target) = target {
            target.focus(window, cx);
        }
        cx.stop_propagation();
    }
}

/// A task: a box and its title, which breaks into as many lines as it needs. The box is a
/// checkbox that completes it, and the rest of the row a button that opens its detail: two
/// controls, so a screen reader can do either. The row is drawn as one, inverted under the
/// cursor, with the keyboard focus on either or while its detail is open. Space completes it
/// from both, and Enter from the box; with the keyboard on the box, a line goes around it.
#[derive(IntoElement)]
pub struct TaskRow {
    id: ElementId,
    /// What a screen reader says of the button.
    title: SharedString,
    /// What it says of the box.
    box_name: SharedString,
    /// What is drawn, with the places where it may be broken.
    shown: SharedString,
    completed: bool,
    focus: RowFocus,
    /// The rows the up and down arrows go to.
    previous: Option<RowFocus>,
    next: Option<RowFocus>,
    on_press: Option<OnPress>,
    on_open: Option<OnPress>,
    /// The id of the box; `id` is the one of the button.
    box_id: ElementId,
    detail: RowDetail,
    open: bool,
    drag: Option<DragSource>,
    /// It is the one being dragged: it stays in its place, dimmed.
    dragged: bool,
    inert: bool,
    /// How far its box is on the way of being completed, in a row that leaves.
    ticking: Option<(f32, f32)>,
}

impl TaskRow {
    pub fn new(
        id: impl Into<ElementId>,
        box_id: impl Into<ElementId>,
        title: impl Into<SharedString>,
        box_name: impl Into<SharedString>,
        shown: impl Into<SharedString>,
        completed: bool,
        focus: RowFocus,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            box_name: box_name.into(),
            shown: shown.into(),
            completed,
            focus,
            previous: None,
            next: None,
            on_press: None,
            on_open: None,
            box_id: box_id.into(),
            detail: RowDetail::default(),
            open: false,
            drag: None,
            dragged: false,
            inert: false,
            ticking: None,
        }
    }

    pub fn ticking(mut self, ticking: Option<(f32, f32)>) -> Self {
        self.ticking = ticking;
        self
    }

    /// Only painted, in a part that is closing.
    pub fn inert(mut self) -> Self {
        self.inert = true;
        self
    }

    pub fn detail(mut self, detail: RowDetail) -> Self {
        self.detail = detail;
        self
    }

    /// Whether the detail of this task is the one shown.
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn drag(mut self, source: Option<DragSource>, dragged: bool) -> Self {
        self.drag = source;
        self.dragged = dragged;
        self
    }

    pub fn on_open(mut self, on_open: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_open = Some(Rc::new(on_open));
        self
    }

    pub fn neighbours(mut self, previous: Option<RowFocus>, next: Option<RowFocus>) -> Self {
        self.previous = previous;
        self.next = next;
        self
    }

    pub fn on_press(mut self, on_press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(on_press));
        self
    }
}

impl RenderOnce for TaskRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let inert = self.inert;
        let on_box = !inert && focus_visible(&self.focus.check, window);
        let focused = !inert && (on_box || focus_visible(&self.focus.body, window));
        // Kept here and not left to a hover style: the box and the title change color too.
        let hovered =
            (!inert).then(|| window.use_keyed_state((self.id.clone(), "hover"), cx, |_, _| false));
        let dragged = self.dragged;
        let over = hovered.as_ref().is_some_and(|hovered| *hovered.read(cx));
        let inverted = !inert && !dragged && (self.open || focused || over);
        let paper = color(p.paper);
        let quiet = if theme::is_dark(cx) {
            p.rule
        } else {
            p.rule_faint
        };
        let (ink, soft) = if inverted {
            (paper, color(quiet))
        } else if dragged {
            (color(p.past), color(p.past))
        } else {
            (color(p.ink), color(p.ink_soft))
        };
        let fill = color(p.ink);
        let completed = self.completed;
        let (previous_box, previous) = self.previous.map(|row| (row.check, row.body)).unzip();
        let (next_box, next) = self.next.map(|row| (row.check, row.body)).unzip();
        let on_press = self.on_press;
        let on_open = self.on_open;
        let detail = self.detail;
        let error = color(p.error);

        let tick = if inverted { fill } else { paper };
        let mark = check_square(CHECK_ROW, completed, self.ticking, ink, soft, tick);
        // The row looks the same with the focus on either control: the box says it is its.
        // Around a square of its own, so the border of the box does not move the line.
        let mark = div()
            .relative()
            .flex_none()
            .child(mark)
            .when(on_box, |this| {
                this.child(focus_line(Line::Outside(ink, 0.)))
            });
        let place = detail.place;
        let repeats = detail.repeats;
        // The icon of a task that repeats, as small as the ones of the steps.
        let repeat_icon = |name: SharedString, tint: Hsla| {
            let icon = div()
                .flex_none()
                .child(Glyph::Repeat.draw_sized(tint, ICON_SMALL));
            if inert {
                icon.into_any_element()
            } else {
                icon.id("row-repeats")
                    .test_support()
                    .role(Role::Image)
                    .aria_label(name)
                    .into_any_element()
            }
        };
        let alone = repeats.clone().filter(|_| detail.due.is_none());
        let lone_repeat = alone.map(|name| repeat_icon(name, soft));
        let due = detail.due.map(|(said, past)| {
            let tint = if past && !inverted && !dragged {
                error
            } else {
                soft
            };
            div()
                .h_flex()
                .items_center()
                .gap(px(INLINE_GAP))
                .text_size(px(TEXT_SECONDARY))
                .line_height(relative(1.3))
                .text_color(tint)
                .when(past, |this| {
                    let icon = div()
                        .flex_none()
                        .child(Icon::new(IconName::TriangleAlert).size(px(ICON_SMALL)));
                    if inert {
                        this.child(icon)
                    } else {
                        this.child(icon.id("row-overdue").test_support())
                    }
                })
                .child(said)
                .when_some(repeats, |this, name| this.child(repeat_icon(name, tint)))
        });
        let after_due = due.is_some() || lone_repeat.is_some();
        let id = self.id.clone();
        let steps = detail.steps.map(|(value, said)| {
            div()
                .h_flex()
                .items_center()
                .gap(px(INLINE_GAP))
                .text_size(px(TEXT_SECONDARY))
                .line_height(relative(1.3))
                .text_color(soft)
                .when(after_due, |this| this.child("·"))
                .map(|this| {
                    let icon = div()
                        .flex_none()
                        .child(Glyph::Steps.draw_sized(soft, ICON_SMALL));
                    if inert {
                        this.child(icon)
                    } else {
                        this.child(icon.id("row-steps").test_support())
                    }
                })
                .map(|this| {
                    if inert {
                        this.child(said)
                    } else {
                        this.child(Ticker::new(format!("steps-{id}"), value, said))
                    }
                })
        });
        let marks = (detail.urgent.is_some() || detail.important.is_some()).then(|| {
            div()
                .flex_none()
                .h_flex()
                .gap(px(INLINE_GAP))
                .mt(px(HAIR_GAP))
                .when_some(detail.urgent, |this, name| {
                    if inert {
                        this.child(Glyph::Bolt.draw(ink))
                    } else {
                        this.child(mark_icon("row-urgent", name, Glyph::Bolt, ink))
                    }
                })
                .when_some(detail.important, |this, name| {
                    if inert {
                        this.child(Glyph::Flag.draw(ink))
                    } else {
                        this.child(mark_icon("row-important", name, Glyph::Flag, ink))
                    }
                })
        });

        let content = div()
            .flex_1()
            .min_w_0()
            .v_flex()
            .gap(px(HAIR_GAP))
            .child(
                div()
                    .text_size(px(TEXT))
                    .line_height(relative(1.4))
                    .map(|this| {
                        if completed {
                            this.text_color(soft).line_through()
                        } else {
                            this.font_weight(FontWeight::SEMIBOLD)
                        }
                    })
                    .child(self.shown),
            )
            .when(
                place.is_some() || due.is_some() || steps.is_some() || lone_repeat.is_some(),
                |this| {
                    this.child(
                        div()
                            .h_flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(INLINE_GAP))
                            .children(place.map(|place| {
                                let said =
                                    if due.is_some() || steps.is_some() || lone_repeat.is_some() {
                                        format!("{place} ·")
                                    } else {
                                        place.to_string()
                                    };
                                div()
                                    .min_w_0()
                                    .text_size(px(TEXT_SECONDARY))
                                    .line_height(relative(1.3))
                                    .text_color(soft)
                                    .child(said)
                            }))
                            .children(due)
                            .children(lone_repeat)
                            .children(steps),
                    )
                },
            );
        // Around the box, at the padding of the row, on the first line.
        let around_box = || {
            div()
                .flex_none()
                .ml(px(ROW_PAD - (CHECK_TARGET - CHECK_ROW) / 2.))
                .mt(px(ROW_PAD + (TEXT * 1.4 - CHECK_TARGET) / 2.))
        };
        if inert {
            let check = div()
                .h_flex()
                .items_center()
                .justify_center()
                .size(px(CHECK_TARGET))
                .child(mark);
            let body = row_body(div().h_flex(), ink).child(content).children(marks);
            return div()
                .relative()
                .w_full()
                .min_w_0()
                .h_flex()
                .items_start()
                .text_color(ink)
                .child(around_box().child(check))
                .child(body)
                .into_any_element();
        }

        // Larger than the box it draws, so it is not missed.
        let check = Pressable::new(self.box_id)
            .accessibility_label(self.box_name)
            .role(Role::CheckBox)
            .aria_toggled(if completed {
                Toggled::True
            } else {
                Toggled::False
            })
            .track_focus(&self.focus.check)
            .when_some(on_press.clone(), |this, toggle| {
                let for_reader = toggle.clone();
                this.on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    toggle(window, cx)
                })
                .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                    for_reader(window, cx)
                })
            })
            .on_key_down(walk(previous_box, next_box))
            .flex_none()
            .size(px(CHECK_TARGET))
            .child(mark);
        // The one place of the row that does not drag it.
        let check = around_box()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(check);

        let body = Pressable::new(self.id.clone())
            .accessibility_label(self.title)
            .track_focus(&self.focus.body)
            .when_some(on_press.zip(on_open.clone()), |this, (toggle, open)| {
                let for_reader = open.clone();
                this.on_click(move |event, window, cx| {
                    cx.stop_propagation();
                    match event {
                        ClickEvent::Keyboard(key)
                            if matches!(key.button, KeyboardButton::Space) =>
                        {
                            toggle(window, cx)
                        }
                        _ => open(window, cx),
                    }
                })
                .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                    for_reader(window, cx)
                })
            })
            .on_key_down(walk(previous, next))
            .map(|this| row_body(this, ink))
            .child(content)
            .children(marks);

        div()
            .id((self.id, "row"))
            .when_some(hovered, |this, hovered| {
                this.on_hover(move |over, _, cx| {
                    hovered.update(cx, |hovered, cx| {
                        *hovered = *over;
                        cx.notify();
                    })
                })
            })
            // The space around the box opens too, as the rest of the row.
            .when_some(on_open, |this, open| {
                this.on_click(move |_, window, cx| open(window, cx))
            })
            .relative()
            .w_full()
            .min_w_0()
            .h_flex()
            .items_start()
            .cursor_pointer()
            .text_color(ink)
            .when(inverted, |this| this.bg(fill))
            .child(check)
            .child(body)
            .when(focused && !dragged, |this| {
                this.child(focus_line(Line::Inside(paper)))
            })
            .map(|this| match self.drag {
                Some(source) => source.wire(this),
                None => this,
            })
            .into_any_element()
    }
}

/// Where the title of a row and what it says of the task go.
fn row_body<E: Styled>(body: E, ink: Hsla) -> E {
    body.flex_1()
        .min_w_0()
        .justify_start()
        .items_start()
        .gap(px(ITEM_GAP))
        .pl(px(ITEM_GAP - (CHECK_TARGET - CHECK_ROW) / 2.))
        .pr(px(ROW_PAD))
        .py(px(ROW_PAD))
        .text_color(ink)
}

/// What a key does on a group of the panel.
pub type OnKey = Rc<dyn Fn(&KeyDownEvent, &mut Window, &mut App)>;

/// A group in the panel of the tasks: the button that shows its subgroups, if it has any, its
/// name and how much is pending in it, and the button of its menu. The row is drawn as one,
/// inverted when it is the one on screen, under the cursor or with the keyboard on it.
#[derive(IntoElement)]
pub struct GroupRow {
    pub id: ElementId,
    pub name: SharedString,
    /// What a screen reader says of it.
    pub said: SharedString,
    pub count: Option<usize>,
    pub icon: Icon,
    /// Under another group.
    pub nested: bool,
    /// Whether its subgroups are shown; `None` without any.
    pub expanded: Option<bool>,
    /// How far open its subgroups are.
    pub turned: f32,
    /// Its place among its siblings, from one, and how many they are.
    pub place: (usize, usize),
    pub active: bool,
    pub focus: FocusHandle,
    pub on_open: OnPress,
    pub on_toggle: OnPress,
    pub on_key: OnKey,
    /// The id, name and focus of the button that shows the subgroups.
    pub chevron: (ElementId, SharedString),
    /// Whether the menu is open, and the button of it, which shows the menu.
    pub menu_open: bool,
    pub more: (ElementId, SharedString, FocusHandle, OnPress),
    /// Where the button of the menu was drawn: pressing it is not pressing outside.
    pub more_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub menu: Option<AnyElement>,
    pub drag: DragSource,
    /// It is the one being dragged: it stays in its place, dimmed.
    pub dragged: bool,
    /// A drop now would go into it.
    pub target: bool,
}

impl RenderOnce for GroupRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let counted = format!("{}", self.id);
        let p = theme::palette(cx);
        let hovered = window.use_keyed_state((self.id.clone(), "hover"), cx, |_, _| false);
        let (more_id, more_name, more_focus, on_more) = self.more;
        let focused = focus_visible(&self.focus, window) || focus_visible(&more_focus, window);
        let held = self.focus.is_focused(window) || more_focus.is_focused(window);
        let (dragged, target) = (self.dragged, self.target);
        let inverted = !dragged && (self.active || focused || self.menu_open || target);
        let over = !dragged && *hovered.read(cx);
        let (ink, paper) = (color(p.ink), color(p.paper));
        let hover = color(p.rule_faint);
        let soft = if dragged {
            p.past
        } else if !inverted {
            p.ink_soft
        } else if theme::is_dark(cx) {
            p.rule
        } else {
            p.rule_faint
        };
        let text = if inverted {
            paper
        } else if dragged {
            color(p.past)
        } else {
            ink
        };
        // Already inverted as the one on screen, the destination takes a line inside.
        let marked = target && self.active;
        let show_more = !dragged && (self.active || over || held || self.menu_open);

        let chevron = self.expanded.map(|expanded| {
            let (id, name) = self.chevron;
            let toggle = self.on_toggle;
            let turned = self.turned;
            Pressable::new(id)
                .accessibility_label(name)
                .aria_expanded(expanded)
                .tab_stop(false)
                .map(|this| wire_press(this, toggle))
                .size_full()
                .cursor_pointer()
                .child(chevron(turned))
        });

        let count = self.count;
        let on_open = self.on_open;
        let on_key = self.on_key;
        let tip = self.name.clone();
        let body = Pressable::new(self.id.clone())
            .accessibility_label(self.said)
            .role(Role::TreeItem)
            .aria_selected(self.active)
            .aria_level(if self.nested { 2 } else { 1 })
            .aria_position_in_set(self.place.0)
            .aria_size_of_set(self.place.1)
            .when_some(self.expanded, |this, expanded| this.aria_expanded(expanded))
            .track_focus(&self.focus)
            .map(|this| wire_press(this, on_open))
            .on_key_down(move |event, window, cx| on_key(event, window, cx))
            .flex_1()
            .min_w_0()
            .h_full()
            .justify_start()
            .gap(px(ROW_PAD))
            .pl(px(INLINE_GAP))
            .cursor_pointer()
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .child(self.icon.size(px(ICON)).flex_none())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_left()
                    .line_height(relative(1.4))
                    .child(self.name),
            )
            .when_some(count, |this, count| {
                this.child(
                    div()
                        .flex_none()
                        .text_size(px(TEXT_SECONDARY))
                        .text_color(color(soft))
                        .child(Ticker::new(counted, count, count.to_string())),
                )
            });

        let bounds = self.more_bounds;
        let more = show_more.then(|| {
            let button = div()
                .relative()
                .flex_none()
                .size(px(SMALL_BUTTON))
                .child(
                    Pressable::new(more_id.clone())
                        .accessibility_label(more_name)
                        .aria_expanded(self.menu_open)
                        .track_focus(&more_focus)
                        .map(|this| wire_press(this, on_more))
                        .relative()
                        .size_full()
                        .cursor_pointer()
                        .child(Icon::new(IconName::Ellipsis).size(px(ICON)).flex_none())
                        .when(focus_visible(&more_focus, window), |this| {
                            this.child(focus_line(Line::Inside(text)))
                        }),
                )
                .when(self.menu_open, |this| {
                    this.child(
                        canvas(move |drawn, _, _| bounds.set(drawn), |_, (), _, _| {})
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full(),
                    )
                });
            Popup::new((more_id, "popup"), button)
                .anchor(Anchor::TopLeft)
                .offset(px(HAIR_GAP))
                .flex_none()
                .when_some(self.menu, |this, menu| this.content(menu))
        });

        let row_focused = !dragged && focus_visible(&self.focus, window);
        // Neither the arrow nor the menu drag the row.
        let stays =
            |this: Div| this.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        div()
            .id((self.id, "row"))
            .on_hover(move |over, _, cx| {
                hovered.update(cx, |hovered, cx| {
                    *hovered = *over;
                    cx.notify();
                })
            })
            .relative()
            .flex_none()
            .w_full()
            .h(px(NAV_ITEM_HEIGHT))
            .h_flex()
            .items_center()
            .pl(px(
                GROUP_INDENT + if self.nested { SUBGROUP_INDENT } else { 0. }
            ))
            // Without the button, the number is under those of the lists.
            .pr(px(if show_more { INLINE_GAP } else { ITEM_GAP }))
            .text_size(px(TEXT))
            .text_color(text)
            .map(|this| {
                if inverted {
                    this.bg(ink).font_weight(FontWeight::SEMIBOLD)
                } else {
                    this.font_weight(FontWeight::MEDIUM)
                        .when(over, |this| this.bg(hover))
                }
            })
            .child(
                div()
                    .flex_none()
                    .w(px(CHEVRON_WIDTH))
                    .h(px(SMALL_BUTTON))
                    // Without subgroups the room for the arrow is part of the row.
                    .when(chevron.is_some(), stays)
                    .children(chevron),
            )
            .child(body)
            .children(more.map(|more| stays(div()).flex_none().ml(px(LABEL_GAP)).child(more)))
            .when(row_focused || marked, |this| {
                this.child(focus_line(Line::Inside(paper)))
            })
            .map(|this| self.drag.wire(this))
    }
}

/// A subgroup only painted, under a group that is closing.
pub fn leaving_subgroup(name: SharedString, count: Option<usize>, icon: Icon, p: Palette) -> Div {
    div()
        .flex_none()
        .w_full()
        .h(px(NAV_ITEM_HEIGHT))
        .h_flex()
        .items_center()
        .gap(px(ROW_PAD))
        .pl(px(GROUP_INDENT
            + SUBGROUP_INDENT
            + CHEVRON_WIDTH
            + INLINE_GAP))
        .pr(px(ITEM_GAP))
        .text_size(px(TEXT))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color(p.ink))
        .child(icon.size(px(ICON)).flex_none())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .line_height(relative(1.4))
                .child(name),
        )
        .when_some(count, |this, count| {
            this.child(
                div()
                    .flex_none()
                    .text_size(px(TEXT_SECONDARY))
                    .text_color(color(p.ink_soft))
                    .child(count.to_string()),
            )
        })
}

/// The field of the detail that says where a task is and opens the list to move it.
#[derive(IntoElement)]
pub struct PlaceField {
    pub id: &'static str,
    /// Shown and not changeable: it is no tab stop and does not answer.
    pub disabled: bool,
    pub name: SharedString,
    /// What a screen reader says: what the field is and what it has.
    pub said: SharedString,
    pub icon: Option<Icon>,
    pub glyph: Option<Glyph>,
    pub open: bool,
    pub focus: FocusHandle,
    pub on_press: OnPress,
}

impl RenderOnce for PlaceField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let focused = focus_visible(&self.focus, window);
        let ink = color(p.ink);
        let on_press = self.on_press;
        let disabled = self.disabled;
        let ink = if disabled { color(p.ink_soft) } else { ink };
        Pressable::new(self.id)
            .accessibility_label(self.said)
            .aria_expanded(self.open)
            .track_focus(&self.focus)
            .disabled(disabled)
            .tab_stop(!disabled)
            .when(!disabled, |this| wire_press(this, on_press))
            .relative()
            .w_full()
            .h(px(FIELD_HEIGHT))
            .flex_none()
            .justify_start()
            .gap(px(CONTROL_GAP))
            .px(px(ROW_PAD))
            .border_1()
            .border_color(if disabled { color(p.rule) } else { ink })
            .text_color(ink)
            .text_size(px(TEXT))
            .when(!disabled, |this| this.cursor_pointer())
            .children(self.icon.map(|icon| icon.size(px(ICON)).flex_none()))
            .children(self.glyph.map(|glyph| glyph.draw(ink)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_left()
                    .line_height(relative(1.4))
                    .child(self.name),
            )
            .child(
                Icon::new(IconName::ChevronDown)
                    .size(px(ICON_SMALL))
                    .flex_none(),
            )
            .when(focused && !disabled, |this| {
                this.child(focus_line(Line::Outside(ink, 1.)))
            })
    }
}
