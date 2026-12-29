// SPDX-License-Identifier: GPL-3.0-or-later

//! The controls of the design, drawn here because the library's cannot: a primary action with
//! a cut corner, borders of ink, and a focus line 2 px thick set 2 px away from the control.
//!
//! All of them stand on `gpui_kit::base::Button`, which already does what a control must:
//! role and accessible name, Enter and Space, the focus handle and the tab stop, and the
//! action a screen reader invokes. What is added is only how it looks.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::accesskit::Toggled;
use gpui_kit::base::{Button as Pressable, Popup};
use gpui_kit::component::{Icon, IconName, StyledExt as _, tooltip::Tooltip};
use gpui_kit::prelude::*;
use gpui_kit::{
    AccessibleAction, Anchor, AnyElement, App, Bounds, ClickEvent, Div, ElementId, FocusHandle,
    FontWeight, Hsla, KeyDownEvent, KeyboardButton, MouseButton, PathBuilder, Pixels, Role,
    SharedString, Stateful, TestSupportExt as _, Window, canvas, div, point, px, radians, relative,
};

use super::drag::DragSource;
use super::parts::{label_text, title};
use super::scale::*;
use super::ticks::{Ticker, check_square, ticking};
use crate::fonts;
use crate::theme::{self, Palette, color};

/// What a control does when it is pressed, by pointer, by Enter or Space, or by a screen reader.
pub type OnPress = Rc<dyn Fn(&mut Window, &mut App)>;

/// The focus handle of a control. It lives as long as the control keeps its id.
pub(super) fn focus_handle(id: &ElementId, window: &mut Window, cx: &mut App) -> FocusHandle {
    window
        .use_keyed_state(id.clone(), cx, |_, cx| cx.focus_handle())
        .read(cx)
        .clone()
}

/// Runs `on_press` for the pointer, the keyboard and a screen reader. The last one needs its
/// own handler: without it the library clicks where the control is drawn, and nothing happens
/// when that place is scrolled out of view.
pub(super) fn wire_press(control: Pressable, on_press: OnPress) -> Pressable {
    let for_reader = on_press.clone();
    control
        .on_click(move |_, window, cx| on_press(window, cx))
        .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
            for_reader(window, cx)
        })
}

/// The line is drawn only when the keyboard put the focus there, as a click would not need it.
pub(super) fn focus_visible(handle: &FocusHandle, window: &Window) -> bool {
    handle.is_focused(window) && window.last_input_was_keyboard()
}

/// Where the focus line goes.
#[derive(Clone, Copy)]
pub(super) enum Line {
    /// 2 px thick, with 2 px of space between it and the edge of the control, whose border
    /// is as wide as the second value: the line is placed from inside of it.
    Outside(Hsla, f32),
    /// For a control that touches its neighbours: inside it, 2 px from the edge.
    Inside(Hsla),
}

pub(super) fn focus_line(line: Line) -> impl IntoElement {
    let (color, inset) = match line {
        Line::Outside(color, border) => (color, -4. - border),
        Line::Inside(color) => (color, 2.),
    };
    div()
        .id("focus-line")
        .test_support()
        .absolute()
        .top(px(inset))
        .left(px(inset))
        .right(px(inset))
        .bottom(px(inset))
        .border_2()
        .border_color(color)
}

/// The line around a field that already has a border of 2 px while it is not focused.
pub fn framed_field_focus(ink: Hsla) -> impl IntoElement {
    focus_line(Line::Outside(ink, 2.))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Signal fill and a cut corner. One per screen.
    Primary,
    /// A border of ink and nothing else.
    Secondary,
}

/// A wide block with its text at the left and, if it has one, an icon at the right.
#[derive(IntoElement)]
pub struct Action {
    id: ElementId,
    kind: Kind,
    label: SharedString,
    /// What a screen reader says when it is not what is drawn.
    name: Option<SharedString>,
    icon: Option<IconName>,
    /// What key does the same, at the right.
    hint: Option<SharedString>,
    width: Option<Pixels>,
    disabled: bool,
    /// Takes the focus when it is drawn, once: where it goes after something that had it
    /// is gone.
    autofocus: bool,
    on_press: Option<OnPress>,
}

impl Action {
    pub fn new(id: impl Into<ElementId>, kind: Kind, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            kind,
            label: label.into(),
            name: None,
            icon: None,
            hint: None,
            width: None,
            disabled: false,
            autofocus: false,
            on_press: None,
        }
    }

    pub fn autofocus(mut self, autofocus: bool) -> Self {
        self.autofocus = autofocus;
        self
    }

    /// A name for screen readers that says more than the label, as when several actions
    /// have the same one.
    pub fn named(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn width(mut self, width: Pixels) -> Self {
        self.width = Some(width);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_press(mut self, on_press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(on_press));
        self
    }
}

/// Colors of an action in each of its states.
struct ActionColors {
    fill: Hsla,
    hover: Hsla,
    pressed: Hsla,
    text: Hsla,
    border: Hsla,
}

fn action_colors(kind: Kind, disabled: bool, p: Palette) -> ActionColors {
    let transparent = Hsla::transparent_black();
    match (kind, disabled) {
        // No signal fill when it cannot be pressed.
        (_, true) => ActionColors {
            fill: transparent,
            hover: transparent,
            pressed: transparent,
            text: color(p.ink_soft),
            border: color(p.rule),
        },
        (Kind::Primary, false) => ActionColors {
            fill: color(p.signal),
            hover: color(p.signal_hover),
            pressed: color(p.signal_active),
            text: color(p.on_signal),
            border: transparent,
        },
        (Kind::Secondary, false) => ActionColors {
            fill: transparent,
            hover: color(p.rule_faint),
            pressed: color(p.rule),
            text: color(p.ink),
            border: color(p.ink),
        },
    }
}

