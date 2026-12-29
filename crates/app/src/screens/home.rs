// SPDX-License-Identifier: GPL-3.0-or-later

use gpui_kit::StyleRefinement;
use gpui_kit::component::StyledExt as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, FontWeight, Role, TestSupportExt as _, WeakEntity, Window, div, px,
    relative,
};

use open_productivity_core::Language;

use crate::app::panel::show;
use crate::app::view::AppView;
use crate::components::controls::button::{Action, Kind};
use crate::components::parts::{breakable, grid_cell, headline, label_text, scrolling};
use crate::design::cells::day_axis_x;
use crate::design::fonts;
use crate::design::lettering::{self, Lettering};
use crate::design::scale::*;
use crate::design::theme::{self, color};
use crate::screens::layout::{self, AXIS_HEIGHT};
use crate::text;

/// The hours written under the day field.
pub const AXIS_HOURS: [u8; 6] = [6, 9, 12, 15, 18, 21];

/// The clock and the date, in the first cell of the top row.
#[derive(Clone, PartialEq)]
pub struct ClockProps {
    pub language: Language,
    pub time: String,
    pub weekday: String,
    pub date: String,
    /// The whole date in one phrase, for a screen reader.
    pub date_label: String,
    pub clock_h: f32,
    pub stacked: bool,
}

pub fn build_clock(
    props: &ClockProps,
    _: &WeakEntity<AppView>,
    _: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let p = theme::palette(cx);
    let rule = color(p.rule);
    let date = div()
        .id("date")
        .test_support()
        .aria_label(props.date_label.clone())
        .text_size(px(TEXT_DATE))
        .line_height(relative(1.2))
        .font_weight(FontWeight::SEMIBOLD)
        .child(props.weekday.clone())
        .child(div().child(props.date.clone()));
    div()
        .size_full()
        .when(!props.stacked, |this| this.border_r_1())
        .border_color(rule)
        // The sides are what the size of the clock is measured with.
        .px(px(layout::CLOCK_PAD_X))
        .pt(px(layout::CLOCK_PAD_TOP))
        .pb(px(layout::CLOCK_PAD_BOTTOM))
        .map(|this| {
            if props.stacked {
                this.h_flex().items_end().justify_between()
            } else {
                this.v_flex().justify_between()
            }
        })
        .child(div().id("clock").test_support().children(Lettering::new(
            &props.time,
            lettering::CLOCK,
            px(props.clock_h),
            color(p.ink),
            props.time.clone(),
        )))
        .child(date)
        .into_any_element()
}

/// The hours under the field, each on the edge of the column it belongs to.
#[derive(Clone, PartialEq)]
pub struct AxisProps {
    pub field_w: f32,
}

pub fn build_axis(
    props: &AxisProps,
    _: &WeakEntity<AppView>,
    _: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let p = theme::palette(cx);
    div()
        .relative()
        .size_full()
        .border_t_1()
        .border_color(color(p.rule))
        .text_size(px(TEXT_SECONDARY))
        .text_color(color(p.ink_soft))
        .children(AXIS_HOURS.map(|hour| {
            div()
                .id(("hour", usize::from(hour)))
                .test_support()
                .absolute()
                .top_0()
                .h_full()
                .left(px(day_axis_x(props.field_w, f32::from(hour))))
                .pl(px(INLINE_GAP))
                .flex()
                .items_center()
                .font_features(fonts::tnum())
                // The first hour sits on the border of the clock cell.
                .when(hour != AXIS_HOURS[0], |this| {
                    this.border_l_1().border_color(color(p.rule))
                })
                .child(format!("{hour:02}"))
        }))
        .into_any_element()
}

impl AppView {
    /// `w` × `h` is the area right of the sidebar.
    pub(crate) fn home_screen(
        &self,
        w: f32,
        h: f32,
        name: &str,
        root: &std::path::Path,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let l = self.session.language();
        let p = theme::palette(cx);
        let rule = color(p.rule);
        let lay = layout::home(w, h);

        let clock = show(
            &self.clock,
            StyleRefinement::default()
                .w(px(lay.clock_w))
                .h(px(lay.clock_cell_h))
                .flex_none(),
            window,
        );
        let field = div()
            .id("day-field")
            .test_support()
            .role(Role::Image)
            .aria_label(text::day_field_label(l))
            .flex_none()
            .w(px(lay.field_w))
            .h(px(lay.field_h))
            .child(self.field.clone());
        let axis = show(
            &self.axis,
            StyleRefinement::default()
                .w(px(lay.field_w))
                .h(px(AXIS_HEIGHT + 1.))
                .flex_none(),
            window,
        );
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
            .child(clock)
            .child(
                div()
                    .v_flex()
                    .flex_none()
                    .w(px(lay.field_w))
                    .child(field)
                    .child(axis),
            );

        let app = cx.weak_entity();
        let info = div()
            .id("workspace")
            .test_support()
            .flex_none()
            .v_flex()
            .gap(px(ROW_PAD))
            .bg(color(p.sheet))
            .px(px(MARGIN))
            .pt(px(PANEL_PAD))
            .pb(px(PANEL_PAD))
            .map(|this| match lay.info_w {
                Some(width) => this.w(px(width)).border_r_1().border_color(rule),
                None => this.w_full(),
            })
            .child(headline().id("workspace-title").child(name.to_string()))
            .child(
                div()
                    .v_flex()
                    .gap(px(HAIR_GAP))
                    .child(label_text(p).child(text::path_label(l)))
                    .child(
                        div()
                            .id("workspace-path")
                            .test_support()
                            .aria_label(root.display().to_string())
                            .text_size(px(TEXT))
                            .text_color(color(p.ink_soft))
                            .font_family(fonts::BODY)
                            .child(breakable(&root.display().to_string())),
                    ),
            )
            .child(div().flex_1().min_h(px(CONTROL_GAP)))
            .child(div().h_flex().child(
                Action::new("change", Kind::Secondary, text::change_workspace(l)).on_press(
                    move |_, cx| {
                        app.update(cx, |this, cx| this.leave_workspace(cx)).ok();
                    },
                ),
            ));
        let rest = grid_cell(p)
            .id("home-grid")
            .test_support()
            .flex_1()
            .min_w_0()
            .min_h(px(BLOCK_GAP));
        let below = div()
            .flex_1()
            .map(|this| {
                if lay.info_w.is_some() {
                    this.h_flex().child(info).child(rest)
                } else {
                    this.v_flex().child(info).child(rest)
                }
            })
            // After `h_flex`, which centers.
            .items_stretch();

        scrolling("home", div().v_flex().min_h_full().child(top).child(below)).into_any_element()
    }
}
