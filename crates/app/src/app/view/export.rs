// SPDX-License-Identifier: GPL-3.0-or-later

//! Exporting the tasks from the settings: the system dialog, or a typed path where there is
//! none, and writing the file away from the window.

use std::path::{Path, PathBuf};

use gpui_kit::{Context, Window};

use super::AppView;
use crate::app::work::ExportJob;
use crate::state::cause::{Cause, parse_typed_path};
use crate::state::export::{Phase, export_file_name, export_folder};
use crate::text;

impl AppView {
    fn export_name(&self) -> Option<String> {
        let ws = self.session.workspace()?;
        Some(export_file_name(
            &ws.name,
            self.moment.date(),
            self.session.language(),
        ))
    }

    fn export_dir() -> PathBuf {
        export_folder(dirs::document_dir(), dirs::home_dir()).unwrap_or_default()
    }

    /// "Export…": the dialog of the system, or the typed path if it cannot be opened.
    pub(crate) fn start_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.export.busy() || self.export.field {
            return;
        }
        let Some(name) = self.export_name() else {
            return;
        };
        self.export.phase = Phase::Dialog;
        cx.notify();
        let picked = cx.prompt_for_new_path(&Self::export_dir(), Some(&name));
        let generation = self.export.generation;
        cx.spawn_in(window, async move |this, cx| {
            let result = match picked.await {
                Ok(Ok(path)) => Ok(path),
                Ok(Err(e)) => Err(e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            this.update_in(cx, |this, window, cx| {
                if this.export.generation == generation {
                    this.export_dialog_answered(result, window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// What the dialog said: a path, nobody (cancelled), or that it could not open.
    pub(crate) fn export_dialog_answered(
        &mut self,
        result: Result<Option<PathBuf>, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.export.phase = Phase::Idle;
        match result {
            // The system dialog already asked about replacing.
            Ok(Some(path)) => self.write_export(path, cx),
            Ok(None) => self.refocus_export_button(),
            Err(detail) => {
                eprintln!(
                    "{}: could not open the dialog to save: {detail}",
                    text::APP_TITLE
                );
                self.open_export_field(window, cx);
            }
        }
        cx.notify();
    }

    fn open_export_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.export_name() else {
            return;
        };
        let proposed = Self::export_dir().join(name);
        self.export_input.update(cx, |input, cx| {
            input.set_value(proposed.display().to_string(), window, cx)
        });
        self.export.field = true;
        self.export.replace = None;
        self.focus_export_field = true;
    }

    /// "Save" in the row, or Enter in the field.
    pub(crate) fn submit_export(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if !self.export.field || self.export.busy() {
            return;
        }
        let typed = self.export_input.read(cx).value();
        let path = match parse_typed_path(&typed, dirs::home_dir().as_deref()) {
            Ok(path) => path,
            Err(cause) => {
                let cause = match cause {
                    Cause::PathEmpty => Cause::ExportPathEmpty,
                    Cause::PathNotAbsolute(typed) => Cause::ExportPathNotAbsolute(typed),
                    other => other,
                };
                self.session.export_failed(cause);
                cx.notify();
                return;
            }
        };
        if path.is_dir() {
            self.session.export_failed(Cause::ExportIsFolder(path));
        } else if path.exists() && self.export.replace.as_deref() != Some(path.as_path()) {
            // There was no confirmation from the system: this is it.
            self.export.replace = Some(path);
        } else {
            self.write_export(path, cx);
        }
        cx.notify();
    }

    /// "Cancel" in the row, or Escape in the field.
    pub(crate) fn cancel_export(&mut self, cx: &mut Context<Self>) {
        if self.export.field && !self.export.busy() {
            self.export.field = false;
            self.export.replace = None;
            self.refocus_export_button();
            cx.notify();
        }
    }

    /// The field changed: a file that was named is not the one that will be replaced.
    pub(crate) fn export_field_changed(&mut self, cx: &mut Context<Self>) {
        if self.export.replace.take().is_some() {
            cx.notify();
        }
    }

    fn refocus_export_button(&self) {
        self.export_button_focus.set(true);
    }

    /// Reads everything now, and writes the file away from the window.
    fn write_export(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let now = (self.time)();
        let export = match self.session.read_export(&now) {
            Some(Ok(export)) => export,
            Some(Err(cause)) => {
                self.session.export_failed(cause);
                return;
            }
            None => return,
        };
        let count = export.count();
        self.export.phase = Phase::Writing;
        let generation = self.export.generation;
        let task = (self.work.export)(
            cx,
            ExportJob {
                export,
                path: path.clone(),
            },
        );
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.export_finished(generation, result, count, &path);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn export_finished(
        &mut self,
        generation: u64,
        result: Result<(), String>,
        count: usize,
        path: &Path,
    ) {
        // The row belongs to the workspace it started in; the notice is true anyway.
        let same = self.export.generation == generation;
        if same {
            self.export.phase = Phase::Idle;
        }
        match result {
            Ok(()) => {
                if same {
                    self.export.field = false;
                    self.export.replace = None;
                    self.refocus_export_button();
                }
                self.session.exported(count, path);
            }
            Err(detail) => {
                eprintln!("{}: could not write the tasks: {detail}", text::APP_TITLE);
                self.session.export_failed(Cause::ExportFailed(detail));
            }
        }
    }

    /// The window waits for the file before it closes.
    pub(crate) fn exporting_now(&self) -> bool {
        self.export.phase == Phase::Writing
    }
}
