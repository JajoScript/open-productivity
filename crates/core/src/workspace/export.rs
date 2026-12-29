// SPDX-License-Identifier: GPL-3.0-or-later

//! Saving the tasks file in the folder the person chose.

use std::io;
use std::path::Path;

use crate::domain::export::TasksExport;
use crate::fsutil::write_atomic;

impl TasksExport {
    /// Writes the whole file or nothing: an earlier file at `path` is replaced only once the
    /// new one is complete, and no temporary file is left behind on failure.
    pub fn write(&self, path: &Path) -> io::Result<()> {
        let mut text = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        text.push('\n');
        write_atomic(path, text.as_bytes())
    }
}