impl RenderOnce for Action {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let colors = action_colors(self.kind, self.disabled, p);
        let handle = focus_handle(&self.id, window, cx);
        if self.autofocus {
            handle.focus(window, cx);
        }
        let focused = focus_visible(&handle, window);
        let cut = self.kind == Kind::Primary && !self.disabled;
        // The corner is hidden with the color of the cell the action sits in.
        let cover = color(p.sheet);
        // The primary action has no border: one in the color of the fill would outline
        // the corner that is cut away.
        let border = if self.kind != Kind::Primary || self.disabled {
            1.
        } else {
            0.
        };
        let (hover, pressed) = (colors.hover, colors.pressed);
        let on_press = self.on_press.filter(|_| !self.disabled);
        let weight = if self.kind == Kind::Primary {
            FontWeight::BOLD
        } else {
            FontWeight::SEMIBOLD
        };

        Pressable::new(self.id)
            .accessibility_label(self.name.unwrap_or_else(|| self.label.clone()))
            .track_focus(&handle)
            .disabled(self.disabled)
            .when_some(on_press, |this, on_press| wire_press(this, on_press))
            .relative()
            .flex_none()
            .h(px(BUTTON_HEIGHT))
            .when_some(self.width, |this, width| this.w(width))
            .px(px(BLOCK_GAP))
            .gap(px(CONTROL_GAP))
            .justify_between()
            .when(border > 0., |this| {
                this.border_1().border_color(colors.border)
            })
            .bg(colors.fill)
            .text_color(colors.text)
            .text_size(px(TEXT))
            .font_weight(weight)
            .when(!self.disabled, |this| {
                this.cursor_pointer()
                    .hover(|style| style.bg(hover))
                    .active(|style| style.bg(pressed))
            })
            .child(div().min_w_0().child(self.label))
            .when_some(self.hint, |this, hint| {
                this.child(
                    div()
                        .flex_none()
                        .text_size(px(TEXT_SECONDARY))
                        .font_weight(FontWeight::NORMAL)
                        .child(hint),
                )
            })
            .when_some(self.icon, |this, icon| {
                this.child(Icon::new(icon).size(px(ICON)).flex_none())
            })
            .when(cut, |this| this.child(corner(cover)))
            .when(focused, |this| {
                this.child(focus_line(Line::Outside(color(p.ink), border)))
            })
    }
}

/// A triangle in the color of the cell, over the bottom-right corner: the cut.
fn corner(cover: Hsla) -> impl IntoElement {
    div().absolute().right_0().bottom_0().size(px(CUT)).child(
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let mut path = PathBuilder::fill();
                path.move_to(point(bounds.origin.x, bounds.bottom()));
                path.line_to(point(bounds.right(), bounds.origin.y));
                path.line_to(point(bounds.right(), bounds.bottom()));
                path.close();
                if let Ok(path) = path.build() {
                    window.paint_path(path, cover);
                }
            },
        )
        .size_full(),
    )
}

/// A numbered row of a list of places: a large number, the name and, under it, the path,
/// which is cut at its start when the line is short so that the last folder is seen whole,
/// and the shortcut at the right. The whole row is the control, inverted under the cursor
/// or with the keyboard focus.
#[derive(IntoElement)]
pub struct RecentRow {
    index: usize,
    /// What a screen reader says: the name, the whole path and the shortcut.
    name: SharedString,
    /// What is drawn as the name, with the places where it may be broken.
    shown: SharedString,
    /// The path in two pieces: the first gives way, the second is kept whole.
    path: (SharedString, SharedString),
    /// The whole path, for the cursor.
    tip: SharedString,
    shortcut: SharedString,
    /// What is said instead of the path when the folder is not there.
    missing: Option<SharedString>,
    autofocus: bool,
    on_press: Option<OnPress>,
}

impl RecentRow {
    pub fn new(
        index: usize,
        name: impl Into<SharedString>,
        shown: impl Into<SharedString>,
        path: (String, String),
        tip: impl Into<SharedString>,
        shortcut: impl Into<SharedString>,
    ) -> Self {
        Self {
            index,
            name: name.into(),
            shown: shown.into(),
            path: (path.0.into(), path.1.into()),
            tip: tip.into(),
            shortcut: shortcut.into(),
            missing: None,
            autofocus: false,
            on_press: None,
        }
    }

    pub fn missing(mut self, missing: Option<&'static str>) -> Self {
        self.missing = missing.map(Into::into);
        self
    }

    pub fn autofocus(mut self, autofocus: bool) -> Self {
        self.autofocus = autofocus;
        self
    }

    pub fn on_press(mut self, on_press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(on_press));
        self
    }
}

