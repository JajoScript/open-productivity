// SPDX-License-Identifier: GPL-3.0-or-later

//! "Reschedule", beside the overdue tasks: a menu with today, tomorrow and another date from
//! the calendar. It only says which date was chosen.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::base::{POPUP_PRIORITY, Popup};
use gpui_kit::component::{IconName, StyledExt as _};
use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, AnyElement, App, Bounds, Context, Entity, FocusHandle, KeyDownEvent, MouseDownEvent,
    Pixels, Role, Subscription, TestSupportExt as _, Window, anchored, canvas, deferred, div,
    point, px,
};
use open_productivity_core::dates::Date;

use crate::components::controls::chip::Chip;
use crate::components::controls::menu::MenuItem;
use crate::components::date_picker::{DateField, DateSettings};
use crate::design::scale::*;
use crate::design::theme::{self, color};
use crate::design::transitions::{self, Transition};
use crate::text;

type OnPick = Rc<dyn Fn(Date, &mut Window, &mut App)>;

pub struct Reschedule {
    settings: DateSettings,
    open: bool,
    button: FocusHandle,
    /// Where the button was drawn: pressing it must not count as pressing outside.
    button_bounds: Rc<Cell<Bounds<Pixels>>>,
    menu: FocusHandle,
    /// Today, tomorrow and another date.
    items: [FocusHandle; 3],
    calendar: Entity<DateField>,
    on_pick: OnPick,
    /// The menu coming in or going.
    motion: Transition,
    _subscriptions: [Subscription; 2],
}

impl Reschedule {
    pub fn new(
        settings: DateSettings,
        on_pick: impl Fn(Date, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let on_pick: OnPick = Rc::new(on_pick);
        let button = cx.focus_handle().tab_stop(true);
        let button_bounds: Rc<Cell<Bounds<Pixels>>> = Rc::default();
        let calendar = cx.new(|cx| {
            let on_pick = on_pick.clone();
            DateField::for_button(
                settings,
                button.clone(),
                button_bounds.clone(),
                move |date, window, cx| on_pick(date, window, cx),
                window,
                cx,
            )
        });
        let menu = cx.focus_handle();
        // Tab or a click took the focus somewhere else: it stays there.
        let left = cx.on_focus_out(&menu, window, |this, _, window, cx| {
            // Also said when the window is left, with everything still in use.
            if window.is_window_active() && !this.pressing_button(window) {
                this.close_menu(cx);
            }
        });
        let changed = cx.observe(&calendar, |_, _, cx| cx.notify());
        Self {
            settings,
            open: false,
            button,
            button_bounds,
            menu,
            items: std::array::from_fn(|_| cx.focus_handle()),
            calendar,
            on_pick,
            motion: Transition::default(),
            _subscriptions: [left, changed],
        }
    }

    /// What was on its way is dropped: the list was left.
    pub fn forget_motion(&mut self) {
        self.motion = Transition::default();
    }

    /// The day changes at midnight, and the language and the week with the settings.
    pub fn set(&mut self, settings: DateSettings, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings == settings {
            return;
        }
        self.settings = settings;
        self.calendar
            .update(cx, |calendar, cx| calendar.set(settings, None, window, cx));
        cx.notify();
    }

    /// Whether the focus is on the button or in its menu.
    pub fn has_focus(&self, window: &Window, cx: &App) -> bool {
        self.button.is_focused(window) || self.menu.contains_focused(window, cx)
    }

    /// The menu or the calendar is showing.
    pub fn is_open(&self, cx: &App) -> bool {
        self.open || self.calendar.read(cx).is_open()
    }

    /// Closes what is open, without moving the focus.
    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.close_menu(cx);
        self.calendar.update(cx, |calendar, cx| calendar.close(cx));
    }

