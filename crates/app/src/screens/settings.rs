// SPDX-License-Identifier: GPL-3.0-or-later

use std::rc::Rc;

use gpui_kit::Focusable as _;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::input::{Escape, Input, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Div, ElementId, Entity, FontWeight, Role, SharedString,
    TestSupportExt as _, WeakEntity, Window, div, px,
};

use open_productivity_core::{Language, MotionPreference, ThemePreference, Weekday};

use crate::app::view::AppView;
use crate::components::controls::OnPress;
use crate::components::controls::button::{Action, Kind};
use crate::components::controls::segmented::{Segment, segmented};
use crate::components::parts::{display_title, grid_cell, scrolling, title};
use crate::design::fonts;
use crate::design::scale::*;
use crate::design::theme::{self, Palette, color};
use crate::screens::layout;
use crate::state::clock::WeekDay;
use crate::text;

/// The row that exports the tasks.
#[derive(Clone, PartialEq)]
pub struct ExportProps {
    /// The path is typed in the row, because the system has no dialog.
    pub field: bool,
    /// The typed path names a file that exists: saving again replaces it.
    pub replace: bool,
    pub input: Entity<InputState>,
    /// The button takes the focus when it is drawn, once.
    pub refocus: bool,
}

#[derive(Clone, PartialEq)]
pub struct SettingsProps {
    pub export: ExportProps,
    pub language: Language,
    pub saved_language: Option<Language>,
    pub theme: ThemePreference,
    pub motion: MotionPreference,
    pub first: Weekday,
    pub week: [WeekDay; 7],
    pub layout: layout::Settings,
}

/// One option of a segmented control.
struct Choice {
    id: ElementId,
    name: SharedString,
    shown: SharedString,
    chosen: bool,
    press: OnPress,
}

/// A press that calls a method of the view.
fn press(
    app: &WeakEntity<AppView>,
    f: impl Fn(&mut AppView, &mut Window, &mut Context<AppView>) + 'static,
) -> OnPress {
    let app = app.clone();
    Rc::new(move |window, cx| {
        app.update(cx, |this, cx| f(this, window, cx)).ok();
    })
}

fn choices(
    id: &'static str,
    name: &str,
    choices: Vec<Choice>,
    roving: bool,
    fill_width: bool,
    cx: &App,
) -> impl IntoElement {
    let ids: Rc<[ElementId]> = choices.iter().map(|c| c.id.clone()).collect();
    let count = choices.len();
    segmented(id, name.to_string(), cx)
        // Every option as wide as the others; narrower if the row is.
        .when(!fill_width, |this| {
            this.w(px(SEGMENT_WIDTH * count as f32)).max_w_full()
        })
        .when(fill_width, |this| this.w_full())
        .children(choices.into_iter().enumerate().map(|(index, choice)| {
            let press = choice.press;
            let segment = Segment::new(choice.id, choice.name, choice.shown, choice.chosen)
                .first(index == 0)
                .on_press(move |window, cx| press(window, cx));
            if roving {
                segment.arrows(ids.clone(), index)
            } else {
                segment
            }
        }))
}

fn row(
    label: &str,
    description: &str,
    p: Palette,
    stacked: bool,
    control: impl IntoElement,
) -> Div {
    let text_block = div()
        .v_flex()
        .max_w(px(SETTING_TEXT_WIDTH))
        .child(
            div()
                .text_size(px(TEXT_SECTION))
                .font_weight(FontWeight::BOLD)
                .child(label.to_string()),
        )
        .child(
            div()
                .mt(px(LABEL_GAP))
                .text_size(px(TEXT_SECONDARY))
                .line_height(gpui_kit::relative(1.4))
                .text_color(color(p.ink_soft))
                .child(description.to_string()),
        );
    div()
        .border_b_1()
        .border_color(color(p.rule))
        .px(px(MARGIN))
        .py(px(BLOCK_GAP))
        .gap(px(ITEM_GAP))
        .map(|this| {
            if stacked {
                this.v_flex().child(text_block).child(control)
            } else {
                this.h_flex()
                    .items_center()
                    .justify_between()
                    .gap(px(BLOCK_GAP))
                    .child(text_block)
                    .child(control)
            }
        })
}