impl RenderOnce for RecentRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let index = self.index;
        let id: ElementId = ("recent", index).into();
        let handle = focus_handle(&id, window, cx);
        if self.autofocus {
            handle.focus(window, cx);
        }
        let focused = focus_visible(&handle, window);
        // Kept here and not left to a hover style: the texts change color with the fill.
        let hovered = window.use_keyed_state(("recent-hover", index), cx, |_, _| false);
        let inverted = focused || *hovered.read(cx);
        let paper = color(p.paper);
        // The quiet tone on ink is the line color that reads on it in each theme.
        let quiet = if theme::is_dark(cx) {
            p.rule
        } else {
            p.rule_faint
        };
        let (ink, soft, error) = if inverted {
            (paper, color(quiet), color(quiet))
        } else {
            (color(p.ink), color(p.ink_soft), color(p.error))
        };
        let fill = color(p.ink);
        let on_press = self.on_press;
        let tip = self.tip;
        let (head, tail) = self.path;
        let is_missing = self.missing.is_some();

        let place = match self.missing {
            Some(missing) => div()
                .id(("recent-missing", index))
                .test_support()
                .w_full()
                .min_w_0()
                .h_flex()
                .gap(px(INLINE_GAP))
                .text_color(error)
                .child(
                    Icon::new(IconName::TriangleAlert)
                        .size(px(ICON_SMALL))
                        .flex_none(),
                )
                .child(div().min_w_0().child(missing)),
            None => div()
                .id(("recent-path", index))
                .test_support()
                .w_full()
                .min_w_0()
                .h_flex()
                .text_color(soft)
                .when(!head.is_empty(), |this| {
                    this.child(
                        div()
                            .id(("recent-path-head", index))
                            .test_support()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis_start()
                            // What is left of a cut text goes before it, not between it
                            // and the last folder.
                            .text_right()
                            .child(head),
                    )
                })
                .child(
                    div()
                        .id(("recent-path-tail", index))
                        .test_support()
                        // Gives way only if it is wider than the whole line.
                        .flex_none()
                        .max_w_full()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis_start()
                        .child(tail),
                ),
        };

        Pressable::new(id)
            .accessibility_label(self.name)
            .track_focus(&handle)
            .when_some(on_press, |this, on_press| wire_press(this, on_press))
            .on_hover(move |over, _, cx| {
                hovered.update(cx, |hovered, cx| {
                    *hovered = *over;
                    cx.notify();
                })
            })
            .relative()
            .flex_1()
            .min_w_0()
            .justify_start()
            .gap(px(ITEM_GAP))
            .px(px(CONTROL_GAP))
            .py(px(ROW_PAD))
            .cursor_pointer()
            .text_color(ink)
            .when(inverted, |this| this.bg(fill))
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .child(
                div()
                    .id(("recent-number", index))
                    .test_support()
                    .flex_none()
                    .w(px(NUMBER_WIDTH))
                    .whitespace_nowrap()
                    .font_family(fonts::DISPLAY)
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_size(px(TEXT_NUMBER))
                    .text_color(soft)
                    .child(format!("{:02}", index + 1)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .v_flex()
                    .items_start()
                    .gap(px(HAIR_GAP))
                    .child(
                        div()
                            .id(("recent-name", index))
                            .test_support()
                            .min_w_0()
                            .text_size(px(TEXT_SECTION))
                            .font_weight(FontWeight::SEMIBOLD)
                            .line_height(relative(1.25))
                            .when(is_missing, |this| this.text_color(soft))
                            .child(self.shown),
                    )
                    .child(
                        place
                            .text_size(px(TEXT_SECONDARY))
                            .line_height(relative(1.3)),
                    ),
            )
            .child(
                div()
                    .id(("recent-key", index))
                    .test_support()
                    .flex_none()
                    .text_size(px(TEXT_SECONDARY))
                    .text_color(soft)
                    .child(self.shortcut),
            )
            .when(focused, |this| this.child(focus_line(Line::Inside(paper))))
    }
}

/// The icons the loaded set does not have, as strokes on a square of 16.
#[derive(Clone, Copy, Debug)]
pub enum Glyph {
    Bolt,
    Flag,
    Trash,
    /// Two ticked lines: the steps of a task.
    Steps,
    /// Two arrows, one each way: a task that repeats.
    Repeat,
}

impl Glyph {
    fn strokes(self) -> &'static [&'static [(f32, f32)]] {
        match self {
            Glyph::Bolt => &[&[
                (9., 1.5),
                (3.5, 9.),
                (8., 9.),
                (7., 14.5),
                (12.5, 7.),
                (8., 7.),
                (9., 1.5),
            ]],
            Glyph::Flag => &[&[
                (3.5, 14.5),
                (3.5, 2.),
                (12.5, 2.),
                (10.5, 5.5),
                (12.5, 9.),
                (3.5, 9.),
            ]],
            Glyph::Trash => &[
                &[(2.5, 4.), (13.5, 4.)],
                &[(6., 4.), (6., 2.), (10., 2.), (10., 4.)],
                &[(4., 4.), (4.8, 14.5), (11.2, 14.5), (12., 4.)],
            ],
            Glyph::Repeat => &[
                &[(2., 5.), (14., 5.)],
                &[(11., 2.), (14., 5.), (11., 8.)],
                &[(14., 11.), (2., 11.)],
                &[(5., 8.), (2., 11.), (5., 14.)],
            ],
            Glyph::Steps => &[
                &[(1.5, 4.), (3., 5.5), (6., 2.5)],
                &[(1.5, 11.), (3., 12.5), (6., 9.5)],
                &[(8.5, 4.5), (14.5, 4.5)],
                &[(8.5, 11.5), (14.5, 11.5)],
            ],
        }
    }

    pub fn draw(self, ink: Hsla) -> impl IntoElement {
        self.draw_sized(ink, ICON)
    }

    /// The strokes are laid on a square of `ICON`, and scaled to `side`.
    fn draw_sized(self, ink: Hsla, side: f32) -> impl IntoElement {
        let scale = side / ICON;
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                for stroke in self.strokes() {
                    let mut path = PathBuilder::stroke(px(1.4));
                    for (i, (x, y)) in stroke.iter().enumerate() {
                        let at = bounds.origin + point(px(*x * scale), px(*y * scale));
                        if i == 0 {
                            path.move_to(at);
                        } else {
                            path.line_to(at);
                        }
                    }
                    if let Ok(path) = path.build() {
                        window.paint_path(path, ink);
                    }
                }
            },
        )
        .flex_none()
        .size(px(side))
    }
}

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

