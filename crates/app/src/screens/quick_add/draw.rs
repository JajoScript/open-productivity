// SPDX-License-Identifier: GPL-3.0-or-later

//! Drawing the box to write a task in one line.

use gpui_kit::base::{Button as Pressable, FocusTrapElement as _};
use gpui_kit::component::{
    Icon, IconName, StyledExt as _,
    input::{Escape, IndentInline, Input, MoveDown, MoveUp},
    live_region::LiveRegion,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Focusable as _, FontWeight, KeyDownEvent, MouseDownEvent, Role,
    SharedString, TestSupportExt as _, Window, div, px, relative,
};

use super::{CLOCK_ICON, GroupList, REPEAT_ICON};
use crate::app::view::AppView;
use crate::components::controls::button::{Action, Kind};
use crate::components::controls::framed_field_focus;
use crate::components::controls::icon_button::IconButton;
use crate::components::controls::{Line, focus_line, focus_visible, wire_press};
use crate::components::parts::{breakable_name, label_text};
use crate::design::scale::*;
use crate::design::theme::{self, color};
use crate::design::transitions;
use crate::screens::notices::notice_box;
use crate::screens::tasks::list::paste_in_one_line;
use crate::screens::tasks::task_panel::{GROUP_ICON, INBOX_ICON, SUBGROUP_ICON};
use crate::state::TaskList;
use crate::state::cause::Cause;
use crate::text::{self, Datum};

impl AppView {
    pub(crate) fn quick_box(
        &mut self,
        window_size: (f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let arrived = self.motions.quick.appear(self.quick.open, window, cx);
        if !self.quick.open {
            return None;
        }
        let l = self.session.language();
        let p = theme::palette(cx);
        let (ink, rule, sheet) = (color(p.ink), color(p.rule), color(p.sheet));
        let today = self.today();
        let read = self.quick_task(cx);
        let line = self.quick.input.read(cx).value();
        let list = self.quick_list(cx);
        let titled = !read.title.trim().is_empty();
        let empty = line.trim().is_empty();
        let writing = self.quick.input.focus_handle(cx).is_focused(window);

        // How much room there is: the box takes what it needs and scrolls the rest.
        let room = (window_size.1 - crate::screens::layout::TITLE_BAR).max(0.);
        let top = (room * 0.1).clamp(MENU_MARGIN, QUICK_TOP);
        let width = QUICK_WIDTH.min((window_size.0 - 2. * MARGIN_NARROW).max(0.));

        let app = cx.weak_entity();
        let press = |datum: Datum| {
            let app = app.clone();
            move |window: &mut Window, cx: &mut App| {
                app.update(cx, |this, cx| this.remove_datum(datum, window, cx))
                    .ok();
            }
        };

        // What the line says, as the parts that can be taken off, and what is by default.
        let mut parts: Vec<AnyElement> = Vec::new();
        let first_day = self.session.first_weekday();
        let part =
            |datum: Datum, id: &'static str, icon: Icon, label: String, cx: &mut Context<Self>| {
                let handle = self.quick.handle(datum).clone();
                let focused = focus_visible(&handle, window);
                if focused {
                    // The parts are the last of the body: under a long title they may be
                    // out of sight.
                    self.quick.body_scroll.scroll_to_bottom();
                }
                let named = text::quick_remove(l, datum, &label);
                let keys = {
                    let app = app.clone();
                    cx.listener(move |_, event: &KeyDownEvent, window, cx| {
                        if matches!(event.keystroke.key.as_str(), "delete" | "backspace") {
                            cx.stop_propagation();
                            let app = app.clone();
                            window.defer(cx, move |window, cx| {
                                app.update(cx, |this, cx| this.remove_datum(datum, window, cx))
                                    .ok();
                            });
                        }
                    })
                };
                wire_press(
                    Pressable::new(id)
                        .accessibility_label(named)
                        .track_focus(&handle),
                    std::rc::Rc::new(press(datum)),
                )
                .on_key_down(keys)
                .relative()
                .flex_none()
                .h(px(CHIP_HEIGHT))
                .px(px(CONTROL_GAP))
                .gap(px(INLINE_GAP))
                .border_1()
                .border_color(ink)
                .cursor_pointer()
                .text_size(px(TEXT_SECONDARY))
                .text_color(ink)
                .hover(|style| style.bg(color(p.rule_faint)))
                .child(icon.size(px(ICON_SMALL)).flex_none())
                .child(label)
                .child(Icon::new(IconName::Close).size(px(ICON_SMALL)).flex_none())
                .when(focused, |this| {
                    this.child(focus_line(Line::Outside(ink, 1.)))
                })
                .into_any_element()
            };
        let by_default = |id: &'static str, icon: Icon, label: String| {
            div()
                .id(id)
                .test_support()
                .aria_label(SharedString::from(label.clone()))
                .h_flex()
                .flex_none()
                .items_center()
                .h(px(CHIP_HEIGHT))
                .px(px(CONTROL_GAP))
                .gap(px(INLINE_GAP))
                .border_1()
                .border_color(rule)
                .text_size(px(TEXT_SECONDARY))
                .text_color(color(p.ink_soft))
                .child(icon.size(px(ICON_SMALL)).flex_none())
                .child(label)
                .into_any_element()
        };
        if let Some(found) = &read.recurrence {
            let label = text::repeat_summary(l, &found.value, first_day);
            let icon = Icon::default().data(REPEAT_ICON);
            parts.push(part(Datum::Repeat, "quick-repeat", icon, label, cx));
        }
        match (&read.date, &read.time, &read.recurrence) {
            (Some(found), _, _) => {
                let label = text::quick_date(l, found.value, today);
                parts.push(part(
                    Datum::Date,
                    "quick-date",
                    Icon::new(IconName::Calendar),
                    label,
                    cx,
                ));
            }
            (None, Some(_), None) => parts.push(by_default(
                "quick-today",
                Icon::new(IconName::Calendar),
                text::quick_date(l, today, today),
            )),
            _ => {}
        }
        if let Some(found) = &read.time {
            let label = text::time_of_day(l, found.value);
            let icon = Icon::default().data(CLOCK_ICON);
            parts.push(part(Datum::Time, "quick-time", icon, label, cx));
        }
        match &read.group {
            Some(found) => {
                let nested = self
                    .session
                    .group(found.value)
                    .is_some_and(|group| group.parent.is_some());
                let icon = Icon::default().data(if nested { SUBGROUP_ICON } else { GROUP_ICON });
                let label = self.group_path(found.value);
                parts.push(part(Datum::Group, "quick-group", icon, label, cx));
            }
            None => parts.push(by_default(
                "quick-inbox",
                Icon::default().data(INBOX_ICON),
                text::list_title(l, TaskList::Inbox).to_string(),
            )),
        }
        let starts = (read.recurrence.is_some() && read.date.is_none())
            .then(|| read.due(today))
            .flatten()
            .map(|due| text::quick_starts(l, due.date));

