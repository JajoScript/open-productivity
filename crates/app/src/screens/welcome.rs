// SPDX-License-Identifier: GPL-3.0-or-later

use gpui_kit::StyleRefinement;
use gpui_kit::component::{
    IconName, StyledExt as _,
    input::Input,
    scroll::{Scrollbar, ScrollbarAxis},
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Div, ElementId, Focusable as _, Role, TestSupportExt as _,
    WeakEntity, Window, canvas, div, px, relative,
};

use open_productivity_core::Language;

use crate::app::panel::show;
use crate::app::view::AppView;
use crate::components::controls::button::{Action, Kind};
use crate::components::controls::icon_button::IconButton;
use crate::components::controls::recent_row::RecentRow;
use crate::components::parts::{breakable_name, follow, grid_cell, label_text, split_path, title};
use crate::design::lettering::{self, Lettering};
use crate::design::scale::*;
use crate::design::theme::{self, color};
use crate::screens::layout;
use crate::text;

/// The cell with the logotype and the sentence under it.
#[derive(Clone, PartialEq)]
pub struct LogoProps {
    pub language: Language,
    pub logo_h: f32,
    pub wordmark_h: f32,
    pub body_px: f32,
    pub pad_top: f32,
    pub pad_bottom: f32,
    pub pad_left: f32,
    pub pad_right: f32,
    /// Beside the list of recent workspaces: the sentence follows the logotype, quieter.
    pub small: bool,
}

/// What the cell shows in an area of `w` × `h`, with or without recent workspaces.
pub fn logo_props(language: Language, w: f32, h: f32, recent: bool) -> LogoProps {
    if recent {
        let lay = layout::welcome_recent(w, h);
        LogoProps {
            language,
            logo_h: lay.logo_h,
            wordmark_h: lay.wordmark_h,
            body_px: lay.body_px,
            pad_top: lay.logo_pad_top,
            pad_bottom: lay.logo_pad_bottom,
            pad_left: lay.logo_pad_x,
            pad_right: lay.logo_pad_x,
            small: true,
        }
    } else {
        let lay = layout::welcome(w, h);
        LogoProps {
            language,
            logo_h: lay.logo_h,
            wordmark_h: lay.wordmark_h,
            body_px: lay.body_px,
            pad_top: lay.pad_top,
            pad_bottom: lay.pad_bottom,
            pad_left: MARGIN,
            pad_right: MARGIN,
            small: false,
        }
    }
}

pub fn build_logo(
    props: &LogoProps,
    _: &WeakEntity<AppView>,
    _: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let p = theme::palette(cx);
    let ink = color(p.ink);
    let l = props.language;
    div()
        .size_full()
        .v_flex()
        .map(|this| {
            if props.small {
                this.gap(px(ROW_PAD))
            } else {
                this.justify_between()
            }
        })
        .pt(px(props.pad_top))
        .pb(px(props.pad_bottom))
        .pl(px(props.pad_left))
        .pr(px(props.pad_right))
        .child(
            // The title of the screen is the name of the logotype: the letters are drawings.
            div()
                .id("logo")
                .test_support()
                .role(Role::Heading)
                .aria_label(text::welcome_title(l))
                .v_flex()
                .gap(px((props.wordmark_h * 34. / 92.).round()))
                .child(div().id("logo-open").children(Lettering::new(
                    "open",
                    lettering::LOGO,
                    px(props.logo_h),
                    ink,
                    "open",
                )))
                .child(div().id("logo-wordmark").children(Lettering::new(
                    "productivity",
                    lettering::WORDMARK,
                    px(props.wordmark_h),
                    ink,
                    "productivity",
                ))),
        )
        .child(
            div()
                .id("welcome-body")
                .test_support()
                .text_size(px(props.body_px))
                .map(|this| {
                    if props.small {
                        this.max_w(px(NOTE_WIDTH))
                            .line_height(relative(1.4))
                            .text_color(color(p.ink_soft))
                    } else {
                        this.max_w(px(LEAD_WIDTH))
                            .line_height(relative(1.32))
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                    }
                })
                .child(text::welcome_body(l)),
        )
        .into_any_element()
}