/// The arrow of what opens and closes: to the right closed, down open, turning in between.
fn chevron(open: f32) -> Icon {
    let icon = if open >= 1. {
        Icon::new(IconName::ChevronDown)
    } else if open <= 0. {
        Icon::new(IconName::ChevronRight)
    } else {
        Icon::new(IconName::ChevronRight).rotate(radians(open * std::f32::consts::FRAC_PI_2))
    };
    icon.size(px(ICON_SMALL)).flex_none()
}

/// The heading of a part of a list that can be opened and closed, with how much is in it.
#[derive(IntoElement)]
pub struct Disclosure {
    id: ElementId,
    name: SharedString,
    label: SharedString,
    count: usize,
    open: bool,
    ruled_above: bool,
    ruled: bool,
    alarm: bool,
    /// How far open the part is.
    turned: f32,
    on_press: Option<OnPress>,
}

impl Disclosure {
    pub fn new(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        label: impl Into<SharedString>,
        count: usize,
        open: bool,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            label: label.into(),
            count,
            open,
            ruled_above: true,
            ruled: true,
            alarm: false,
            turned: if open { 1. } else { 0. },
            on_press: None,
        }
    }

    pub fn ruled_above(mut self, ruled_above: bool) -> Self {
        self.ruled_above = ruled_above;
        self
    }

    pub fn turned(mut self, turned: f32) -> Self {
        self.turned = turned;
        self
    }

    /// Without rules of its own, when its row holds something else besides.
    pub fn unruled(mut self) -> Self {
        self.ruled = false;
        self.ruled_above = false;
        self
    }

    /// Its title in the color of what is wrong.
    pub fn alarm(mut self) -> Self {
        self.alarm = true;
        self
    }

    pub fn on_press(mut self, on_press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(on_press));
        self
    }
}

impl RenderOnce for Disclosure {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let handle = focus_handle(&self.id, window, cx);
        let focused = focus_visible(&handle, window);
        let ink = color(p.ink);
        let hover = color(p.rule_faint);
        let on_press = self.on_press;
        let chevron = chevron(self.turned);

        let counted = format!("{}", self.id);
        Pressable::new(self.id)
            .accessibility_label(self.name)
            .aria_expanded(self.open)
            .track_focus(&handle)
            .when_some(on_press, |this, on_press| wire_press(this, on_press))
            .relative()
            .flex_none()
            .w_full()
            .h(px(FIELD_HEIGHT))
            .justify_start()
            .gap(px(CONTROL_GAP))
            .px(px(ROW_PAD))
            .when(self.ruled_above, |this| this.border_t_1())
            .when(self.ruled, |this| this.border_b_1())
            .border_color(color(p.rule))
            .cursor_pointer()
            .text_color(if self.alarm { color(p.error) } else { ink })
            .hover(|style| style.bg(hover))
            .child(chevron)
            .child(title(TEXT).child(self.label))
            .child(label_text(p).child(Ticker::new(counted, self.count, self.count.to_string())))
            .when(focused, |this| this.child(focus_line(Line::Inside(ink))))
    }
}

/// One option of a segmented control. Joined to its neighbours by a border of ink; the
/// chosen one is inverted.
#[derive(IntoElement)]
pub struct Segment {
    id: ElementId,
    /// What a screen reader says.
    name: SharedString,
    /// What is drawn.
    shown: SharedString,
    chosen: bool,
    first: bool,
    /// One of several that can be on at once, not one of which only one is.
    several: bool,
    /// The options of the group in order, with this one's place, when the arrow keys move
    /// the focus between them and only the chosen one is a tab stop.
    arrows: Option<(Rc<[ElementId]>, usize)>,
    on_press: Option<OnPress>,
}

impl Segment {
    pub fn new(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        shown: impl Into<SharedString>,
        chosen: bool,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            shown: shown.into(),
            chosen,
            first: false,
            several: false,
            arrows: None,
            on_press: None,
        }
    }

    pub fn first(mut self, first: bool) -> Self {
        self.first = first;
        self
    }

    pub fn several(mut self) -> Self {
        self.several = true;
        self
    }

    pub fn arrows(mut self, group: Rc<[ElementId]>, index: usize) -> Self {
        self.arrows = Some((group, index));
        self
    }

    pub fn on_press(mut self, on_press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(on_press));
        self
    }
}

impl RenderOnce for Segment {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let handle = focus_handle(&self.id, window, cx);
        let focused = focus_visible(&handle, window);
        let (ink, paper) = (color(p.ink), color(p.paper));
        let hover = color(p.rule_faint);
        let chosen = self.chosen;
        let on_press = self.on_press;
        // Moving with the arrows needs the handle of the neighbour.
        let neighbours: Option<(FocusHandle, FocusHandle)> =
            self.arrows.as_ref().map(|(group, index)| {
                let mut at = |i: usize| focus_handle(&group[i], window, cx);
                let count = group.len();
                (at((index + count - 1) % count), at((index + 1) % count))
            });
        let roving = neighbours.is_some();