        // The line.
        let field = div()
            .id("quick-field")
            .test_support()
            .relative()
            .h_flex()
            .items_center()
            .h(px(FIELD_HEIGHT))
            .px(px(ROW_PAD))
            .border_2()
            .border_color(ink)
            .bg(sheet)
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.quick.input)
                        .id("quick-line")
                        .aria_label(text::quick_field_label(l))
                        .appearance(false)
                        .on_paste(paste_in_one_line(self.quick.input.clone())),
                ),
            )
            .when(writing, |this| this.child(framed_field_focus(ink)));

        // Under it: what was understood, the list of groups or the help.
        let below = match &list {
            Some(list) => self.group_list(list, window, cx),
            None if empty => label_text(p)
                .id("quick-help")
                .test_support()
                .aria_label(text::quick_help(l))
                .child(text::quick_help(l))
                .into_any_element(),
            None => {
                let heading: AnyElement = if titled {
                    div()
                        .id("quick-title")
                        .test_support()
                        .aria_label(SharedString::from(read.title.clone()))
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(TEXT_SECTION))
                        .child(breakable_name(&read.title))
                        .into_any_element()
                } else {
                    div()
                        .id("quick-title-missing")
                        .test_support()
                        .aria_label(text::quick_title_missing(l))
                        .text_color(color(p.error))
                        .text_size(px(TEXT))
                        .child(text::quick_title_missing(l))
                        .into_any_element()
                };
                div()
                    .id("quick-preview")
                    .test_support()
                    .v_flex()
                    .gap(px(CONTROL_GAP))
                    .child(label_text(p).child(text::quick_preview(l)))
                    .child(heading)
                    .child(
                        div()
                            .h_flex()
                            .flex_wrap()
                            .gap(px(CONTROL_GAP))
                            .children(parts),
                    )
                    .children(starts.map(|starts| {
                        div()
                            .id("quick-starts")
                            .test_support()
                            .aria_label(SharedString::from(starts.clone()))
                            .h_flex()
                            .items_center()
                            .gap(px(INLINE_GAP))
                            .text_size(px(TEXT_SECONDARY))
                            .text_color(color(p.ink_soft))
                            .child(Icon::new(IconName::Calendar).size(px(ICON_SMALL)))
                            .child(starts)
                    }))
                    .into_any_element()
            }
        };

        let created = self.quick.created.as_ref().map(|(count, cause)| {
            let said: SharedString = text::cause(l, cause).into();
            div()
                .id(("quick-created", *count as usize))
                .test_support()
                .role(Role::Alert)
                .aria_label(said.clone())
                .h_flex()
                .items_start()
                .gap(px(CONTROL_GAP))
                .child(Icon::new(IconName::Check).size(px(ICON)).flex_none())
                .child(div().flex_1().min_w_0().child(said))
        });
        // Why it could not be saved is told where the person is looking.
        let failed = self
            .session
            .notices()
            .iter()
            .find(|notice| matches!(notice.cause, Cause::TaskNotSaved(_)))
            .map(|notice| {
                notice_box(notice, l, p)
                    .id("quick-error")
                    .test_support()
                    .aria_label(SharedString::from(notice.text(l)))
            });

        let app = cx.weak_entity();
        let close = {
            let app = app.clone();
            move |window: &mut Window, cx: &mut App| {
                app.update(cx, |this, cx| this.close_quick(window, cx)).ok();
            }
        };
        let header = div()
            .h_flex()
            .flex_none()
            .items_center()
            .h(px(HEADER_HEIGHT))
            .pl(px(PANEL_PAD))
            .pr(px(CONTROL_GAP))
            .border_b_1()
            .border_color(rule)
            .child(
                crate::components::parts::title(TEXT)
                    .id("quick-heading")
                    .test_support()
                    .role(Role::Heading)
                    .flex_1()
                    .child(text::new_task(l)),
            )
            .child(
                IconButton::new("quick-close", text::quick_close(l), IconName::Close)
                    .on_press(close),
            );

        let body = div()
            .id("quick-body")
            .test_support()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.quick.body_scroll)
            .child(
                div()
                    .v_flex()
                    .gap(px(ITEM_GAP))
                    .p(px(PANEL_PAD))
                    .children(created)
                    .children(failed)
                    .child(
                        div()
                            .v_flex()
                            .gap(px(LABEL_GAP))
                            .child(label_text(p).child(text::quick_field_label(l)))
                            .child(field),
                    )
                    .child(below),
            );

        let create = {
            let app = app.clone();
            Action::new("quick-create", Kind::Primary, text::quick_create(l))
                .hint(text::quick_create_key(l))
                .width(px(ACTION_WIDTH_SHORT))
                .disabled(!titled)
                .on_press(move |window, cx| {
                    app.update(cx, |this, cx| this.create_quick(false, window, cx))
                        .ok();
                })
        };
        let footer = div()
            .h_flex()
            .flex_none()
            .items_center()
            .gap(px(ITEM_GAP))
            .px(px(PANEL_PAD))
            .py(px(ITEM_GAP))
            .border_t_1()
            .border_color(rule)
            .child(
                label_text(p)
                    .id("quick-hint")
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .child(text::quick_hint(l)),
            )
            .child(create);

        let held = cx.listener(|this, event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "enter" {
                this.quick.held = event.is_held;
            }
            if event.keystroke.key == "escape" {
                cx.stop_propagation();
                this.quick_escape(window, cx);
            }
        });
        let dialog = div()
            .id("quick-add")
            .test_support()
            .role(Role::Dialog)
            .aria_label(text::new_task(l))
            .focus_trap("quick-add", &self.quick.trap)
            .w(px(width))
            .max_h(px((room - top - MARGIN_NARROW).max(0.)))
            .v_flex()
            .bg(sheet)
            .border_1()
            .border_color(ink)
            .text_color(ink)
            .text_size(px(TEXT))
            .occlude()
            .capture_key_down(held)
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                cx.stop_propagation();
                this.quick_escape(window, cx);
            }))
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                if this.quick_list(cx).is_some() {
                    cx.stop_propagation();
                    this.walk_groups(-1, cx);
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                if this.quick_list(cx).is_some() {
                    cx.stop_propagation();
                    this.walk_groups(1, cx);
                }
            }))
            .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                if this.quick_list(cx).is_some() {
                    cx.stop_propagation();
                    this.choose_group(this.quick.chosen, window, cx);
                }
            }))
            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, window, cx| {
                this.close_quick(window, cx);
            }))
            .child(header)
            .child(body)
            .child(footer);
        let dialog = transitions::arrive(dialog, arrived, 0., -transitions::SHIFT_PANEL);

        let said = list
            .as_ref()
            .and_then(|list| list.choices.get(self.quick.chosen))
            .map(|choice| choice.said(l));
        Some(
            div()
                .id("quick-backdrop")
                .test_support()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .v_flex()
                .items_center()
                .pt(px(top))
                // It dims what is behind in both themes: the dark ink of the light one.
                .bg(color(theme::LIGHT.ink).opacity(0.5 * arrived))
                .occlude()
                .child(dialog)
                .children(said.map(|said| {
                    LiveRegion::new("quick-status", said)
                        .absolute()
                        .size_0()
                        .overflow_hidden()
                }))
                .into_any_element(),
        )
    }

    /// The groups the `#` can be for, with the one that Enter or Tab would write highlighted.
    fn group_list(
        &mut self,
        list: &GroupList,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let l = self.session.language();
        let p = theme::palette(cx);
        let (ink, paper) = (color(p.ink), color(p.paper));
        let chosen = self.quick.chosen.min(list.choices.len().saturating_sub(1));
        let options = list.choices.iter().enumerate().map(|(at, choice)| {
            let on = at == chosen;
            let app = cx.weak_entity();
            let icon = if choice.parent.is_some() {
                SUBGROUP_ICON
            } else {
                GROUP_ICON
            };
            Pressable::new(("quick-group-option", at))
                .accessibility_label(SharedString::from(choice.said(l)))
                .role(Role::ListBoxOption)
                .aria_selected(on)
                .tab_stop(false)
                .on_click(move |_, window, cx| {
                    app.update(cx, |this, cx| this.choose_group(at, window, cx))
                        .ok();
                })
                .w_full()
                .h(px(DAY_HEIGHT))
                .flex_none()
                .justify_start()
                .gap(px(CONTROL_GAP))
                .px(px(ITEM_GAP))
                .cursor_pointer()
                .text_color(if on { paper } else { ink })
                .when(on, |this| this.bg(ink).font_weight(FontWeight::BOLD))
                .child(Icon::default().data(icon).size(px(ICON)).flex_none())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_left()
                        .line_height(relative(1.4))
                        .child(choice.name.clone()),
                )
                .children(choice.parent.as_ref().map(|parent| {
                    div()
                        .flex_none()
                        .text_size(px(TEXT_SECONDARY))
                        .font_weight(FontWeight::NORMAL)
                        .child(text::quick_in_group(l, parent))
                }))
        });
        div()
            .id("quick-groups-box")
            .test_support()
            .w(px(PICKER_WIDTH))
            .max_w_full()
            .v_flex()
            .bg(color(p.sheet))
            .border_1()
            .border_color(ink)
            .child(
                div()
                    .id("quick-groups")
                    .test_support()
                    .role(Role::ListBox)
                    .aria_label(text::quick_groups(l))
                    .v_flex()
                    .max_h(px(PICKER_LIST_HEIGHT))
                    .overflow_y_scroll()
                    .track_scroll(&self.quick.list_scroll)
                    .children(options),
            )
            .child(
                div()
                    .flex_none()
                    .px(px(ITEM_GAP))
                    .py(px(INLINE_GAP))
                    .border_t_1()
                    .border_color(color(p.rule))
                    .text_size(px(TEXT_SECONDARY))
                    .text_color(color(p.ink_soft))
                    .child(text::quick_group_hint(l)),
            )
            .into_any_element()
    }
}
