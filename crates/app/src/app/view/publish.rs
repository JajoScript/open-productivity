// SPDX-License-Identifier: GPL-3.0-or-later

//! Publishing the changes to the folder, and what the window waits for when it is closed.

use std::time::Duration;

use gpui_kit::{Context, Window};

use super::AppView;
use crate::text;

/// How long after the last change the copy in the folder is updated.
pub(super) const PUBLISH_DELAY: Duration = Duration::from_secs(3);

/// The most the window waits for a publication when it is closed.
const CLOSE_WAIT: Duration = Duration::from_secs(5);

/// How often that wait looks at whether the publication has ended.
const CLOSE_POLL: Duration = Duration::from_millis(50);

impl AppView {
    /// Something of the workspace changed: the copy in the folder is updated once things
    /// are quiet for a moment.
    pub(crate) fn changed(&mut self, cx: &mut Context<Self>) {
        if !self.session.is_dirty() {
            return;
        }
        self.debounce = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PUBLISH_DELAY).await;
            this.update(cx, |this, cx| this.publish_now(cx)).ok();
        }));
    }

    /// Asks for the publication of whatever is pending and starts it if it is its turn.
    pub(super) fn publish_now(&mut self, cx: &mut Context<Self>) {
        self.debounce = None;
        if let Some(job) = self.session.take_publish_job() {
            self.publishing.request(job);
        }
        self.pump_publish(cx);
    }

    /// One publication at a time, in the whole application.
    fn pump_publish(&mut self, cx: &mut Context<Self>) {
        let Some(job) = self.publishing.next() else {
            return;
        };
        let work = (self.work.publish)(cx, job);
        cx.spawn(async move |this, cx| {
            let result = work.await;
            this.update(cx, |this, cx| this.publish_finished(result, cx))
                .ok();
        })
        .detach();
    }

    fn publish_finished(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        self.publishing.finished(result.is_ok());
        match result {
            Ok(()) => self.session.publish_succeeded(),
            Err(detail) => {
                eprintln!("{}: could not publish the copy: {detail}", text::APP_TITLE);
                self.session.publish_failed();
            }
        }
        cx.notify();
        self.pump_publish(cx);
    }

    /// The window was asked to close. `true` if it can, now. With something to publish (or
    /// that failed earlier: one more attempt) it waits for it, at most `CLOSE_WAIT`, and
    /// closes by itself: what is left is found the next time the workspace is opened.
    pub fn request_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.closing.is_some() {
            return false;
        }
        // What is written in the detail and not saved yet.
        self.flush_detail(window, cx);
        self.publishing.retry_failed();
        self.publish_now(cx);
        if self.publishing.is_idle() && !self.exporting_now() {
            return true;
        }
        self.closing = Some(cx.spawn_in(window, async move |this, cx| {
            let polls = CLOSE_WAIT.as_millis() / CLOSE_POLL.as_millis();
            for _ in 0..polls {
                let idle = this
                    .read_with(cx, |this, _| {
                        this.publishing.is_idle() && !this.exporting_now()
                    })
                    .unwrap_or(true);
                if idle {
                    break;
                }
                cx.background_executor().timer(CLOSE_POLL).await;
            }
            this.update_in(cx, |_, window, _| window.remove_window())
                .ok();
        }));
        false
    }
}
