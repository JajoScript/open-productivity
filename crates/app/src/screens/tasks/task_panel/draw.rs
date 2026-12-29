// SPDX-License-Identifier: GPL-3.0-or-later

//! Drawing the panel of lists and groups.

use std::rc::Rc;

use gpui_kit::base::POPUP_PRIORITY;
use gpui_kit::component::{
    Icon, IconName, StyledExt as _,
    input::{Escape, Input},
    scroll::{Scrollbar, ScrollbarAxis},
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Div, Focusable as _, FontWeight, MouseDownEvent, Role, SharedString,
    TestSupportExt as _, Window, anchored, canvas, deferred, div, point, px, relative,
};

use open_productivity_core::{Group, GroupId};

use super::{
    GROUP_ICON, INBOX_ICON, LINES_ICON, Nesting, RENAME_ICON, SCHEDULED_ICON, SUBGROUP_ICON,
    TODAY_ICON, TRASH_ICON, Target, group_chevron_id, group_more_id, group_row_id,
};
use crate::app::view::AppView;
use crate::components::controls::chip::{Chip, ChipLook};
use crate::components::controls::icon_button::IconButton;
use crate::components::controls::menu::MenuItem;
use crate::components::controls::nav::NavItem;
use crate::components::controls::{OnPress, framed_field_focus};
use crate::components::parts::{follow, label_text};
use crate::design::fonts;
use crate::design::scale::*;
use crate::design::theme::{self, color};
use crate::design::transitions;
use crate::screens::tasks::controls::group_row::{GroupRow, OnKey, leaving_subgroup};
use crate::screens::tasks::drag::{DragSource, Dragged, Mark};
use crate::screens::tasks::list::pending_in;
use crate::screens::tasks::motions::FoldKey;
use crate::state::{Section, TaskList};
use crate::text;

fn list_item(list: TaskList) -> (&'static str, &'static [u8]) {
    match list {
        TaskList::Today => ("nav-today", TODAY_ICON),
        TaskList::Inbox => ("nav-inbox", INBOX_ICON),
        TaskList::Scheduled => ("nav-scheduled", SCHEDULED_ICON),
        TaskList::All => ("nav-all", LINES_ICON),
        TaskList::Group(_) => unreachable!("not one of the fixed lists"),
    }
}