fn group(
    id: &'static str,
    heading: &str,
    note: &str,
    p: Palette,
    lay: layout::Settings,
    rows: Vec<AnyElement>,
) -> impl IntoElement {
    let rule = color(p.rule);
    let intro = div()
        .id(SharedString::from(format!("{id}-intro")))
        .test_support()
        .flex_none()
        .px(px(MARGIN))
        .py(px(BLOCK_GAP))
        .map(|this| {
            if lay.stacked_groups {
                this.border_b_1()
            } else {
                this.w(px(lay.group_w)).border_r_1()
            }
        })
        .border_color(rule)
        .child(title(TEXT_SECTION).child(heading.to_string()))
        .child(
            div()
                .mt(px(INLINE_GAP))
                .text_size(px(TEXT_SECONDARY))
                .line_height(gpui_kit::relative(1.4))
                .text_color(color(p.ink_soft))
                .child(note.to_string()),
        );
    div()
        .id(id)
        .test_support()
        .border_b_1()
        .border_color(rule)
        .map(|this| {
            if lay.stacked_groups {
                this.v_flex()
            } else {
                // `h_flex` centres; the heading starts at the top and its line runs full height.
                this.h_flex().items_stretch()
            }
        })
        .child(intro)
        .child(
            div()
                .v_flex()
                .flex_1()
                .min_w_0()
                // The last row and the group share one line.
                .mb(px(-1.))
                .bg(color(p.sheet))
                .children(rows),
        )
}

/// "Export…" at the right, or under the text where the row is narrow.
fn export_row(
    props: &ExportProps,
    app: &WeakEntity<AppView>,
    window: &Window,
    cx: &App,
    p: Palette,
    stacked: bool,
    l: Language,
) -> AnyElement {
    let label = text::export_label(l);
    let description = text::export_description(l);
    if !props.field {
        let app = app.clone();
        let button = Action::new("export", Kind::Secondary, text::export_button(l))
            .autofocus(props.refocus)
            .on_press(move |window, cx| {
                app.update(cx, |this, cx| this.start_export(window, cx))
                    .ok();
            });
        return row(label, description, p, stacked, button).into_any_element();
    }
    let writing = props.input.focus_handle(cx).is_focused(window);
    let (save, cancel) = (app.clone(), app.clone());
    let field = div()
        .id("export-field")
        .test_support()
        .h_flex()
        .items_center()
        .gap(px(CONTROL_GAP))
        .capture_action({
            let app = app.clone();
            move |_: &Escape, _, cx| {
                cx.stop_propagation();
                app.update(cx, |this, cx| this.cancel_export(cx)).ok();
            }
        })
        .child(
            div()
                .id("export-path-box")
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
                        Input::new(&props.input)
                            .id("export-path")
                            .appearance(false)
                            .text_size(px(TEXT)),
                    ),
                ),
        )
        .child(
            Action::new("export-save", Kind::Secondary, text::export_save(l)).on_press(
                move |window, cx| {
                    save.update(cx, |this, cx| this.submit_export(window, cx))
                        .ok();
                },
            ),
        )
        .child(
            Action::new("export-cancel", Kind::Secondary, text::export_cancel(l)).on_press(
                move |_, cx| {
                    cancel.update(cx, |this, cx| this.cancel_export(cx)).ok();
                },
            ),
        );
    // The field is wide: under the text always.
    let control = div()
        .v_flex()
        .gap(px(CONTROL_GAP))
        .child(field)
        .when(props.replace, |this| {
            this.child(
                div()
                    .id("export-replace")
                    .test_support()
                    .aria_label(text::export_replace_note(l))
                    .text_size(px(TEXT_SECONDARY))
                    .line_height(gpui_kit::relative(1.4))
                    .child(text::export_replace_note(l)),
            )
        });
    row(label, description, p, true, control).into_any_element()
}

