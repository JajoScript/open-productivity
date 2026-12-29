// SPDX-License-Identifier: GPL-3.0-or-later

//! The workspace folder, this computer, and the preferences saved beside the data.

mod device;
mod export;
mod folder;
mod preferences;

pub use device::{Device, this_device};
pub use folder::{Workspace, WorkspaceError};
pub use preferences::{MotionPreference, Preferences, RecentWorkspace, TaskView, ThemePreference};
