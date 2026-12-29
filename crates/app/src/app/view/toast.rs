// SPDX-License-Identifier: GPL-3.0-or-later

//! The notice at the bottom and Ctrl+Z: how long it stays, when it waits, where the focus goes
//! when it leaves, and what undoing does with the screen.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::Focusable as _;
use gpui_kit::component::input::Undo;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, FocusHandle, Task, Window, div, px};

use super::AppView;
use crate::design::scale::*;
use crate::design::theme::Palette;
use crate::design::transitions;
use crate::screens::notices::{self, Buttons};
use crate::state::undo::Toast;
use crate::state::{Screen, Section};

/// How long the notice at the bottom stays when nobody is looking at it.
pub(crate) const TOAST_TIME: Duration = Duration::from_secs(10);
/// How many notices of the top have a button that keeps its focus handle; there are never
/// near as many on screen.
const NOTICE_PLACES: usize = 8;
/// How often the time left is looked at. A pause is noticed within this.
const TOAST_TICK: Duration = Duration::from_millis(250);

/// What the field with the focus holds, for Ctrl+Z: the text is the field's, and one with
/// nothing leaves it to the window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum FieldText {
    /// No field has the focus.
    None,
    Empty,
    Text,
}

pub(crate) struct ToastState {
    /// Around the notice, to know whether the focus is in it.
    pub(crate) group: FocusHandle,
    pub(crate) undo: FocusHandle,
    pub(crate) close: FocusHandle,
    /// The buttons that close the notices of the top, one for each place.
    notice_close: [FocusHandle; NOTICE_PLACES],
    hover: bool,
    left: Duration,
    last: Option<Instant>,
    /// The notice that was last announced.
    seen: u64,
    timer: Option<Task<()>>,
    /// What leaves is painted from this.
    said: Option<Toast>,
}

impl ToastState {
    pub(crate) fn new(cx: &mut Context<AppView>) -> Self {
        Self {
            group: cx.focus_handle(),
            undo: cx.focus_handle().tab_stop(true),
            close: cx.focus_handle().tab_stop(true),
            notice_close: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            hover: false,
            left: TOAST_TIME,
            last: None,
            seen: 0,
            timer: None,
            said: None,
        }
    }
}

impl AppView {
    /// Looks at the notice at the bottom once for each frame: a new one is said and starts
    /// its time, and one that is gone with the focus in it hands the focus on.
    fn sync_toast(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Toast> {
        let toast = self.session.toast().cloned();
        let had_focus = self.toasts.group.contains_focused(window, cx);
        let undo_gone =
            self.toasts.undo.is_focused(window) && !toast.as_ref().is_some_and(|t| t.undo);
        if (toast.is_none() && had_focus) || undo_gone {
            self.focus_after_notice(window, cx);
        }
        match &toast {
            Some(toast) if toast.seq != self.toasts.seen => {
                self.toasts.seen = toast.seq;
                self.toasts.left = TOAST_TIME;
                self.toasts.last = Some(cx.background_executor().now());
                // Said once, in the live region: the notice itself does not take the focus.
                self.announcement = toast.notice.text(self.session.language()).into();
                self.start_toast_timer(window, cx);
            }
            Some(_) => {}
            None => self.toasts.hover = false,
        }
        toast
    }

    fn start_toast_timer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.toasts.timer = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(TOAST_TICK).await;
                let Ok(done) = this.update_in(cx, |this, window, cx| this.toast_tick(window, cx))
                else {
                    break;
                };
                if done {
                    break;
                }
            }
        }));
    }

    /// `true` when there is nothing more to wait for.
    fn toast_tick(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.session.toast().is_none() {
            return true;
        }
        let now = cx.background_executor().now();
        let elapsed = self
            .toasts
            .last
            .map_or(Duration::ZERO, |last| now.saturating_duration_since(last));
        self.toasts.last = Some(now);
        // Hovering, the focus in it, or a window that is not the one in use: it waits.
        let waiting = self.toasts.hover
            || self.toasts.group.contains_focused(window, cx)
            || !window.is_window_active();
        if !waiting {
            self.toasts.left = self.toasts.left.saturating_sub(elapsed);
        }
        if self.toasts.left.is_zero() {
            self.session.dismiss_toast();
            cx.notify();
            return true;
        }
        false
    }

    /// Where the focus goes when what had it is gone: the field of the tasks, or nowhere in
    /// particular where there is none.
    fn focus_after_notice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.session.section, Section::Tasks(_)) {
            self.focus_row(None, window, cx);
        } else {
            window.blur(cx);
        }
    }

    /// The buttons of the notice at the top that is in this place.
    fn notice_buttons(&self, index: usize, cx: &mut Context<Self>) -> Buttons {
        let close_focus = match self.toasts.notice_close.get(index) {
            Some(handle) => handle.clone(),
            None => cx.focus_handle().tab_stop(true),
        };
        let app = cx.weak_entity();
        Buttons {
            close: Rc::new(move |_, cx| {
                app.update(cx, |this, cx| {
                    this.session.dismiss_notice(index);
                    cx.notify();
                })
                .ok();
            }),
            close_focus,
            undo: None,
        }
    }

    /// A notice of the top that is gone with the focus on its button: the focus goes on.
    pub(super) fn rescue_notice_focus(
        &mut self,
        shown: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let lost = self
            .toasts
            .notice_close
            .iter()
            .skip(shown)
            .any(|handle| handle.is_focused(window));
        if lost {
            self.focus_after_notice(window, cx);
        }
    }

    /// The notices of the top, drawn with their buttons or, leaving, only painted.
    pub(crate) fn top_notices(
        &self,
        list: &[crate::state::notices::Notice],
        live: bool,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::Div> {
        let language = self.session.language();
        if live {
            let mut buttons = |index| self.notice_buttons(index, cx);
            notices::notices(list, language, p, Some(&mut buttons))
        } else {
            notices::notices(list, language, p, None)
        }
    }

    /// The notice at the bottom, floating over the content. `None` if there is none, and
    /// while it leaves it is only painted.
    pub(super) fn toast_layer(
        &mut self,
        p: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let toast = self.sync_toast(window, cx);
        let shown = toast.is_some();
        let t = self
            .motions
            .toast
            .toward(shown, transitions::CLOSE, window, cx);
        if shown {
            self.toasts.said = toast.clone();
        }
        let painted = if shown {
            toast
        } else if t > 0. {
            self.toasts.said.clone()
        } else {
            self.toasts.said = None;
            None
        }?;
        let language = self.session.language();
        let element = if shown {
            let app = cx.weak_entity();
            let close = {
                let app = app.clone();
                Rc::new(move |_: &mut Window, cx: &mut gpui_kit::App| {
                    app.update(cx, |this, cx| {
                        this.session.dismiss_toast();
                        cx.notify();
                    })
                    .ok();
                })
            };
            let undo = painted.undo.then(|| {
                let press: notices::OnPress = Rc::new(move |window, cx| {
                    app.update(cx, |this, cx| this.undo_last(true, window, cx))
                        .ok();
                });
                (press, self.toasts.undo.clone())
            });
            notices::toast(
                &painted,
                language,
                p,
                Some(Buttons {
                    close,
                    close_focus: self.toasts.close.clone(),
                    undo,
                }),
            )
        } else {
            notices::toast(&painted, language, p, None)
        };
        let zone = div()
            .id("toast-zone")
            .track_focus(&self.toasts.group)
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if this.toasts.hover != *hovered {
                    this.toasts.hover = *hovered;
                    cx.notify();
                }
            }))
            .w_full()
            .max_w(px(NOTICE_MAX_WIDTH))
            .child(element);
        let zone = transitions::arrive(zone, t, 0., transitions::SHIFT_PANEL);
        // It floats: nothing under it moves, and what is beside it can be pressed.
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(PANEL_PAD))
                .px(px(MARGIN_NARROW))
                .flex()
                .justify_center()
                .child(zone)
                .into_any_element(),
        )
    }
}