        Pressable::new(self.id)
            .accessibility_label(self.name)
            .role(if self.several {
                Role::CheckBox
            } else {
                Role::RadioButton
            })
            .aria_toggled(if chosen {
                Toggled::True
            } else {
                Toggled::False
            })
            .track_focus(&handle)
            .tab_stop(!roving || chosen)
            .when_some(on_press, |this, on_press| wire_press(this, on_press))
            .when_some(neighbours, |this, (previous, next)| {
                this.on_key_down(move |event, window, cx| {
                    let target = match event.keystroke.key.as_str() {
                        "left" | "up" => &previous,
                        "right" | "down" => &next,
                        _ => return,
                    };
                    target.focus(window, cx);
                    cx.stop_propagation();
                })
            })
            .relative()
            .h(px(FIELD_HEIGHT))
            .flex_1()
            .min_w_0()
            .px(px(CONTROL_GAP))
            .cursor_pointer()
            .text_size(px(TEXT))
            .when(!self.first, |this| this.border_l_1().border_color(ink))
            .map(|this| {
                if chosen {
                    this.bg(ink)
                        .text_color(paper)
                        .font_weight(FontWeight::SEMIBOLD)
                } else {
                    this.text_color(ink)
                        .font_weight(FontWeight::MEDIUM)
                        .hover(|style| style.bg(hover))
                }
            })
            .child(div().min_w_0().child(self.shown))
            .when(focused, |this| {
                this.child(focus_line(Line::Inside(if chosen { paper } else { ink })))
            })
    }
}

/// The frame of a row of segments: a border of ink around them.
pub fn segmented(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::RadioGroup)
        .aria_label(name)
        .h_flex()
        .border_1()
        .border_color(color(theme::palette(cx).ink))
}

/// An item of the sidebar: icon and name, inverted when it is the current section.
#[derive(IntoElement)]
pub struct NavItem {
    id: ElementId,
    label: SharedString,
    icon: Icon,
    active: bool,
    collapsed: bool,
    /// How many pending tasks the list has, and what is said of it.
    count: Option<usize>,
    name: Option<SharedString>,
    focus: Option<FocusHandle>,
    on_press: Option<OnPress>,
    /// A drop now would go into it.
    target: bool,
    /// The key that does the same, at the right.
    hint: Option<SharedString>,
    /// An action, not a place of the tree.
    action: bool,
}

impl NavItem {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        icon: impl Into<Icon>,
        active: bool,
        collapsed: bool,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: icon.into(),
            active,
            collapsed,
            count: None,
            name: None,
            focus: None,
            on_press: None,
            target: false,
            hint: None,
            action: false,
        }
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// It does something instead of going somewhere: it is a button, not a place of the tree.
    pub fn action(mut self) -> Self {
        self.action = true;
        self
    }

    pub fn target(mut self, target: bool) -> Self {
        self.target = target;
        self
    }

    /// A handle of the caller's, to put the focus on it.
    pub fn focus(mut self, handle: FocusHandle) -> Self {
        self.focus = Some(handle);
        self
    }

    pub fn count(mut self, count: Option<usize>) -> Self {
        self.count = count;
        self
    }

    /// What is said of it when it is more than its label.
    pub fn named(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn on_press(mut self, on_press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(on_press));
        self
    }
}

impl RenderOnce for NavItem {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let counted = format!("{}", self.id);
        let p = theme::palette(cx);
        let handle = self
            .focus
            .unwrap_or_else(|| focus_handle(&self.id, window, cx));
        let focused = focus_visible(&handle, window);
        let (ink, paper) = (color(p.ink), color(p.paper));
        let hover = color(p.rule_faint);
        // As the destination of a drop it is inverted, and the one on screen, which already
        // is, takes a line inside.
        let active = self.active || self.target;
        let marked = self.active && self.target;
        let collapsed = self.collapsed;
        let on_press = self.on_press;
        let name = self.name.unwrap_or_else(|| self.label.clone());
        let tip = name.clone();
        // The quiet tone on ink, as in the rows.
        let quiet = if !active {
            p.ink_soft
        } else if theme::is_dark(cx) {
            p.rule
        } else {
            p.rule_faint
        };
        let count = self.count.filter(|_| !collapsed);
        let action = self.action;
        let hint = self.hint.filter(|_| !collapsed);

        Pressable::new(self.id)
            .accessibility_label(name)
            .when(!action, |this| {
                this.role(Role::TreeItem).aria_selected(self.active)
            })
            .track_focus(&handle)
            .when_some(on_press, |this, on_press| wire_press(this, on_press))
            .relative()
            .w_full()
            .h(px(NAV_ITEM_HEIGHT))
            .flex_none()
            .gap(px(ROW_PAD))
            .when(collapsed, |this| this.justify_center())
            .when(!collapsed, |this| this.px(px(ITEM_GAP)).justify_start())
            .cursor_pointer()
            .text_size(px(TEXT))
            .map(|this| {
                if active {
                    this.bg(ink)
                        .text_color(paper)
                        .font_weight(FontWeight::SEMIBOLD)
                } else {
                    this.text_color(ink)
                        .font_weight(FontWeight::MEDIUM)
                        .hover(|style| style.bg(hover))
                }
            })
            .child(self.icon.size(px(ICON)).flex_none())
            .when(!collapsed, |this| {
                // Room for what hangs under the line, which the box would cut.
                this.child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .line_height(relative(1.4))
                        .child(self.label),
                )
            })
            .when_some(count, |this, count| {
                this.child(
                    div()
                        .flex_1()
                        .h_flex()
                        .justify_end()
                        .text_size(px(TEXT_SECONDARY))
                        .text_color(color(quiet))
                        .child(Ticker::new(counted, count, count.to_string())),
                )
            })
            .when_some(hint, |this, hint| {
                this.child(
                    div()
                        .flex_1()
                        .h_flex()
                        .justify_end()
                        .text_size(px(TEXT_SECONDARY))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(color(quiet))
                        .child(hint),
                )
            })
            // Collapsed, the name appears next to the icon under the cursor.
            .when(collapsed, |this| {
                this.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            })
            .when(focused || marked, |this| {
                this.child(focus_line(Line::Inside(if active { paper } else { ink })))
            })
    }
}