impl AppView {
    /// `w` × `h` is the area under the title bar.
    pub(crate) fn welcome_screen(
        &self,
        w: f32,
        h: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // Where the focus goes once, after the row that had it was taken off the list.
        let focus_to = self.focus_after_forget.take();
        if !self.session.recent_workspaces().is_empty() {
            return self.welcome_with_recent(w, h, focus_to, window, cx);
        }
        let l = self.session.language();
        let p = theme::palette(cx);
        let rule = color(p.rule);
        let lay = layout::welcome(w, h);
        let actions_h = lay.actions_h;

        let face = self.python(lay.face, lay.face_h, l);
        let logo = show(
            &self.logo,
            StyleRefinement::default()
                .w(px(lay.left_w))
                .h(px(lay.top_h))
                .flex_none(),
            window,
        );
        let face_cell = div()
            .flex_none()
            .h_flex()
            .items_center()
            .justify_center()
            .h(px(lay.face_cell_h))
            .map(|this| {
                if lay.stacked {
                    this.w_full().border_t_1()
                } else {
                    this.w(px(lay.face_cell_w)).border_l_1()
                }
            })
            .border_color(rule)
            .child(face);
        let top = div()
            .flex_none()
            .border_b_1()
            .border_color(rule)
            .map(|this| {
                if lay.stacked {
                    this.v_flex()
                } else {
                    this.h_flex()
                }
            })
            .child(logo)
            .child(face_cell);

        let focus_create = focus_to
            .as_ref()
            .is_some_and(|id| *id == ElementId::from("create"));
        let [create, open] = self.folder_actions(focus_create, ACTION_WIDTH, cx);
        let actions = div()
            .id("welcome-actions")
            .test_support()
            .flex_none()
            .h_flex()
            .flex_wrap()
            // Top-aligned, with the room above that centers a single row: the cell next
            // to this one may grow and the buttons must stay where they are.
            .items_start()
            .content_start()
            .gap(px(ROW_PAD))
            .px(px(MARGIN))
            .pt(px(lay.actions_pad))
            .pb(px(if lay.compact {
                lay.actions_pad
            } else {
                BLOCK_GAP
            }))
            .min_h(px(actions_h))
            .bg(color(p.sheet))
            .map(|this| {
                if lay.stacked || lay.compact {
                    this.w_full()
                } else {
                    this.w(px(lay.left_w))
                }
            })
            .child(create)
            .child(open);

        // The notice and the typed path go in the empty cell next to the actions: nothing
        // above moves when they appear.
        let shown_notices = self.session.notices().to_vec();
        let notices = self.top_notices(&shown_notices, true, p, cx);
        let field = self
            .manual
            .map(|create| self.path_entry(create, window, cx));
        let has_side = notices.is_some() || field.is_some();
        let side = grid_cell(p)
            .id("welcome-side")
            .test_support()
            .flex_1()
            .min_w_0()
            .when(lay.stacked || lay.compact, |this| {
                this.border_t_1().min_h(px(layout::SIDE_MIN))
            })
            .when(!(lay.stacked || lay.compact), |this| this.border_l_1())
            .border_color(rule)
            .child(
                div()
                    .relative()
                    .v_flex()
                    .gap(px(ITEM_GAP))
                    .p(px(BLOCK_GAP))
                    .children(notices)
                    .children(field),
            );
        let bottom = div()
            .flex_1()
            .map(|this| {
                if lay.stacked || lay.compact {
                    this.v_flex()
                } else {
                    this.h_flex()
                }
            })
            .items_stretch()
            .child(actions)
            // A low window has no room beside the actions: the cell comes below them, and
            // only when it has something to show.
            .when(has_side || !lay.compact, |this| this.child(side));

        let scroll = self.welcome_scroll.clone();
        div()
            .id("welcome")
            .test_support()
            .size_full()
            .relative()
            .child(
                div()
                    .id("welcome-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    .child(div().v_flex().min_h_full().child(top).child(bottom)),
            )
            .child(
                div().absolute().inset_0().child(
                    Scrollbar::new(&scroll)
                        .id("welcome-bar")
                        .axis(ScrollbarAxis::Vertical)
                        .viewport_from_layout(),
                ),
            )
            .into_any_element()
    }

    fn python(&self, width: f32, height: f32, l: Language) -> impl IntoElement {
        div()
            .id("python")
            .test_support()
            .role(Role::Image)
            .aria_label(text::python_label(l))
            .flex_none()
            .w(px(width))
            .h(px(height))
            .child(self.field.clone())
    }

    /// Create and Open, each `width` wide.
    fn folder_actions(
        &self,
        focus_create: bool,
        width: f32,
        cx: &mut Context<Self>,
    ) -> [Action; 2] {
        let l = self.session.language();
        let app = cx.weak_entity();
        let choose = move |create: bool| {
            let app = app.clone();
            move |window: &mut Window, cx: &mut App| {
                app.update(cx, |this, cx| this.choose_folder(create, window, cx))
                    .ok();
            }
        };
        [
            Action::new("create", Kind::Primary, text::create_workspace(l))
                .icon(IconName::Plus)
                .width(px(width))
                .disabled(self.picking)
                .autofocus(focus_create)
                .on_press(choose(true)),
            Action::new("open", Kind::Secondary, text::open_workspace(l))
                .width(px(width))
                .disabled(self.picking)
                .on_press(choose(false)),
        ]
    }

    /// Side by side, only the left column scrolls, and inside it only the list: the buttons
    /// and the right side stay where they are. Stacked, the one column is the page.
    fn welcome_with_recent(
        &self,
        w: f32,
        h: f32,
        focus_to: Option<ElementId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let l = self.session.language();
        let p = theme::palette(cx);
        let rule = color(p.rule);
        let lay = layout::welcome_recent(w, h);

        let focus_create = focus_to
            .as_ref()
            .is_some_and(|id| *id == ElementId::from("create"));
        let [create, open] = self.folder_actions(focus_create, lay.button_w, cx);
        let actions = div()
            .id("welcome-actions")
            .test_support()
            .flex_none()
            .v_flex()
            .gap(px(lay.actions_gap))
            .px(px(lay.pad_x))
            .pt(px(lay.actions_pad_top))
            .pb(px(lay.actions_pad_bottom))
            .bg(color(p.sheet))
            .border_b_1()
            .border_color(rule)
            .child(
                div()
                    .id("welcome-intro")
                    .test_support()
                    .text_size(px(TEXT))
                    .line_height(relative(1.4))
                    .text_color(color(p.ink_soft))
                    .child(text::recent_intro(l)),
            )
            .child(
                div()
                    .map(|this| {
                        if lay.side_by_side {
                            this.h_flex()
                        } else {
                            this.v_flex().items_start()
                        }
                    })
                    .gap(px(ROW_PAD))
                    .child(create)
                    .child(open),
            );

        let shown_notices = self.session.notices().to_vec();
        let notices = self.top_notices(&shown_notices, true, p, cx);
        let field = self
            .manual
            .map(|create| self.path_entry(create, window, cx));
        let side = (notices.is_some() || field.is_some()).then(|| {
            div()
                .id("welcome-side")
                .test_support()
                .flex_none()
                .v_flex()
                .gap(px(ITEM_GAP))
                .px(px(lay.pad_x))
                .pt(px(lay.list_pad_top))
                .children(notices)
                .children(field)
        });
        let recent = self.recent_block(&lay, focus_to, window, cx);

        let logo = show(
            &self.logo,
            StyleRefinement::default()
                .w(px(lay.right_w))
                .h(px(lay.top_h))
                .flex_none(),
            window,
        );
        let face_cell = grid_cell(p)
            .h_flex()
            .items_center()
            .justify_center()
            .border_t_1()
            .border_color(rule)
            .child(div().relative().child(self.python(lay.face, lay.face_h, l)));

        let scroll = self.welcome_scroll.clone();
        let column = div()
            .id("welcome-scroll")
            .size_full()
            .v_flex()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .child(actions)
            .children(side)
            .child(recent);
        let page = div()
            .id("welcome")
            .test_support()
            .relative()
            .h_full()
            .map(|this| {
                if lay.stacked {
                    this.w_full()
                } else {
                    this.flex_none()
                        .w(px(lay.left_w))
                        .border_r_1()
                        .border_color(rule)
                }
            });
        let bar = div().absolute().inset_0().child(
            Scrollbar::new(&scroll)
                .id("welcome-bar")
                .axis(ScrollbarAxis::Vertical)
                .viewport_from_layout(),
        );

        if lay.stacked {
            page.child(
                column.child(logo).child(
                    face_cell
                        .flex_grow(1.)
                        .flex_shrink_0()
                        .h(px(lay.face_cell_h)),
                ),
            )
            .child(bar)
            .into_any_element()
        } else {
            div()
                .size_full()
                .h_flex()
                .items_stretch()
                .child(page.child(column).child(bar))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .v_flex()
                        .child(logo)
                        .child(face_cell.flex_1().min_h_0()),
                )
                .into_any_element()
        }
    }