impl AppView {
    /// The button in the header of a list, where the panel is not beside it.
    pub(crate) fn lists_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let l = self.session.language();
        let app = cx.weak_entity();
        div()
            .flex_none()
            .child(
                Chip::new("lists", text::lists_button(l))
                    .icon(Icon::default().data(LINES_ICON))
                    .expanded(self.panel.overlay)
                    .focus(self.panel.button.clone())
                    .on_press(move |window, cx| {
                        app.update(cx, |this, cx| this.open_panel(window, cx)).ok();
                    }),
            )
            .into_any_element()
    }

    /// `over` the list, instead of beside it.
    pub(crate) fn task_panel(
        &mut self,
        over: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let l = self.session.language();
        let p = theme::palette(cx);
        let today = self.today();
        let unknown = self.session.tasks_unknown();
        let rule = color(p.rule);

        let close = over.then(|| {
            let app = cx.weak_entity();
            IconButton::new("panel-close", text::close_lists(l), IconName::Close).on_press(
                move |_, cx| {
                    app.update(cx, |this, cx| this.close_panel(cx)).ok();
                },
            )
        });
        let header = div()
            .flex_none()
            .h(px(HEADER_HEIGHT))
            .h_flex()
            .items_center()
            .justify_between()
            .pl(px(ITEM_GAP))
            .pr(px(INLINE_GAP))
            .border_b_1()
            .border_color(rule)
            .child(
                div()
                    .id("panel-title")
                    .test_support()
                    .role(Role::Heading)
                    .aria_label(text::nav_tasks(l))
                    .font_family(fonts::DISPLAY)
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_size(px(TEXT))
                    .child(text::nav_tasks(l)),
            )
            .children(close);

        let into = self.drop_into();
        let lists = TaskList::ALL
            .into_iter()
            .zip(self.panel.lists.clone())
            .map(|(list, focus)| {
                let (id, icon) = list_item(list);
                let pending = (!unknown)
                    .then(|| pending_in(self.session.tasks(), self.session.groups(), list, today));
                let app = cx.weak_entity();
                let item = NavItem::new(
                    id,
                    text::list_title(l, list),
                    Icon::default().data(icon),
                    self.session.section == Section::Tasks(list),
                    false,
                )
                .named(text::list_name(l, list, pending))
                .count(pending)
                .focus(focus)
                .target(list == TaskList::Inbox && into == Some(None))
                .on_press(move |_, cx| {
                    app.update(cx, |this, cx| this.choose_list(list, cx)).ok();
                });
                div()
                    .relative()
                    .flex_none()
                    .w_full()
                    .children((list == TaskList::Inbox).then(|| self.marks.measure(Mark::Inbox)))
                    .child(item)
            })
            .collect::<Vec<_>>();

        let heading = {
            let app = cx.weak_entity();
            div()
                .flex_none()
                .h_flex()
                .items_center()
                .justify_between()
                .h(px(NAV_ITEM_HEIGHT))
                .mt(px(ITEM_GAP))
                .pl(px(ITEM_GAP))
                .pr(px(INLINE_GAP))
                .border_t_1()
                .border_color(rule)
                .child(
                    div()
                        .id("groups-title")
                        .test_support()
                        .role(Role::Heading)
                        .aria_label(text::groups_title(l))
                        .text_size(px(TEXT))
                        .font_weight(FontWeight::BOLD)
                        .child(text::groups_title(l)),
                )
                .child(
                    IconButton::new("group-new", text::new_group(l), IconName::Plus)
                        .size(SMALL_BUTTON)
                        .focus(self.panel.new_button.clone())
                        .on_press(move |window, cx| {
                            app.update(cx, |this, cx| {
                                this.start_edit(Target::New(None), window, cx)
                            })
                            .ok();
                        }),
                )
        };

        let tree = self.group_tree(window, cx);
        let body = div()
            .v_flex()
            .py(px(CONTROL_GAP))
            .child(
                div()
                    .id("panel-lists")
                    .role(Role::Tree)
                    .aria_label(text::lists_button(l))
                    .v_flex()
                    .children(lists),
            )
            .child(heading)
            .child(
                div()
                    .id("panel-groups")
                    .test_support()
                    .role(Role::Tree)
                    .aria_label(text::groups_title(l))
                    .v_flex()
                    .children(tree),
            );
        let question = self.delete_group_question(cx);

        let scroll = self.panel.scroll.clone();
        let arrived = match over {
            true => self.motions.panel.appear(true, window, cx),
            false => 1.,
        };
        let leaving_menu = self.leaving_menu(cx);
        div()
            .id("task-panel")
            .test_support()
            .role(Role::Navigation)
            .aria_label(text::lists_and_groups(l))
            .track_focus(&self.panel.focus)
            .v_flex()
            .flex_none()
            .h_full()
            .min_h_0()
            .bg(color(p.paper))
            .text_color(color(p.ink))
            .map(|this| {
                if over {
                    this.absolute()
                        .top_0()
                        .left_0()
                        .w(px(PANEL_OVERLAY_WIDTH))
                        .border_1()
                        .border_color(color(p.ink))
                        // What is under it is not pressed through it.
                        .occlude()
                        .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, _, cx| {
                            // Pressing in the menu is not pressing outside.
                            let in_menu = this.panel.menu.is_some()
                                && this.panel.menu_bounds.get().contains(&event.position);
                            if !in_menu {
                                this.close_panel(cx);
                            }
                        }))
                } else {
                    this.w(px(PANEL_WIDTH)).border_r_1().border_color(rule)
                }
            })
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(self.marks.measure(Mark::PanelView))
                    .child(
                        div()
                            .id("panel-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&scroll)
                            .child(body),
                    )
                    .child(
                        div().absolute().inset_0().child(
                            Scrollbar::new(&scroll)
                                .id("panel-bar")
                                .axis(ScrollbarAxis::Vertical)
                                .viewport_from_layout(),
                        ),
                    ),
            )
            .children(question)
            .children(leaving_menu)
            .map(|this| transitions::arrive(this, arrived, -transitions::SHIFT_PANEL, 0.))
            .into_any_element()
    }

    fn group_tree(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let groups: Vec<Group> = self.session.groups().to_vec();
        self.panel
            .groups
            .retain(|id, _| groups.iter().any(|group| group.id == *id));
        if self
            .panel
            .menu
            .or(self.panel.deleting)
            .is_some_and(|id| self.session.group(id).is_none())
        {
            self.panel.menu = None;
            self.panel.deleting = None;
        }
        let target = self.panel.edit.as_ref().map(|edit| edit.target);
        let mut rows = Vec::new();
        // The rows drawn so far, those inside a frame too: each follows the focus by its
        // number.
        let mut at_row = 0;
        let mut next = move || {
            at_row += 1;
            at_row - 1
        };
        let tops = self.children(None);
        self.sync_group_rows(cx);
        for (at, &top) in tops.iter().enumerate() {
            rows.push(if target == Some(Target::Rename(top)) {
                self.edit_row(false, next(), window, cx)
            } else {
                self.group_row(top, (at + 1, tops.len()), next(), window, cx)
            });
            let expanded = self.session.is_expanded(top);
            let key = FoldKey::Group(top);
            let turned = self.motions.fold(key, expanded, window, cx).0;
            if turned <= 0. {
                continue;
            }
            let children = self.children(Some(top));
            let mut under = Vec::new();
            for (at, &child) in children.iter().enumerate() {
                under.push(if !expanded {
                    self.leaving_row(child, cx)
                } else if target == Some(Target::Rename(child)) {
                    self.edit_row(true, next(), window, cx)
                } else {
                    self.group_row(child, (at + 1, children.len()), next(), window, cx)
                });
            }
            if expanded && target == Some(Target::New(Some(top))) {
                under.push(self.edit_row(true, next(), window, cx));
            }
            if !under.is_empty() {
                let fold = self.motions.fold(key, expanded, window, cx).1;
                let under = fold.frame(turned, div().v_flex().children(under));
                rows.push(under.into_any_element());
            }
        }
        if target == Some(Target::New(None)) {
            rows.push(self.edit_row(false, next(), window, cx));
        }
        rows
    }

    fn leaving_row(&mut self, id: GroupId, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::palette(cx);
        let Some(name) = self.session.group(id).map(|group| group.name.clone()) else {
            return div().into_any_element();
        };
        let pending = (!self.session.tasks_unknown()).then(|| {
            pending_in(
                self.session.tasks(),
                self.session.groups(),
                TaskList::Group(id),
                self.today(),
            )
        });
        let icon = Icon::default().data(SUBGROUP_ICON);
        leaving_subgroup(name.into(), pending, icon, p)
            .debug_selector(|| "group-leaving".into())
            .into_any_element()
    }

    fn group_row(
        &mut self,
        id: GroupId,
        place: (usize, usize),
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let l = self.session.language();
        let Some(group) = self.session.group(id).cloned() else {
            return div().into_any_element();
        };
        let nested = group.parent.is_some();
        let pending = (!self.session.tasks_unknown()).then(|| {
            pending_in(
                self.session.tasks(),
                self.session.groups(),
                TaskList::Group(id),
                self.today(),
            )
        });
        let has_children = !self.children(Some(id)).is_empty();
        let expanded = has_children.then(|| self.session.is_expanded(id));
        let focus = self.group_focus(id, cx);
        let name: SharedString = group.name.clone().into();

        let app = cx.weak_entity();
        let on_open: OnPress = {
            let app = app.clone();
            Rc::new(move |_, cx| {
                app.update(cx, |this, cx| this.choose_list(TaskList::Group(id), cx))
                    .ok();
            })
        };
        let on_toggle: OnPress = {
            let app = app.clone();
            Rc::new(move |window, cx| {
                app.update(cx, |this, cx| {
                    let expanded = this.session.is_expanded(id);
                    this.set_expanded(id, !expanded, window, cx);
                })
                .ok();
            })
        };
        let on_key: OnKey = {
            let app = app.clone();
            Rc::new(move |event, window, cx| {
                app.update(cx, |this, cx| this.key_on_group(id, event, window, cx))
                    .ok();
            })
        };
        let on_more: OnPress = Rc::new(move |window, cx| {
            app.update(cx, |this, cx| this.toggle_menu(id, window, cx))
                .ok();
        });
        let menu_open = self.panel.menu == Some(id);
        let menu = menu_open.then(|| {
            let open = self.motions.menu.value();
            self.group_menu(id, nested, Some(open), cx)
        });
        let turned = self
            .motions
            .fold(FoldKey::Group(id), self.session.is_expanded(id), window, cx)
            .0;
        let row = GroupRow {
            turned,
            id: group_row_id(id),
            name: name.clone(),
            said: match pending {
                Some(count) => text::group_row_name(l, &name, count).into(),
                None => name.clone(),
            },
            count: pending,
            icon: Icon::default().data(if nested { SUBGROUP_ICON } else { GROUP_ICON }),
            nested,
            expanded,
            place,
            active: self.session.section == Section::Tasks(TaskList::Group(id)),
            focus: focus.row,
            on_open,
            on_toggle,
            on_key,
            chevron: (group_chevron_id(id), text::show_subgroups(l, &name).into()),
            menu_open,
            more: (
                group_more_id(id),
                text::group_actions(l, &name).into(),
                focus.more,
                on_more,
            ),
            more_bounds: self.panel.more_bounds.clone(),
            menu,
            drag: DragSource {
                app: cx.weak_entity(),
                item: Dragged::Group(id),
                title: name,
            },
            dragged: self.dragged() == Some(Dragged::Group(id)),
            target: self.drop_into() == Some(Some(id)),
        };
        let now = cx.background_executor().now();
        let offset = self
            .motions
            .groups
            .items()
            .iter()
            .find(|item| item.key == id && !item.leaving())
            .map_or(0., |item| {
                let look = item.look(now);
                if look.moving {
                    window.request_animation_frame();
                }
                look.offset
            });
        self.followed(at, window, cx)
            .when(offset != 0., |this| this.top(px(offset)))
            .child(self.marks.measure(Mark::Group(id)))
            .child(row)
            .into_any_element()
    }

    /// A box for the row at `at` that the panel scrolls to when the focus moves into it.
    fn followed(&self, at: usize, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (focus, drawn) = follow(("group-follow", at), &self.panel.scroll, window, cx);
        div().flex_none().relative().track_focus(&focus).child(
            canvas(move |bounds, _, _| drawn.set(bounds), |_, (), _, _| {})
                .absolute()
                .size_full(),
        )
    }

    fn edit_row(
        &mut self,
        nested: bool,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let l = self.session.language();
        let p = theme::palette(cx);
        let Some(edit) = &self.panel.edit else {
            return div().into_any_element();
        };
        let input = edit.input.clone();
        let error = edit.error;
        let writing = input.focus_handle(cx).is_focused(window);
        let icon = Icon::default().data(if nested { SUBGROUP_ICON } else { GROUP_ICON });
        let below = match error {
            Some(error) => div()
                .id("group-error")
                .test_support()
                .role(Role::Alert)
                .aria_label(error)
                .h_flex()
                .items_start()
                .gap(px(INLINE_GAP))
                .text_size(px(TEXT_SECONDARY))
                .text_color(color(p.error))
                .child(
                    Icon::new(IconName::TriangleAlert)
                        .size(px(ICON_SMALL))
                        .flex_none(),
                )
                .child(div().min_w_0().child(error))
                .into_any_element(),
            None => label_text(p)
                .child(text::group_name_hint(l))
                .into_any_element(),
        };
        let field = div()
            .id("group-field")
            .test_support()
            .relative()
            .h_flex()
            .items_center()
            .h(px(FIELD_HEIGHT))
            .gap(px(CONTROL_GAP))
            .px(px(CONTROL_GAP))
            .bg(color(p.sheet))
            .border_2()
            .border_color(color(p.ink))
            .child(icon.size(px(ICON)).flex_none())
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&input)
                        .id("group-name")
                        .aria_label(text::group_name_label(l))
                        .appearance(false),
                ),
            )
            .when(writing, |this| this.child(framed_field_focus(color(p.ink))));
        let indent = GROUP_INDENT + CHEVRON_WIDTH - CONTROL_GAP;
        self.followed(at, window, cx)
            .v_flex()
            .gap(px(LABEL_GAP))
            .py(px(LABEL_GAP))
            .pl(px(indent + if nested { SUBGROUP_INDENT } else { 0. }))
            .pr(px(ITEM_GAP))
            .text_size(px(TEXT))
            .line_height(relative(1.4))
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                cx.stop_propagation();
                this.cancel_edit(window, cx);
            }))
            .child(field)
            .child(below)
            .into_any_element()
    }

    /// The menu that was open, on its way out: painted where it was.
    fn leaving_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.motions.menu.value();
        if self.panel.menu.is_some() || open <= 0. {
            return None;
        }
        let group = self.session.group(self.motions.menu_of?)?;
        let menu = self.group_menu(group.id, group.parent.is_some(), None, cx);
        let button = self.panel.more_bounds.get();
        let corner = point(button.left(), button.bottom() + px(HAIR_GAP));
        let leaving =
            div()
                .debug_selector(|| "group-menu-leaving".into())
                .child(transitions::arrive(
                    div().child(menu),
                    open,
                    0.,
                    -transitions::SHIFT,
                ));
        Some(
            deferred(
                anchored()
                    .position(corner)
                    .snap_to_window_with_margin(px(MENU_MARGIN))
                    .child(leaving),
            )
            .with_priority(POPUP_PRIORITY)
            .into_any_element(),
        )
    }

    /// `open` is how far the menu has come in; without it, the menu is leaving and only
    /// painted: no names, focus or presses.
    fn group_menu(
        &self,
        id: GroupId,
        nested: bool,
        open: Option<f32>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let l = self.session.language();
        let p = theme::palette(cx);
        let app = cx.weak_entity();
        let item =
            |name: &'static str,
             label: SharedString,
             at: usize,
             icon: &'static [u8],
             act: fn(&mut AppView, GroupId, &mut Window, &mut Context<AppView>)| {
                let app = app.clone();
                MenuItem::new(
                    name,
                    label,
                    self.panel.menu_items[at].clone(),
                    move |window: &mut Window, cx: &mut App| {
                        app.update(cx, |this, cx| act(this, id, window, cx)).ok();
                    },
                )
                .icon(Icon::default().data(icon))
                .inert(open.is_none())
            };
        let bounds = self.panel.menu_bounds.clone();
        let nesting = self.nesting(id).map(|to| {
            let (name, label, hint, icon) = match to {
                Nesting::Into(above) => (
                    "group-menu-into",
                    text::move_into_group(l, &self.view_name(TaskList::Group(above))),
                    "Alt+→",
                    SUBGROUP_ICON,
                ),
                Nesting::OutOf(parent) => (
                    "group-menu-out",
                    text::move_out_of_group(l, &self.view_name(TaskList::Group(parent))),
                    "Alt+←",
                    GROUP_ICON,
                ),
            };
            item(name, label.into(), 2, icon, |this, id, window, cx| {
                this.panel.menu = None;
                this.renest(id, window, cx);
            })
            .hint(hint)
        });
        let menu = div()
            .w(px(GROUP_MENU_WIDTH))
            .v_flex()
            .py(px(LABEL_GAP))
            .bg(color(p.sheet))
            .border_1()
            .border_color(color(p.ink))
            .text_color(color(p.ink))
            .font_weight(FontWeight::NORMAL)
            .relative()
            .children((!nested).then(|| {
                item(
                    "group-menu-sub",
                    text::new_subgroup(l).into(),
                    0,
                    SUBGROUP_ICON,
                    |this, id, window, cx| this.start_edit(Target::New(Some(id)), window, cx),
                )
            }))
            .child(
                item(
                    "group-menu-rename",
                    text::rename(l).into(),
                    1,
                    RENAME_ICON,
                    |this, id, window, cx| this.start_edit(Target::Rename(id), window, cx),
                )
                .hint("F2"),
            )
            .children(nesting)
            .child(
                item(
                    "group-menu-delete",
                    text::delete_group(l).into(),
                    3,
                    TRASH_ICON,
                    |this, id, window, cx| this.ask_delete_group(id, window, cx),
                )
                .ruled(),
            );
        let Some(open) = open else {
            return menu.into_any_element();
        };
        transitions::arrive(menu, open, 0., -transitions::SHIFT)
            .id("group-menu")
            .test_support()
            .role(Role::Menu)
            .aria_label(self.view_name(TaskList::Group(id)))
            .track_focus(&self.panel.menu_focus)
            .occlude()
            .child(
                canvas(move |drawn, _, _| bounds.set(drawn), |_, (), _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            )
            .on_key_down(cx.listener(Self::key_in_group_menu))
            .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, _, cx| {
                if !this.panel.more_bounds.get().contains(&event.position) {
                    this.close_menu(cx);
                }
            }))
            .into_any_element()
    }

    /// The same shape as the question before deleting a task, at the foot of the panel.
    fn delete_group_question(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let id = self.panel.deleting?;
        let l = self.session.language();
        let p = theme::palette(cx);
        let group = self.session.group(id)?;
        let subgroups = self.children(Some(id));
        // All that the core moves to the inbox, the completed too.
        let tasks = self
            .session
            .tasks()
            .iter()
            .filter(|task| {
                task.group
                    .is_some_and(|group| group == id || subgroups.contains(&group))
            })
            .count();
        let question = text::delete_group_question(l, &group.name, subgroups.len(), tasks);
        let app = cx.weak_entity();
        let cancel = app.clone();
        Some(
            div()
                .id("group-confirm")
                .test_support()
                .role(Role::AlertDialog)
                .aria_label(question.clone())
                .flex_none()
                .v_flex()
                .gap(px(ITEM_GAP))
                .px(px(ITEM_GAP))
                .py(px(ITEM_GAP))
                .bg(color(p.sheet))
                .border_t_1()
                .border_color(color(p.ink))
                .child(div().text_size(px(TEXT)).font_bold().child(question))
                .child(
                    div()
                        .h_flex()
                        .flex_wrap()
                        .justify_end()
                        .gap(px(CONTROL_GAP))
                        .child(
                            Chip::new("group-cancel", text::cancel(l))
                                .focus(self.panel.cancel.clone())
                                .on_press(move |window, cx| {
                                    cancel
                                        .update(cx, |this, cx| this.cancel_delete_group(window, cx))
                                        .ok();
                                }),
                        )
                        .child(
                            Chip::new("group-delete", text::delete(l))
                                .look(ChipLook::Filled)
                                .on_press(move |window, cx| {
                                    app.update(cx, |this, cx| {
                                        this.confirm_delete_group(window, cx)
                                    })
                                    .ok();
                                }),
                        ),
                )
                .into_any_element(),
        )
    }
}