/// An option of a menu, with its text and, at the right, what it amounts to. Inverted with
/// the keyboard focus on it.
#[derive(IntoElement)]
pub struct MenuItem {
    id: ElementId,
    label: SharedString,
    said: SharedString,
    hint: Option<SharedString>,
    icon: Option<Icon>,
    ruled: bool,
    /// Whether it is the chosen one, in a menu that has one; it leaves room for the mark.
    marked: Option<Option<String>>,
    /// Not a stop of Tab: the arrows move between the options.
    roving: bool,
    focus: FocusHandle,
    on_press: OnPress,
    inert: bool,
}

impl MenuItem {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        focus: FocusHandle,
        on_press: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        let label = label.into();
        Self {
            id: id.into(),
            said: label.clone(),
            label,
            hint: None,
            icon: None,
            ruled: false,
            marked: None,
            roving: false,
            focus,
            on_press: Rc::new(on_press),
            inert: false,
        }
    }

    /// In a menu of which one is chosen: a tick at the right of the chosen one. `said` is
    /// what a screen reader adds to it.
    pub fn marked(mut self, marked: bool, said: &str) -> Self {
        self.marked = Some(marked.then(|| said.to_string()));
        self
    }

    /// Only painted, in a menu that is leaving.
    pub fn inert(mut self, inert: bool) -> Self {
        self.inert = inert;
        self
    }

    /// Tab does not stop at it: it goes past the menu, which closes with the focus.
    pub fn roving(mut self) -> Self {
        self.roving = true;
        self
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        let hint = hint.into();
        self.said = format!("{}, {hint}", self.label).into();
        self.hint = Some(hint);
        self
    }

    pub fn icon(mut self, icon: impl Into<Icon>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// With a rule above it, apart from the ones before.
    pub fn ruled(mut self) -> Self {
        self.ruled = true;
        self
    }
}

impl RenderOnce for MenuItem {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let focused = !self.inert && focus_visible(&self.focus, window);
        let quiet = if !focused {
            p.ink_soft
        } else if theme::is_dark(cx) {
            p.rule
        } else {
            p.rule_faint
        };
        let ruled = self.ruled;
        let icon = self.icon.map(|icon| icon.size(px(ICON)).flex_none());
        // A long one is cut; the screen reader has it whole.
        let label = div()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .line_height(relative(1.4))
            .child(self.label);
        let hint = self.hint.map(|hint| {
            div()
                .flex_1()
                .h_flex()
                .justify_end()
                .text_size(px(TEXT_SECONDARY))
                .text_color(color(quiet))
                .child(hint)
        });
        // Without a hint, the room between the text and the mark.
        let spacer = (hint.is_none() && self.marked.is_some()).then(|| div().flex_1());
        let said = match self.marked.as_ref().and_then(Option::as_ref) {
            Some(marked) => format!("{}, {marked}", self.said).into(),
            None => self.said,
        };
        let mark = self.marked.map(|on| {
            let slot = div().flex_none().size(px(ICON_SMALL));
            if on.is_some() {
                slot.child(Icon::new(IconName::Check).size(px(ICON_SMALL)))
            } else {
                slot
            }
        });
        if self.inert {
            return menu_row(div().h_flex().items_center(), focused, ruled, p)
                .children(icon)
                .child(label)
                .children(spacer)
                .children(hint)
                .children(mark)
                .into_any_element();
        }
        let hover = color(p.rule_faint);
        Pressable::new(self.id)
            .accessibility_label(said)
            .role(Role::MenuItem)
            .track_focus(&self.focus)
            .tab_stop(!self.roving)
            .map(|this| wire_press(this, self.on_press))
            .cursor_pointer()
            .map(|this| menu_row(this, focused, ruled, p))
            .when(!focused, |this| this.hover(|style| style.bg(hover)))
            .children(icon)
            .child(label)
            .children(spacer)
            .children(hint)
            .children(mark)
            .into_any_element()
    }
}

/// How an option of a menu is painted, also in a menu that is leaving.
fn menu_row<E: Styled + FluentBuilder>(row: E, focused: bool, ruled: bool, p: Palette) -> E {
    row.w_full()
        .h(px(DAY_HEIGHT))
        .flex_none()
        .justify_start()
        .gap(px(CONTROL_GAP))
        .px(px(ITEM_GAP))
        .text_size(px(TEXT))
        .when(ruled, |this| this.border_t_1().border_color(color(p.rule)))
        .map(|this| {
            if focused {
                this.bg(color(p.ink)).text_color(color(p.paper))
            } else {
                this.text_color(color(p.ink))
            }
        })
}

/// A square button with only an icon. Its name is for screen readers.
#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    name: SharedString,
    icon: IconName,
    glyph: Option<Glyph>,
    focus: Option<FocusHandle>,
    /// Side of the square.
    size: f32,
    framed: bool,
    expanded: Option<bool>,
    on_press: Option<OnPress>,
}

