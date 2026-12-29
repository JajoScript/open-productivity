// SPDX-License-Identifier: GPL-3.0-or-later

//! Drawing the window: which screen is on, and what is around it.

use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _, live_region::LiveRegion, window_corner_radii, window_paddings,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Bounds, Context, FocusHandle, KeyDownEvent, Pixels, Point, StyleRefinement, Window, div,
    point, px, size,
};

use open_productivity_core::Language;

use super::AppView;
use crate::app::panel::show;
use crate::app::title_bar;
use crate::components::cell_field::Tones;
use crate::components::parts;
use crate::design::cells::Field;
use crate::design::theme::{self, color};
use crate::design::{scale, transitions};
use crate::screens::{home, layout, settings, sidebar, welcome};
use crate::state::clock::Moment;
use crate::state::{Screen, Section, Session};

impl AppView {
    /// The field takes what the screen shows (or stops when it shows none) and the colors of
    /// the theme. Cheap when nothing changed: it runs on every frame.
    fn drive_field(&mut self, shown: Option<Field>, window: &mut Window, cx: &mut Context<Self>) {
        let tones = tones(cx);
        self.field.update(cx, |field, cx| {
            field.set_tones(tones, cx);
            if let Some(shown) = shown {
                field.set_field(shown, cx);
            }
            field.set_still(shown.is_none(), window, cx);
        });
    }
}

pub(super) fn locale(language: Language) -> &'static str {
    match language {
        Language::Es => "es",
        Language::En => "en",
    }
}

/// Past is grey, now is the one orange, what comes is ink.
pub(super) fn tones(cx: &App) -> Tones {
    let p = theme::palette(cx);
    Tones {
        past: color(p.past),
        now: color(p.signal),
        next: color(p.ink),
    }
}

pub(super) fn sidebar_props(
    session: &Session,
    name: &str,
    toggle: &FocusHandle,
    commands: &FocusHandle,
) -> sidebar::SidebarProps {
    sidebar::SidebarProps {
        language: session.language(),
        name: name.to_string(),
        collapsed: session.sidebar_collapsed(),
        section: session.section,
        toggle: toggle.clone(),
        commands: commands.clone(),
    }
}

pub(super) fn clock_props(
    language: Language,
    moment: &Moment,
    lay: layout::Home,
) -> home::ClockProps {
    let (weekday, date) = moment.date_parts(language);
    home::ClockProps {
        language,
        time: moment.time_text(),
        weekday,
        date,
        date_label: moment.date_text(language),
        clock_h: lay.clock_h,
        stacked: lay.stacked,
    }
}

fn settings_props(
    session: &Session,
    moment: &Moment,
    lay: layout::Settings,
    export: settings::ExportProps,
) -> settings::SettingsProps {
    settings::SettingsProps {
        export,
        language: session.language(),
        saved_language: session.saved_language(),
        theme: session.theme(),
        motion: session.motion(),
        first: session.first_weekday(),
        week: moment.week(session.first_weekday()),
        layout: lay,
    }
}

/// The size the screens get. Where the application draws its own frame (Linux), the window
/// also holds the shadow and a line around it.
fn inner_size(window: &Window) -> (f32, f32) {
    let size = inner_bounds(window).size;
    (f32::from(size.width), f32::from(size.height))
}

