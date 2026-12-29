// SPDX-License-Identifier: GPL-3.0-or-later

//! Loading the versions that other computers publish, publishing this one, and the backups
//! and the lock around them.

mod arrival;
pub(in crate::storage) mod backup;
pub(super) mod lock;
mod publish;

pub use arrival::{Arrival, ArrivalStatus, CopyProblem, CopyProblemKind, Version};
pub use publish::publish;