impl IconButton {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, icon: IconName) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            icon,
            glyph: None,
            focus: None,
            size: ICON_BUTTON,
            framed: false,
            expanded: None,
            on_press: None,
        }
    }

    /// One of the design's own icons, in the place of the library's.
    pub fn glyph(mut self, glyph: Glyph) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// A handle that outlives the button, for one that moves in the tree and must not lose
    /// the focus when it does.
    pub fn focus(mut self, handle: FocusHandle) -> Self {
        self.focus = Some(handle);
        self
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    /// With a border of ink, for a button joined to a field.
    pub fn framed(mut self) -> Self {
        self.framed = true;
        self
    }

    /// For a button that opens and closes something.
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    pub fn on_press(mut self, on_press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(on_press));
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let handle = match self.focus {
            Some(handle) => handle,
            None => focus_handle(&self.id, window, cx),
        };
        let focused = focus_visible(&handle, window);
        let ink = color(p.ink);
        let (hover, pressed) = (color(p.rule_faint), color(p.rule));
        let on_press = self.on_press;
        let name = self.name.clone();
        let border = if self.framed { 1. } else { 0. };

        Pressable::new(self.id)
            .accessibility_label(self.name)
            .track_focus(&handle)
            .when_some(self.expanded, |this, expanded| this.aria_expanded(expanded))
            .when_some(on_press, |this, on_press| wire_press(this, on_press))
            .relative()
            .flex_none()
            .size(px(self.size))
            .when(self.framed, |this| {
                this.bg(color(p.sheet)).border_1().border_color(ink)
            })
            .cursor_pointer()
            .text_color(ink)
            .hover(|style| style.bg(hover))
            .active(|style| style.bg(pressed))
            .map(|this| match self.glyph {
                Some(glyph) => this.child(glyph.draw(ink)),
                None => this.child(Icon::new(self.icon).size(px(ICON))),
            })
            .tooltip(move |window, cx| Tooltip::new(name.clone()).build(window, cx))
            .when(focused, |this| {
                this.child(focus_line(Line::Outside(ink, border)))
            })
    }
}

/// How a chip is drawn: in a border of ink, inverted, or with nothing around its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChipLook {
    Framed,
    Filled,
    Plain,
}

/// A small action with its text: the shortcuts of the calendar, and the actions at the foot
/// of the detail of a task.
#[derive(IntoElement)]
pub struct Chip {
    id: ElementId,
    label: SharedString,
    look: ChipLook,
    glyph: Option<Glyph>,
    icon: Option<Icon>,
    focus: Option<FocusHandle>,
    expanded: Option<bool>,
    on_press: Option<OnPress>,
}

impl Chip {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            look: ChipLook::Framed,
            glyph: None,
            icon: None,
            focus: None,
            expanded: None,
            on_press: None,
        }
    }

    pub fn look(mut self, look: ChipLook) -> Self {
        self.look = look;
        self
    }

    pub fn glyph(mut self, glyph: Glyph) -> Self {
        self.glyph = Some(glyph);
        self
    }

    pub fn icon(mut self, icon: impl Into<Icon>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// For one that opens and closes something: an arrow after the text says so.
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    /// A handle of whoever needs to move the focus here.
    pub fn focus(mut self, handle: FocusHandle) -> Self {
        self.focus = Some(handle);
        self
    }

    pub fn on_press(mut self, on_press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(on_press));
        self
    }
}

impl RenderOnce for Chip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let handle = match self.focus {
            Some(handle) => handle,
            None => focus_handle(&self.id, window, cx),
        };
        let focused = focus_visible(&handle, window);
        let ink = color(p.ink);
        let (hover, pressed) = (color(p.rule_faint), color(p.rule));
        let on_press = self.on_press;
        let border = if self.look == ChipLook::Framed {
            1.
        } else {
            0.
        };

        Pressable::new(self.id)
            .accessibility_label(self.label.clone())
            .when_some(self.expanded, |this, expanded| this.aria_expanded(expanded))
            .track_focus(&handle)
            .when_some(on_press, |this, on_press| wire_press(this, on_press))
            .relative()
            .flex_none()
            .h(px(CHIP_HEIGHT))
            .px(px(CONTROL_GAP))
            .gap(px(CONTROL_GAP))
            .cursor_pointer()
            .text_size(px(TEXT_SECONDARY))
            .text_color(ink)
            .map(|this| match self.look {
                ChipLook::Framed => this.border_1().border_color(ink),
                ChipLook::Filled => this
                    .bg(ink)
                    .text_color(color(p.paper))
                    .font_weight(FontWeight::BOLD),
                ChipLook::Plain => this.text_size(px(TEXT)),
            })
            .when(self.look != ChipLook::Filled, |this| {
                this.hover(|style| style.bg(hover))
                    .active(|style| style.bg(pressed))
            })
            .when_some(self.icon, |this, icon| {
                this.child(icon.size(px(ICON_SMALL)))
            })
            .when_some(self.glyph, |this, glyph| this.child(glyph.draw(ink)))
            .child(self.label)
            .when(self.expanded.is_some(), |this| {
                this.child(Icon::new(IconName::ChevronDown).size(px(ICON_SMALL)))
            })
            .when(focused, |this| {
                this.child(focus_line(Line::Outside(ink, border)))
            })
    }
}

/// An option that is on or off, inverted while on. Joined to the one before it by a border.
#[derive(IntoElement)]
pub struct Toggle {
    id: ElementId,
    name: SharedString,
    glyph: Glyph,
    on: bool,
    on_press: Option<OnPress>,
}

impl Toggle {
    pub fn new(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        glyph: Glyph,
        on: bool,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            glyph,
            on,
            on_press: None,
        }
    }

    pub fn on_press(mut self, on_press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(on_press));
        self
    }
}

