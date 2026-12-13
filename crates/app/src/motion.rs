// SPDX-License-Identifier: GPL-3.0-or-later

//! Whether the interface may move: the "Motion" preference, handed to GPUI's own flag that
//! everything that animates consults.

use gpui_kit::App;
use gpui_kit::base::{ReduceMotionPreference, set_reduce_motion_preference};
use open_productivity_core::MotionPreference;

/// Run at start and each time the preference changes. `Still` reduces motion whatever the
/// system says; `System` goes back to following it.
///
/// GPUI does not tell when the flag changes: whoever holds a moving view must `sync` it
/// after this call.
pub fn apply_motion(preference: MotionPreference, cx: &mut App) {
    let preference = match preference {
        MotionPreference::System => ReduceMotionPreference::System,
        MotionPreference::Still => ReduceMotionPreference::Reduce,
    };
    set_reduce_motion_preference(preference, cx);
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::TestAppContext;
    use gpui_kit::base::apply_system_reduce_motion;

    #[gpui_kit::test]
    fn still_reduces_motion_and_holds_against_the_system(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_reduce_motion(false);
            apply_motion(MotionPreference::Still, cx);
            assert!(cx.reduce_motion());
            // A later reading of the system, which says "allow", does not override it.
            apply_system_reduce_motion(cx);
            assert!(cx.reduce_motion());
        });
    }

    #[gpui_kit::test]
    fn system_releases_the_choice(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_motion(MotionPreference::Still, cx);
            assert!(cx.reduce_motion());
            apply_motion(MotionPreference::System, cx);
            // With no system reading in tests, the flag is kept; but it is no longer pinned,
            // so a flag set directly is respected again.
            cx.set_reduce_motion(false);
            assert!(!cx.reduce_motion());
            apply_motion(MotionPreference::Still, cx);
            assert!(cx.reduce_motion());
        });
    }
}
