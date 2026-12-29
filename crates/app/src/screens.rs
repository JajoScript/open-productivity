// SPDX-License-Identifier: GPL-3.0-or-later

//! What each screen shows and does: the welcome, the conflict, home, settings, the sidebar,
//! the quick-add box and everything about the tasks. They are drawn by `AppView`, which
//! decides which one is on.

pub(crate) mod conflict;
pub(crate) mod home;
pub(crate) mod layout;
pub(crate) mod notices;
pub(crate) mod palette;
pub(crate) mod quick_add;
pub(crate) mod search;
pub(crate) mod settings;
pub(crate) mod sidebar;
pub(crate) mod tasks;
pub(crate) mod welcome;