impl RenderOnce for Toggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let handle = focus_handle(&self.id, window, cx);
        let focused = focus_visible(&handle, window);
        let (ink, paper) = (color(p.ink), color(p.paper));
        let tint = if self.on { paper } else { ink };
        let hover = color(p.rule_faint);
        let on_press = self.on_press;

        Pressable::new(self.id)
            .accessibility_label(self.name.clone())
            .aria_toggled(if self.on {
                Toggled::True
            } else {
                Toggled::False
            })
            .track_focus(&handle)
            .when_some(on_press, |this, on_press| wire_press(this, on_press))
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(FIELD_HEIGHT))
            .gap(px(CONTROL_GAP))
            .border_1()
            .border_color(ink)
            .cursor_pointer()
            .text_size(px(TEXT))
            .text_color(tint)
            .map(|this| {
                if self.on {
                    this.bg(ink)
                } else {
                    this.hover(|style| style.bg(hover))
                }
            })
            .child(self.glyph.draw(tint))
            .child(self.name)
            .when(focused, |this| this.child(focus_line(Line::Inside(tint))))
    }
}

/// The box that says whether a task is completed, in its detail.
#[derive(IntoElement)]
pub struct CheckBox {
    id: ElementId,
    name: SharedString,
    checked: bool,
    small: bool,
    focus: Option<FocusHandle>,
    on_press: Option<OnPress>,
    /// What it is the box of, where its id does not say it.
    of: SharedString,
}

impl CheckBox {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, checked: bool) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            checked,
            small: false,
            focus: None,
            on_press: None,
            of: SharedString::default(),
        }
    }

    pub fn of(mut self, of: impl ToString) -> Self {
        self.of = of.to_string().into();
        self
    }

    /// The size of the one in a row, with the same room around it to be pressed.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// A handle of whoever needs to move the focus here.
    pub fn focus(mut self, handle: FocusHandle) -> Self {
        self.focus = Some(handle);
        self
    }

    pub fn on_press(mut self, on_press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(on_press));
        self
    }
}

impl RenderOnce for CheckBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let handle = match self.focus {
            Some(handle) => handle,
            None => focus_handle(&self.id, window, cx),
        };
        let focused = focus_visible(&handle, window);
        let ink = color(p.ink);
        let on_press = self.on_press;
        let border = if self.checked { 0. } else { 2. };
        let (side, target) = if self.small {
            (CHECK_ROW, CHECK_TARGET)
        } else {
            (CHECK_DETAIL, CHECK_DETAIL)
        };
        let key: SharedString = format!("{}{}", self.id, self.of).into();
        let ticking = ticking(key, self.checked, window, cx);
        let mark = check_square(side, self.checked, ticking, ink, ink, color(p.paper))
            .when(focused, |this| {
                this.child(focus_line(Line::Outside(ink, border)))
            });

        Pressable::new(self.id)
            .accessibility_label(self.name)
            .role(Role::CheckBox)
            .aria_toggled(if self.checked {
                Toggled::True
            } else {
                Toggled::False
            })
            .track_focus(&handle)
            .when_some(on_press, |this, on_press| wire_press(this, on_press))
            .flex_none()
            .size(px(target))
            .cursor_pointer()
            .child(mark)
    }
}

/// A day of the calendar. Today is filled with signal, as it is now; the chosen day is
/// inverted, and if it is today too it keeps the signal inside a frame of ink.
#[derive(IntoElement)]
pub struct DayCell {
    id: ElementId,
    /// What a screen reader says: the whole date and what the day is.
    name: SharedString,
    number: SharedString,
    today: bool,
    chosen: bool,
    other_month: bool,
    /// Only the day the keyboard is on has one, and is a tab stop.
    focus: Option<FocusHandle>,
    on_press: Option<OnPress>,
}

impl DayCell {
    pub fn new(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        number: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            number: number.into(),
            today: false,
            chosen: false,
            other_month: false,
            focus: None,
            on_press: None,
        }
    }

    pub fn today(mut self, today: bool) -> Self {
        self.today = today;
        self
    }

    pub fn chosen(mut self, chosen: bool) -> Self {
        self.chosen = chosen;
        self
    }

    pub fn other_month(mut self, other_month: bool) -> Self {
        self.other_month = other_month;
        self
    }

    pub fn focus(mut self, handle: Option<FocusHandle>) -> Self {
        self.focus = handle;
        self
    }

    pub fn on_press(mut self, on_press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(on_press));
        self
    }
}

impl RenderOnce for DayCell {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let focused = self
            .focus
            .as_ref()
            .is_some_and(|handle| focus_visible(handle, window));
        let (ink, paper) = (color(p.ink), color(p.paper));
        let hover = color(p.rule_faint);
        let on_press = self.on_press;
        let (today, chosen) = (self.today, self.chosen);
        // The focus line must be seen on whatever is under it.
        let line = if chosen {
            paper
        } else if today {
            color(p.on_signal)
        } else {
            ink
        };

        Pressable::new(self.id)
            .accessibility_label(self.name)
            .role(Role::GridCell)
            .aria_selected(chosen)
            .tab_stop(self.focus.is_some())
            .when_some(self.focus, |this, handle| this.track_focus(&handle))
            .when_some(on_press, |this, on_press| wire_press(this, on_press))
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(DAY_HEIGHT))
            .cursor_pointer()
            .text_size(px(TEXT))
            .when(today || chosen, |this| this.font_weight(FontWeight::BOLD))
            .map(|this| match (today, chosen) {
                (true, true) => this
                    .bg(color(p.signal))
                    .text_color(color(p.on_signal))
                    .border_4()
                    .border_color(ink),
                (true, false) => this.bg(color(p.signal)).text_color(color(p.on_signal)),
                (false, true) => this.bg(ink).text_color(paper),
                (false, false) => this
                    .text_color(if self.other_month {
                        color(p.ink_soft)
                    } else {
                        ink
                    })
                    .hover(|style| style.bg(hover)),
            })
            .child(self.number)
            .when(focused, |this| this.child(focus_line(Line::Inside(line))))
    }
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