    /// The workspaces opened before: their title and count, and the list, which scrolls on
    /// its own. Each row opens one and the button next to it takes it off the list.
    /// `focus_to` is the row that takes the focus, if any.
    fn recent_block(
        &self,
        lay: &layout::WelcomeRecent,
        focus_to: Option<ElementId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let recent = self.session.recent_workspaces();
        let l = self.session.language();
        let p = theme::palette(cx);
        let rule = color(p.rule);
        let rows = recent
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                let path = entry.path.display().to_string();
                let missing = self.recent_missing.contains(&entry.path);
                let (open, forget) = (cx.weak_entity(), cx.weak_entity());
                let focus = focus_to
                    .as_ref()
                    .is_some_and(|id| *id == ElementId::from(("recent", index)));
                let (follows, drawn) =
                    follow(("recent-follow", index), &self.recent_scroll, window, cx);
                div()
                    .id(("recent-item", index))
                    .test_support()
                    .role(Role::ListItem)
                    .track_focus(&follows)
                    .relative()
                    .flex_none()
                    .child(
                        canvas(move |bounds, _, _| drawn.set(bounds), |_, (), _, _| {})
                            .absolute()
                            .size_full(),
                    )
                    .h_flex()
                    .items_stretch()
                    .border_b_1()
                    .border_color(rule)
                    .child(
                        RecentRow::new(
                            index,
                            text::recent_open(l, &entry.name, &path, missing, index),
                            breakable_name(&entry.name),
                            split_path(&path),
                            path,
                            text::recent_shortcut(index),
                        )
                        .missing(missing.then(|| text::folder_missing(l)))
                        .autofocus(focus)
                        .on_press(move |_, cx| {
                            open.update(cx, |this, cx| this.open_recent(index, cx)).ok();
                        }),
                    )
                    .child(
                        div()
                            .flex_none()
                            .h_flex()
                            .items_center()
                            .px(px(INLINE_GAP))
                            .child(
                                IconButton::new(
                                    ("recent-forget", index),
                                    text::recent_forget(l, &entry.name),
                                    IconName::Close,
                                )
                                .on_press(move |_, cx| {
                                    forget
                                        .update(cx, |this, cx| this.forget_recent(index, cx))
                                        .ok();
                                }),
                            ),
                    )
            })
            .collect::<Vec<_>>();

        let scroll = self.recent_scroll.clone();
        let wheel = scroll.clone();
        // The page follows the keyboard to the list as a whole, the list to the row.
        let (follows, drawn) = follow(("recent-list-follow", 0), &self.welcome_scroll, window, cx);
        let list = div()
            .track_focus(&follows)
            .relative()
            .v_flex()
            .min_h_0()
            .when_some(lay.list_max_h, |this, max| this.max_h(px(max)))
            .border_t_1()
            .border_color(color(p.ink))
            // While the list has somewhere to go, the wheel does not move the page too.
            .on_scroll(move |event, window, cx| {
                let delta = event.delta.pixel_delta(window.line_height()).y;
                // The list has taken the event already, and is not clamped until drawn.
                let before = wheel.offset().y - delta;
                if (delta < px(0.) && before > -wheel.max_offset().y)
                    || (delta > px(0.) && before < px(0.))
                {
                    cx.stop_propagation();
                }
            })
            .child(
                canvas(move |bounds, _, _| drawn.set(bounds), |_, (), _, _| {})
                    .absolute()
                    .size_full(),
            )
            .child(
                div()
                    .id("recent-list")
                    .test_support()
                    .role(Role::List)
                    .aria_label(text::recent_list(l))
                    .v_flex()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    .children(rows),
            )
            .child(
                div().absolute().inset_0().child(
                    Scrollbar::new(&scroll)
                        .id("recent-bar")
                        .axis(ScrollbarAxis::Vertical)
                        .viewport_from_layout(),
                ),
            );

        div()
            .v_flex()
            .gap(px(lay.list_gap))
            .px(px(lay.pad_x))
            .pt(px(lay.list_pad_top))
            .pb(px(lay.list_pad_bottom))
            .map(|this| {
                if lay.stacked {
                    this.flex_none()
                } else {
                    this.min_h(px(lay.recent_min_h))
                }
            })
            .child(
                div()
                    .flex_none()
                    .h_flex()
                    .items_baseline()
                    .justify_between()
                    .child(
                        title(TEXT_SECTION)
                            .id("recent-title")
                            .test_support()
                            .role(Role::Heading)
                            .aria_label(text::recent_title(l))
                            .child(text::recent_title(l)),
                    )
                    .child(
                        label_text(p)
                            .id("recent-count")
                            .test_support()
                            .role(Role::Label)
                            .aria_label(text::recent_count(recent.len()))
                            .child(text::recent_count(recent.len())),
                    ),
            )
            .child(list)
    }

    /// The field where a path is typed, with its label and its button.
    fn path_entry(
        &self,
        create: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let l = self.session.language();
        let p = theme::palette(cx);
        let label = if create {
            text::create_workspace(l)
        } else {
            text::open_workspace(l)
        };
        let app = cx.weak_entity();
        // The border of the other fields, and its wider one with the focus, instead of the
        // library's halo.
        let writing = self.path_input.focus_handle(cx).is_focused(window);
        div()
            .v_flex()
            .gap(px(INLINE_GAP))
            .child(label_text(p).child(text::path_placeholder(l)))
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap(px(CONTROL_GAP))
                    .child(
                        div()
                            .id("path-box")
                            .test_support()
                            .flex_1()
                            .min_w_0()
                            .h_flex()
                            .items_center()
                            .h(px(BUTTON_HEIGHT))
                            .bg(color(p.sheet))
                            .map(|this| {
                                // The border takes its width from the padding.
                                if writing {
                                    this.border_2().px(px(ROW_PAD - 2.))
                                } else {
                                    this.border_1().px(px(ROW_PAD - 1.))
                                }
                            })
                            .border_color(color(p.ink))
                            .child(
                                div().flex_1().min_w_0().child(
                                    Input::new(&self.path_input)
                                        .id("path")
                                        .appearance(false)
                                        .text_size(px(TEXT)),
                                ),
                            ),
                    )
                    .child(Action::new("path-submit", Kind::Secondary, label).on_press(
                        move |window, cx| {
                            app.update(cx, |this, cx| this.submit_typed(window, cx))
                                .ok();
                        },
                    )),
            )
    }
}