/// Where the screens are in the window.
pub(crate) fn inner_bounds(window: &Window) -> Bounds<Pixels> {
    let viewport = window.viewport_size();
    let frame = window_paddings(window);
    let side = |padding: Pixels| {
        let padding = f32::from(padding);
        if padding > 0. { padding + 1. } else { 0. }
    };
    Bounds::new(
        point(px(side(frame.left)), px(side(frame.top))),
        size(
            viewport.width - px(side(frame.left) + side(frame.right)),
            viewport.height - px(side(frame.top) + side(frame.bottom)),
        ),
    )
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.focus_pending && self.manual.is_some() {
            self.focus_pending = false;
            self.path_input
                .update(cx, |input, cx| input.focus(window, cx));
        }
        self.export
            .follow(self.session.workspace().map(|ws| ws.id.to_string()));
        if self.focus_export_field && self.export.field {
            self.focus_export_field = false;
            self.export_input
                .update(cx, |input, cx| input.focus(window, cx));
        }
        if self.clear_path {
            self.clear_path = false;
            self.path_input
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
        if self.clear_task {
            self.clear_task = false;
            self.task_input
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
        if self.clear_quick {
            self.clear_quick = false;
            self.quick_clear(window, cx);
        }
        self.take_undo_request(window, cx);
        self.drawn = true;
        self.sync_quick(window, cx);
        self.sync_palette(window, cx);
        self.sync_search(window, cx);
        if !matches!(self.session.section, Section::Tasks(_)) {
            self.reset_panel();
        }
        // What the workspace had on the way does not wait for another one.
        if !matches!(self.session.screen, Screen::Workspace(_)) || self.session.opening().is_some()
        {
            self.motions.reset();
            self.said.clear();
        }
        // A drag that ended without a drop, as one let go outside the window.
        if !cx.has_active_drag() {
            self.drag = None;
        }
        self.marks.clear();
        self.sync_epoch(cx);
        if self.detail.is_none() {
            self.motions.steps = Default::default();
        }
        self.sync_detail(window, cx);
        self.sync_step_rows(cx);
        self.sync_menu_motion(window, cx);
        self.follow_rows(window, cx);
        let l = self.session.language();
        let p = theme::palette(cx);
        let (window_w, window_h) = inner_size(window);
        // The welcome starts at its top each time it comes back.
        if !matches!(self.session.screen, Screen::Welcome) {
            self.forget_recent_checks();
            for scroll in [&self.welcome_scroll, &self.recent_scroll] {
                if scroll.offset() != Point::default() {
                    scroll.set_offset(Point::default());
                }
            }
        }

        let body = if self.session.opening().is_some() {
            self.drive_field(None, window, cx);
            parts::fill_space(self.opening_screen(cx)).into_any_element()
        } else {
            match &self.session.screen {
                Screen::Conflict(_) => {
                    self.drive_field(None, window, cx);
                    let (w, h) = (window_w, (window_h - layout::TITLE_BAR).max(0.));
                    parts::fill_space(self.conflict_screen(w, h, window, cx)).into_any_element()
                }
                Screen::Welcome => {
                    self.check_recent(cx);
                    let h = (window_h - layout::TITLE_BAR).max(0.);
                    let props = welcome::logo_props(
                        l,
                        window_w,
                        h,
                        !self.session.recent_workspaces().is_empty(),
                    );
                    self.logo.update(cx, |logo, cx| logo.set(props, cx));
                    let dark = theme::is_dark(cx);
                    self.drive_field(Some(Field::Python { dark }), window, cx);
                    parts::fill_space(self.welcome_screen(window_w, h, window, cx))
                        .into_any_element()
                }
                Screen::Workspace(ws) => {
                    let (name, root) = (ws.name.clone(), ws.root.clone());
                    let collapsed = self.session.sidebar_collapsed();
                    let section = self.session.section;
                    let (w, h) = layout::content(window_w, window_h, collapsed);
                    let moment = self.moment;

                    let props = sidebar_props(
                        &self.session,
                        &name,
                        &self.toggle_focus,
                        &self.palette.button,
                    );
                    self.sidebar
                        .update(cx, |sidebar, cx| sidebar.set(props, cx));

                    let content = match section {
                        Section::Home => {
                            let lay = layout::home(w, h);
                            self.drive_field(
                                Some(Field::Day {
                                    now: moment.decimal_hour(),
                                }),
                                window,
                                cx,
                            );
                            self.clock.update(cx, |clock, cx| {
                                clock.set(clock_props(l, &moment, lay), cx)
                            });
                            self.axis.update(cx, |axis, cx| {
                                axis.set(
                                    home::AxisProps {
                                        field_w: lay.field_w,
                                    },
                                    cx,
                                )
                            });
                            self.home_screen(w, h, &name, &root, window, cx)
                        }
                        Section::Tasks(list) => {
                            self.drive_field(None, window, cx);
                            self.tasks_screen(list, w, window, cx)
                        }
                        Section::Settings => {
                            self.drive_field(None, window, cx);
                            // Nothing moves here, so the screen needs no cache.
                            let export = settings::ExportProps {
                                field: self.export.field,
                                replace: self.export.replace.is_some(),
                                input: self.export_input.clone(),
                                refocus: self.export_button_focus.take(),
                            };
                            let props =
                                settings_props(&self.session, &moment, layout::settings(w), export);
                            settings::build(&props, &cx.weak_entity(), window, cx)
                        }
                    };
                    let count = self.session.notices().len();
                    self.rescue_notice_focus(count, window, cx);
                    let shown = count > 0;
                    let t = self
                        .motions
                        .notices
                        .toward(shown, transitions::CLOSE, window, cx);
                    if shown {
                        self.said = self.session.notices().to_vec();
                    }
                    // The ones that are leaving are only painted.
                    let said = if shown {
                        self.session.notices().to_vec()
                    } else if t > 0. {
                        self.said.clone()
                    } else {
                        Vec::new()
                    };
                    let notice = self.top_notices(&said, shown, p, cx).map(|list| {
                        let list = transitions::arrive(list, t, 0., transitions::SHIFT_PANEL);
                        div()
                            .flex_none()
                            .px(px(scale::MARGIN))
                            .py(px(scale::ROW_PAD))
                            .border_b_1()
                            .border_color(color(p.rule))
                            .child(list)
                    });
                    let toast = self.toast_layer(p, window, cx);
                    div()
                        .flex_1()
                        .min_h_0()
                        .h_flex()
                        .child(show(
                            &self.sidebar,
                            StyleRefinement::default()
                                .w(px(layout::nav_width(collapsed)))
                                .h_full()
                                .flex_none(),
                            window,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .min_h_0()
                                .h_full()
                                .relative()
                                .v_flex()
                                .children(notice)
                                .child(parts::fill_space(content))
                                .children(toast),
                        )
                        .into_any_element()
                }
            }
        };

        // What was not drawn this frame leaves nothing moving behind.
        self.end_of_frame_empty();

        let quick = self.quick_box((window_w, window_h), window, cx);
        let palette = self.palette_box((window_w, window_h), window, cx);
        let search = self.search_box((window_w, window_h), window, cx);
        // The library clips with a rectangle, so what touches a window corner rounds it itself.
        let radii = window_corner_radii(window, cx);
        div()
            .size_full()
            .relative()
            .v_flex()
            // Ctrl+Z on its way to a field with no history of its own, and to one that has:
            // with text it is the field's, with nothing the window's.
            .capture_action(cx.listener(AppView::undo_from_field))
            // Before anything else takes the key: Esc only cancels the drag.
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && this.drag.is_some() {
                    cx.stop_propagation();
                    this.cancel_drag(window, cx);
                }
            }))
            .overflow_hidden()
            .rounded_tl(radii.top_left)
            .rounded_tr(radii.top_right)
            .rounded_bl(radii.bottom_left)
            .rounded_br(radii.bottom_right)
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(title_bar::title_bar(cx, cx.weak_entity()))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .v_flex()
                    .child(body)
                    .children(quick)
                    .children(palette)
                    .children(search),
            )
            // Said, not shown.
            .child(
                LiveRegion::new("announcement", self.announcement.clone())
                    .absolute()
                    .size_0()
                    .overflow_hidden(),
            )
            .children(self.drag_line(cx))
            .child(self.drag_layer(cx))
    }
}
