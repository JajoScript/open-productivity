// SPDX-License-Identifier: GPL-3.0-or-later

//! Rules and data for Open Productivity. No UI dependencies: every path is a parameter.

mod database;
mod fsutil;
mod preferences;
mod workspace;

pub use database::{DatabaseError, get_setting, open_database, set_setting};
pub use preferences::Preferences;
pub use rusqlite::Connection;
pub use workspace::{Workspace, WorkspaceError};