impl AppView {
    /// What a field of the window with the focus holds. Only those that are told apart:
    /// another field is taken to have text, which is the safe side.
    pub(crate) fn focused_field(&self, window: &Window, cx: &gpui_kit::App) -> FieldText {
        // The first frame has no tree of the one before to ask.
        let in_field = self.drawn
            && window
                .context_stack()
                .iter()
                .any(|context| context.contains("Input"));
        if !in_field {
            return FieldText::None;
        }
        let empty = if self.task_input.focus_handle(cx).is_focused(window) {
            Some(self.task_input.read(cx).value().is_empty())
        } else {
            self.detail_field_empty(window, cx)
        };
        match empty {
            Some(true) => FieldText::Empty,
            _ => FieldText::Text,
        }
    }

    /// A box that is open over the screen: what is behind does not take Ctrl+Z.
    pub(crate) fn box_open(&self, cx: &gpui_kit::App) -> bool {
        self.quick.open
            || self.palette.open
            || self.search.open
            || self.picker.open.is_some()
            || self.panel.menu.is_some()
            || self.is_deleting()
            || self.reschedule.read(cx).is_open(cx)
            || self.detail_calendar_open(cx)
    }

    /// Looks at the field with the focus, and does Ctrl+Z if it was asked for.
    pub(super) fn take_undo_request(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.field_text = self.focused_field(window, cx);
        if std::mem::take(&mut self.want_undo) && self.field_text != FieldText::Text {
            self.undo_last(false, window, cx);
        }
    }

    /// Ctrl+Z on its way to a field, before it gets there. With text, it goes on and is the
    /// field's; in one with nothing, it is the window's and the field does not go back over
    /// what it had written.
    pub(crate) fn undo_from_field(
        &mut self,
        _: &Undo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.focused_field(window, cx) == FieldText::Text || !self.can_undo_here(cx) {
            // An action that is handled stops where it is, unless it is let go.
            cx.propagate();
            return;
        }
        self.undo_last(false, window, cx);
    }

    fn can_undo_here(&self, cx: &gpui_kit::App) -> bool {
        matches!(self.session.screen, Screen::Workspace(_))
            && self.session.opening().is_none()
            && !self.box_open(cx)
    }

    /// Undoes the last action. `from_notice`: it is the button of the notice, which works
    /// while a box is open as well, for it is not behind anything.
    pub(crate) fn undo_last(
        &mut self,
        from_notice: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let allowed = if from_notice {
            matches!(self.session.screen, Screen::Workspace(_))
        } else {
            self.can_undo_here(cx)
        };
        if !allowed {
            return;
        }
        // What is being written in the detail is kept first: the task it is written in may
        // be the one that came from completing, which goes unless it was touched.
        self.flush_detail(window, cx);
        let now = (self.time)();
        let back = self.session.undo_last(&now);
        self.changed(cx);
        cx.notify();
        // The focus goes to the task that is back, if the list shows it.
        let shown = self.shown_rows();
        if let Some(id) = back
            .iter()
            .find(|id| shown.iter().any(|(_, other)| other == *id))
        {
            self.focus_row(Some(*id), window, cx);
        }
    }

    /// The window changed of state: the notice may have been waiting for it.
    pub(super) fn window_activity_changed(&mut self, cx: &mut Context<Self>) {
        if self.session.toast().is_some() {
            cx.notify();
        }
    }
}
