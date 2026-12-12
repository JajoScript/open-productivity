// SPDX-License-Identifier: GPL-3.0-or-later

use gpui_kit::component::{
    ActiveTheme as _, Selectable as _, StyledExt as _,
    button::{Button, ButtonGroup},
    radio::{Radio, RadioGroup},
    scroll::ScrollableElement as _,
};
use gpui_kit::prelude::*;
use gpui_kit::{Context, TestSupportExt as _, div, px};

use open_productivity_core::{Language, ThemePreference, Weekday};

use super::AppView;
use crate::text;

impl AppView {
    pub(super) fn settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let l = self.session.language();
        let border = cx.theme().border;
        let muted = cx.theme().muted_foreground;

        let group = |id: &'static str, title: &'static str, note: &'static str| {
            div()
                .id(id)
                .test_support()
                .v_flex()
                .gap_4()
                .p_4()
                .border_1()
                .border_color(border)
                .rounded(cx.theme().radius)
                .child(
                    div()
                        .v_flex()
                        .gap_1()
                        .child(div().text_lg().font_semibold().child(title))
                        .child(div().text_sm().text_color(muted).child(note)),
                )
        };
        let option = |label: &'static str, description: &'static str| {
            div()
                .v_flex()
                .gap_2()
                .child(div().font_medium().child(label))
                .child(div().text_sm().text_color(muted).child(description))
        };

        let language = ButtonGroup::new("language")
            .outline()
            .child(
                Button::new("language-system")
                    .label(text::system_option(l))
                    .selected(self.session.saved_language().is_none())
                    .on_click(
                        cx.listener(|this, _, window, cx| this.set_language(None, window, cx)),
                    ),
            )
            .children(Language::ALL.map(|language| {
                Button::new(match language {
                    Language::Es => "language-es",
                    Language::En => "language-en",
                })
                .label(text::language_name(language))
                .selected(self.session.saved_language() == Some(language))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_language(Some(language), window, cx)
                }))
            }));

        let themes = [
            (
                "theme-system",
                text::system_option(l),
                ThemePreference::System,
            ),
            ("theme-light", text::theme_light(l), ThemePreference::Light),
            ("theme-dark", text::theme_dark(l), ThemePreference::Dark),
        ];
        let theme =
            ButtonGroup::new("theme")
                .outline()
                .children(themes.map(|(id, label, preference)| {
                    Button::new(id)
                        .label(label)
                        .selected(self.session.theme() == preference)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.set_theme(preference, window, cx)
                        }))
                }));

        let first = self.session.first_weekday();
        let first_day = RadioGroup::horizontal("first-day")
            .selected_index(Weekday::ALL.iter().position(|d| *d == first))
            .children(Weekday::ALL.iter().map(|day| {
                Radio::new(("first-day", *day as usize)).label(text::weekday_name(l, *day))
            }))
            .on_click(cx.listener(|this, index: &usize, _, cx| {
                this.set_first_weekday(Weekday::ALL[*index], cx)
            }));

        let week = div().id("week").h_flex().gap_2().flex_wrap().children(
            first.week_from().into_iter().enumerate().map(|(i, day)| {
                let short = text::weekday_short(l, day);
                div()
                    .id(("week-day", i))
                    .test_support()
                    .aria_label(short)
                    .w(px(56.))
                    .py_2()
                    .text_center()
                    .text_sm()
                    .border_1()
                    .border_color(border)
                    .rounded(cx.theme().radius)
                    .child(short)
            }),
        );

        div()
            .id("settings")
            .test_support()
            .absolute()
            .size_full()
            .child(
                div()
                    .id("settings-scroll")
                    .size_full()
                    .overflow_y_scrollbar()
                    .child(
                        div()
                            .v_flex()
                            .gap_6()
                            .p_6()
                            .max_w(px(720.))
                            .child(
                                div()
                                    .text_2xl()
                                    .font_semibold()
                                    .child(text::settings_title(l)),
                            )
                            .child(
                                group(
                                    "group-device",
                                    text::group_device(l),
                                    text::group_device_note(l),
                                )
                                .child(
                                    option(text::language_label(l), text::language_description(l))
                                        .child(div().h_flex().child(language)),
                                )
                                .child(
                                    option(text::theme_label(l), text::theme_description(l))
                                        .child(div().h_flex().child(theme)),
                                ),
                            )
                            .child(
                                group(
                                    "group-workspace",
                                    text::group_workspace(l),
                                    text::group_workspace_note(l),
                                )
                                .child(
                                    option(
                                        text::first_day_label(l),
                                        text::first_day_description(l),
                                    )
                                    .child(first_day)
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(muted)
                                            .child(text::week_preview(l)),
                                    )
                                    .child(week),
                                ),
                            ),
                    ),
            )
    }
}
