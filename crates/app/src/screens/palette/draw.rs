// SPDX-License-Identifier: GPL-3.0-or-later

//! Drawing the palette of commands.

use gpui_kit::base::{Button as Pressable, FocusTrapElement as _};
use gpui_kit::component::{
    Icon, IconName, StyledExt as _,
    input::{Escape, Input, MoveDown, MoveUp},
    live_region::LiveRegion,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Focusable as _, FontWeight, HighlightStyle, KeyDownEvent,
    MouseDownEvent, Role, SharedString, StyledText, TestSupportExt as _, UnderlineStyle, Window,
    div, px,
};

use super::{Found, shortcut_label};
use crate::app::view::AppView;
use crate::app::view::actions::OpenCommands;
use crate::app::view::commands::{Category, Command, PROMPT_ICON};
use crate::components::controls::framed_field_focus;
use crate::components::controls::icon_button::IconButton;
use crate::components::parts::label_text;
use crate::design::scale::*;
use crate::design::theme::{self, Palette, color};
use crate::design::transitions;
use crate::screens::tasks::list::paste_in_one_line;
use crate::text;

fn heading(group: Category, l: open_productivity_core::Language) -> &'static str {
    match group {
        Category::Tasks => text::commands_group_tasks(l),
        Category::GoTo => text::commands_group_go(l),
        Category::View => text::commands_group_view(l),
        Category::App => text::commands_group_app(l),
    }
}

impl AppView {
    /// What the keymap has for `action` now, as it is written in the box.
    fn shortcut_of(action: &dyn gpui_kit::Action, window: &Window) -> Option<String> {
        window
            .bindings_for_action(action)
            .last()
            .and_then(shortcut_label)
    }