pub fn build(
    props: &SettingsProps,
    app: &WeakEntity<AppView>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let p = theme::palette(cx);
    let l = props.language;
    let lay = props.layout;
    let rule = color(p.rule);

    let language = {
        let option = |id: &'static str, name: &'static str, value: Option<Language>| Choice {
            id: id.into(),
            name: name.into(),
            shown: name.into(),
            chosen: props.saved_language == value,
            press: press(app, move |this, window, cx| {
                this.set_language(value, window, cx)
            }),
        };
        choices(
            "language",
            text::language_label(l),
            vec![
                option("language-system", text::system_option(l), None),
                option(
                    "language-es",
                    text::language_name(Language::Es),
                    Some(Language::Es),
                ),
                option(
                    "language-en",
                    text::language_name(Language::En),
                    Some(Language::En),
                ),
            ],
            false,
            false,
            cx,
        )
    };
    let theme_choice = {
        let option = |id: &'static str, name: &'static str, value: ThemePreference| Choice {
            id: id.into(),
            name: name.into(),
            shown: name.into(),
            chosen: props.theme == value,
            press: press(app, move |this, window, cx| {
                this.set_theme(value, window, cx)
            }),
        };
        choices(
            "theme",
            text::theme_label(l),
            vec![
                option(
                    "theme-system",
                    text::system_option(l),
                    ThemePreference::System,
                ),
                option("theme-light", text::theme_light(l), ThemePreference::Light),
                option("theme-dark", text::theme_dark(l), ThemePreference::Dark),
            ],
            false,
            false,
            cx,
        )
    };
    let motion = {
        let option = |id: &'static str, name: &'static str, value: MotionPreference| Choice {
            id: id.into(),
            name: name.into(),
            shown: name.into(),
            chosen: props.motion == value,
            press: press(app, move |this, _, cx| this.set_motion(value, cx)),
        };
        choices(
            "motion",
            text::motion_label(l),
            vec![
                option(
                    "motion-system",
                    text::system_option(l),
                    MotionPreference::System,
                ),
                option(
                    "motion-still",
                    text::motion_still(l),
                    MotionPreference::Still,
                ),
            ],
            false,
            false,
            cx,
        )
    };
    let first_day = choices(
        "first-day-options",
        text::first_day_label(l),
        Weekday::ALL
            .iter()
            .map(|day| Choice {
                id: ("first-day", *day as usize).into(),
                name: text::weekday_name(l, *day).into(),
                shown: text::weekday_short(l, *day).into(),
                chosen: props.first == *day,
                press: {
                    let day = *day;
                    press(app, move |this, _, cx| this.set_first_weekday(day, cx))
                },
            })
            .collect(),
        true,
        true,
        cx,
    );

    let week = div()
        .px(px(MARGIN))
        .pt(px(BLOCK_GAP))
        .pb(px(PANEL_PAD))
        .child(
            div()
                .mb(px(CONTROL_GAP))
                .text_size(px(TEXT))
                .font_weight(FontWeight::SEMIBOLD)
                .child(text::week_preview(l)),
        )
        .child(
            div()
                .id("week")
                .h_flex()
                .h(px(WEEK_HEIGHT))
                .border_1()
                .border_color(rule)
                .children(props.week.iter().enumerate().map(|(i, day)| {
                    let short = text::weekday_short(l, day.weekday);
                    let name = format!("{short} {}", day.day);
                    div()
                        .id(("week-day", i))
                        .test_support()
                        .role(Role::Cell)
                        .aria_label(name)
                        .when(day.today, |this| this.aria_description(text::today(l)))
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .pl(px(CONTROL_GAP))
                        .pt(px(INLINE_GAP))
                        .text_size(px(TEXT_SECONDARY))
                        .when(i > 0, |this| this.border_l_1().border_color(rule))
                        .map(|this| {
                            if day.today {
                                this.bg(color(p.signal)).text_color(color(p.on_signal))
                            } else {
                                this
                            }
                        })
                        .child(short)
                        .child(
                            div()
                                .text_size(px(TEXT_SECTION))
                                .font_weight(FontWeight::BOLD)
                                .font_features(fonts::tnum())
                                .child(day.day.to_string()),
                        )
                })),
        );

    let content = div()
        .v_flex()
        .min_h_full()
        .child(
            div()
                .px(px(MARGIN))
                .pt(px(PANEL_PAD))
                .pb(px(BLOCK_GAP))
                .border_b_1()
                .border_color(rule)
                .child(
                    display_title()
                        .id("settings-title")
                        .test_support()
                        .role(Role::Heading)
                        .child(text::settings_title(l)),
                ),
        )
        .child(group(
            "group-device",
            text::group_device(l),
            text::group_device_note(l),
            p,
            lay,
            vec![
                row(
                    text::language_label(l),
                    text::language_description(l),
                    p,
                    lay.stacked_rows,
                    language,
                )
                .into_any_element(),
                row(
                    text::theme_label(l),
                    text::theme_description(l),
                    p,
                    lay.stacked_rows,
                    theme_choice,
                )
                .into_any_element(),
                row(
                    text::motion_label(l),
                    text::motion_description(l),
                    p,
                    lay.stacked_rows,
                    motion,
                )
                .into_any_element(),
            ],
        ))
        .child(group(
            "group-workspace",
            text::group_workspace(l),
            text::group_workspace_note(l),
            p,
            lay,
            vec![
                // Seven options never fit beside their label: always under it.
                row(
                    text::first_day_label(l),
                    text::first_day_description(l),
                    p,
                    true,
                    first_day,
                )
                .into_any_element(),
                week.into_any_element(),
                export_row(&props.export, app, window, cx, p, lay.stacked_rows, l),
            ],
        ))
        .child(
            grid_cell(p)
                .id("settings-grid")
                .test_support()
                .flex_1()
                .min_h(px(BLOCK_GAP)),
        );

    scrolling("settings", content).into_any_element()
}