    fn close_menu(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.open) {
            cx.notify();
        }
    }

    fn pressing_button(&self, window: &Window) -> bool {
        !window.last_input_was_keyboard()
            && self.button_bounds.get().contains(&window.mouse_position())
    }

    fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open || self.calendar.read(cx).is_open() {
            self.close(cx);
            self.button.focus(window, cx);
        } else {
            self.open = true;
            self.items[0].focus(window, cx);
        }
        cx.notify();
    }

    fn pick(&mut self, date: Date, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        // Choosing may take the button away: nothing is left to come back to.
        self.forget_motion();
        self.button.focus(window, cx);
        let on_pick = self.on_pick.clone();
        window.defer(cx, move |window, cx| on_pick(date, window, cx));
    }

    fn choose_other(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        // The calendar comes in its place.
        self.forget_motion();
        self.calendar
            .update(cx, |calendar, cx| calendar.open_calendar(window, cx));
    }

    fn key_in_menu(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let count = self.items.len();
        let at = self.items.iter().position(|item| item.is_focused(window));
        let next = match event.keystroke.key.as_str() {
            "down" => at.map_or(0, |at| (at + 1) % count),
            "up" => at.map_or(count - 1, |at| (at + count - 1) % count),
            "home" => 0,
            "end" => count - 1,
            "escape" => {
                cx.stop_propagation();
                self.close_menu(cx);
                self.button.focus(window, cx);
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        self.items[next].focus(window, cx);
        cx.notify();
    }

    /// The menu, or without `open` the one that is leaving, only painted.
    fn menu(&self, open: Option<f32>, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::palette(cx);
        let l = self.settings.language;
        let view = cx.entity();
        let dated = |id: &'static str, label: &'static str, date: Date, at: usize| {
            let view = view.clone();
            MenuItem::new(id, label, self.items[at].clone(), move |window, cx| {
                view.update(cx, |this, cx| this.pick(date, window, cx))
            })
            .hint(text::date_short(l, date))
            .inert(open.is_none())
        };
        let today = self.settings.today;
        let other = {
            let view = view.clone();
            MenuItem::new(
                "reschedule-other",
                text::choose_other_date(l),
                self.items[2].clone(),
                move |window, cx| view.update(cx, |this, cx| this.choose_other(window, cx)),
            )
            .icon(IconName::Calendar)
            .ruled()
            .inert(open.is_none())
        };
        let menu = div()
            .w(px(MENU_WIDTH))
            .v_flex()
            .py(px(LABEL_GAP))
            .bg(color(p.sheet))
            .border_1()
            .border_color(color(p.ink))
            .child(dated("reschedule-today", text::today_shortcut(l), today, 0))
            .when_some(today.tomorrow().ok(), |this, tomorrow| {
                this.child(dated("reschedule-tomorrow", text::tomorrow(l), tomorrow, 1))
            })
            .child(other);
        let Some(open) = open else {
            return menu.into_any_element();
        };
        transitions::arrive(menu, open, 0., -transitions::SHIFT)
            .id("reschedule-menu")
            .test_support()
            .role(Role::Menu)
            .aria_label(text::reschedule(l))
            .track_focus(&self.menu)
            .on_key_down(cx.listener(Self::key_in_menu))
            .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, _, cx| {
                if !this.button_bounds.get().contains(&event.position) {
                    this.close_menu(cx);
                }
            }))
            .into_any_element()
    }
}

impl Render for Reschedule {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let l = self.settings.language;
        let choosing = self.calendar.read(cx).is_open();
        let view = cx.entity();
        let bounds = self.button_bounds.clone();
        let button = div()
            .relative()
            .flex_none()
            .child(
                Chip::new("reschedule", text::reschedule(l))
                    .focus(self.button.clone())
                    .expanded(self.open || choosing)
                    .on_press(move |window, cx| {
                        view.update(cx, |this, cx| this.toggle(window, cx))
                    }),
            )
            .child(
                canvas(move |drawn, _, _| bounds.set(drawn), |_, (), _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            );
        let open = self
            .motion
            .toward(self.open, transitions::CLOSE, window, cx);
        let leaving = (!self.open && !choosing && open > 0.).then(|| {
            let drawn = self.button_bounds.get();
            let corner = point(drawn.right(), drawn.bottom() + px(HAIR_GAP));
            let menu = self.menu(None, cx);
            let leaving = div()
                .debug_selector(|| "reschedule-menu-leaving".into())
                .child(transitions::arrive(
                    div().child(menu),
                    open,
                    0.,
                    -transitions::SHIFT,
                ));
            deferred(
                anchored()
                    .anchor(Anchor::TopRight)
                    .position(corner)
                    .snap_to_window_with_margin(px(MENU_MARGIN))
                    .child(leaving),
            )
            .with_priority(POPUP_PRIORITY)
        });
        let button = button.children(leaving);
        let menu = self.open.then(|| self.menu(Some(open), cx));
        let content = menu.or_else(|| choosing.then(|| self.calendar.clone().into_any_element()));
        Popup::new("reschedule-popup", button)
            .anchor(Anchor::TopRight)
            .offset(px(HAIR_GAP))
            .flex_none()
            .when_some(content, |this, content| this.content(content))
    }
}