    pub(crate) fn palette_box(
        &mut self,
        window_size: (f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let arrived = self.motions.palette.appear(self.palette.open, window, cx);
        if !self.palette.open {
            return None;
        }
        let l = self.session.language();
        let p = theme::palette(cx);
        let (ink, rule, sheet) = (color(p.ink), color(p.rule), color(p.sheet));
        let writing = self.palette.input.focus_handle(cx).is_focused(window);
        let typed = self.palette.input.read(cx).value();

        let commands = self.commands();
        let found = self.palette_found(&commands, cx);
        let chosen = self.palette.chosen.min(found.len().saturating_sub(1));

        // How much room there is: the box takes what it needs and scrolls the rest.
        let room = (window_size.1 - crate::screens::layout::TITLE_BAR).max(0.);
        let top = (room * 0.1).clamp(MENU_MARGIN, QUICK_TOP);
        let width = QUICK_WIDTH.min((window_size.0 - 2. * MARGIN_NARROW).max(0.));

        // The list: a heading where the group changes, then the options.
        let mut rows: Vec<AnyElement> = Vec::new();
        let mut chosen_child = 0;
        let mut group = None;
        for (place, item) in found.iter().enumerate() {
            let command = &commands[item.at];
            if group != Some(command.group) {
                group = Some(command.group);
                rows.push(
                    label_text(p)
                        .flex_none()
                        .px(px(ITEM_GAP))
                        .pt(px(CONTROL_GAP))
                        .pb(px(INLINE_GAP))
                        .child(heading(command.group, l))
                        .into_any_element(),
                );
            }
            if place == chosen {
                chosen_child = rows.len();
            }
            rows.push(self.command_option(place, chosen, command, item, p, window, cx));
        }
        if std::mem::take(&mut self.palette.scroll_to_chosen) && !found.is_empty() {
            self.palette.scroll.scroll_to_item(chosen_child);
        }

        let list: AnyElement = if found.is_empty() {
            div()
                .id("palette-empty")
                .test_support()
                .aria_label(text::commands_none(l))
                .px(px(PANEL_PAD))
                .py(px(ITEM_GAP))
                .text_color(color(p.ink_soft))
                .child(text::commands_none(l))
                .into_any_element()
        } else {
            div()
                .id("palette-list")
                .test_support()
                .role(Role::ListBox)
                .aria_label(text::commands_list(l))
                .v_flex()
                .pb(px(CONTROL_GAP))
                .children(rows)
                .into_any_element()
        };

        let field = div()
            .id("palette-field")
            .test_support()
            .relative()
            .h_flex()
            .items_center()
            .gap(px(CONTROL_GAP))
            .h(px(FIELD_HEIGHT))
            .px(px(ROW_PAD))
            .border_2()
            .border_color(ink)
            .bg(sheet)
            .child(Icon::default().data(PROMPT_ICON).size(px(ICON)).flex_none())
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.palette.input)
                        .id("palette-line")
                        .aria_label(text::commands_placeholder(l))
                        .appearance(false)
                        .on_paste(paste_in_one_line(self.palette.input.clone())),
                ),
            )
            .when(writing, |this| this.child(framed_field_focus(ink)));

        let app = cx.weak_entity();
        let close = move |window: &mut Window, cx: &mut App| {
            app.update(cx, |this, cx| this.close_palette(window, cx))
                .ok();
        };
        let opening_keys = Self::shortcut_of(&OpenCommands, window);
        let header = div()
            .h_flex()
            .flex_none()
            .items_center()
            .gap(px(CONTROL_GAP))
            .h(px(HEADER_HEIGHT))
            .pl(px(PANEL_PAD))
            .pr(px(CONTROL_GAP))
            .border_b_1()
            .border_color(rule)
            .child(
                crate::components::parts::title(TEXT)
                    .id("palette-heading")
                    .test_support()
                    .role(Role::Heading)
                    .flex_1()
                    .child(text::commands(l)),
            )
            .children(opening_keys.map(|keys| {
                label_text(p)
                    .id("palette-keys")
                    .test_support()
                    .aria_label(SharedString::from(keys.clone()))
                    .flex_none()
                    .child(keys)
            }))
            .child(
                IconButton::new("palette-close", text::commands_close(l), IconName::Close)
                    .on_press(close),
            );

        let body = div()
            .v_flex()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .flex_none()
                    .px(px(PANEL_PAD))
                    .pt(px(PANEL_PAD))
                    .pb(px(CONTROL_GAP))
                    .child(field),
            )
            .child(
                div()
                    .id("palette-body")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.palette.scroll)
                    .px(px(CONTROL_GAP))
                    .child(list),
            );
        let footer = div()
            .flex_none()
            .px(px(PANEL_PAD))
            .py(px(ITEM_GAP))
            .border_t_1()
            .border_color(rule)
            .child(
                label_text(p)
                    .id("palette-hint")
                    .test_support()
                    .child(text::commands_hint(l)),
            );

        let held = cx.listener(|this, event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "enter" {
                this.palette.held = event.is_held;
            }
            if event.keystroke.key == "escape" {
                cx.stop_propagation();
                this.palette_escape(window, cx);
            }
        });
        let dialog = div()
            .id("palette")
            .test_support()
            .role(Role::Dialog)
            .aria_label(text::commands(l))
            .focus_trap("palette", &self.palette.trap)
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
                this.palette_escape(window, cx);
            }))
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                cx.stop_propagation();
                this.walk_commands(-1, cx);
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                cx.stop_propagation();
                this.walk_commands(1, cx);
            }))
            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, window, cx| {
                this.close_palette(window, cx);
            }))
            .child(header)
            .child(body)
            .child(footer);
        let dialog = transitions::arrive(dialog, arrived, 0., -transitions::SHIFT_PANEL);

        // Said, not shown: how many are left when the list was filtered, and the one chosen.
        let said = match found.get(chosen) {
            None => text::commands_none(l).to_string(),
            Some(item) => {
                let command = &commands[item.at];
                let keys = command
                    .shortcut
                    .as_deref()
                    .and_then(|action| Self::shortcut_of(action, window));
                let one = text::command_said(&command.name, keys.as_deref());
                if typed.trim().is_empty() {
                    one
                } else {
                    format!("{}. {one}", text::commands_found(l, found.len()))
                }
            }
        };
        self.palette.said = said.clone().into();
        Some(
            div()
                .id("palette-backdrop")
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
                .child(
                    LiveRegion::new("palette-status", said)
                        .absolute()
                        .size_0()
                        .overflow_hidden(),
                )
                .into_any_element(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn command_option(
        &self,
        place: usize,
        chosen: usize,
        command: &Command,
        item: &Found,
        p: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let on = place == chosen;
        let (ink, paper) = (color(p.ink), color(p.paper));
        let keys = command
            .shortcut
            .as_deref()
            .and_then(|action| Self::shortcut_of(action, window));
        let marks = StyledText::new(command.name.clone()).with_highlights(
            item.marks
                .iter()
                .map(|span| {
                    (
                        span.clone(),
                        HighlightStyle {
                            font_weight: Some(FontWeight::BOLD),
                            underline: Some(UnderlineStyle {
                                thickness: px(1.),
                                color: None,
                                wavy: false,
                            }),
                            ..Default::default()
                        },
                    )
                })
                .collect::<Vec<_>>(),
        );
        let app = cx.weak_entity();
        Pressable::new(("palette-option", place))
            .accessibility_label(SharedString::from(text::command_said(
                &command.name,
                keys.as_deref(),
            )))
            .role(Role::ListBoxOption)
            .aria_selected(on)
            .tab_stop(false)
            .on_click(move |_, window, cx| {
                app.update(cx, |this, cx| this.run_command_at(place, window, cx))
                    .ok();
            })
            .w_full()
            .h(px(NAV_ITEM_HEIGHT))
            .flex_none()
            .justify_start()
            .gap(px(CONTROL_GAP))
            .px(px(ITEM_GAP))
            .cursor_pointer()
            .text_color(if on { paper } else { ink })
            .when(on, |this| this.bg(ink).font_weight(FontWeight::BOLD))
            .when(!on, |this| {
                this.hover(|style| style.bg(color(p.rule_faint)))
            })
            .child(command.icon.clone().size(px(ICON)).flex_none())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_left()
                    .child(marks),
            )
            .children(keys.map(|keys| {
                div()
                    .flex_none()
                    .text_size(px(TEXT_SECONDARY))
                    .font_weight(FontWeight::NORMAL)
                    .child(keys)
            }))
            .into_any_element()
    }
}
