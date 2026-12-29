// SPDX-License-Identifier: GPL-3.0-or-later

//! Where the slow work runs. The application sends it to a background thread; a test gives
//! its own, to make it slow in the clock of the test and to count what runs.

use std::rc::Rc;

use gpui_kit::{App, Task};

use crate::app::work::{
    ExportJob, OpenRequest, Opened, PublishJob, ResolveRequest, Resolved, open_job, resolve_job,
};

/// Starts a piece of work and gives the task that will end with its result.
pub type Starter<Request, Outcome> = Rc<dyn Fn(&App, Request) -> Task<Outcome>>;

#[derive(Clone)]
pub struct Work {
    pub open: Starter<OpenRequest, Opened>,
    pub resolve: Starter<ResolveRequest, Resolved>,
    pub publish: Starter<PublishJob, Result<(), String>>,
    pub export: Starter<ExportJob, Result<(), String>>,
}

impl Work {
    pub fn real() -> Work {
        Work {
            open: Rc::new(|cx, request| {
                cx.background_executor()
                    .spawn(async move { open_job(request) })
            }),
            resolve: Rc::new(|cx, request| {
                cx.background_executor()
                    .spawn(async move { resolve_job(request) })
            }),
            publish: Rc::new(|cx, job| cx.background_executor().spawn(async move { job.run() })),
            export: Rc::new(|cx, job| cx.background_executor().spawn(async move { job.run() })),
        }
    }
}
