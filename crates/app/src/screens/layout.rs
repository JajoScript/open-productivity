// SPDX-License-Identifier: GPL-3.0-or-later

//! Sizes and thresholds of the screens, as plain functions of the window. Nothing here
//! touches a window, so every threshold is tested with numbers.
//!
//! The rule is the same everywhere: the lettering, the clock and the fields shrink first,
//! then cells stack, and what still does not fit scrolls. The screens never clip.

use crate::components::squares;
use crate::design::cells::{PYTHON_COLUMNS, PYTHON_ROWS};
use crate::design::lettering::{self, CLOCK, LOGO, WORDMARK};
use crate::design::scale::*;

/// The title bar of the window.
pub const TITLE_BAR: f32 = 34.;
/// The row of hour labels under the day field.
pub const AXIS_HEIGHT: f32 = 24.;
/// The space around the clock. The digits are measured with the one at its sides.
pub const CLOCK_PAD_X: f32 = 24.;
pub const CLOCK_PAD_TOP: f32 = 20.;
pub const CLOCK_PAD_BOTTOM: f32 = 16.;
/// The least the cell of notices of the welcome takes under its actions.
pub const SIDE_MIN: f32 = 72.;
/// The "open" of the logotype is this much taller than "productivity".
const LOGO_PER_WORDMARK: f32 = 200. / 92.;
/// Space between the two words, in units of the wordmark height.
const WORDMARK_GAP: f32 = 34. / 92.;

pub fn nav_width(collapsed: bool) -> f32 {
    if collapsed { NAV_COLLAPSED } else { NAV_WIDTH }
}

/// The area the screens of a workspace get: what is right of the sidebar and below the title bar.
pub fn content(window_w: f32, window_h: f32, collapsed: bool) -> (f32, f32) {
    (
        (window_w - nav_width(collapsed)).max(0.),
        (window_h - TITLE_BAR).max(0.),
    )
}

fn ratio(text: &str, metrics: lettering::Metrics) -> f32 {
    lettering::layout(text, metrics).map_or(1., |shape| shape.width / shape.height)
}

/// Width over height of the lettering, which does not depend on its size.
fn logo_ratio() -> f32 {
    ratio("open", LOGO)
}
fn wordmark_ratio() -> f32 {
    ratio("productivity", WORDMARK)
}
fn clock_ratio() -> f32 {
    ratio("10:42", CLOCK)
}

/// Lines the sentence under the logotype takes, counted for the longer of its two
/// translations (about 100 characters) and letters 0.55 em wide, a little wider than Archivo.
fn body_lines(width: f32, body_px: f32) -> f32 {
    let per_line = (width.min(LEAD_WIDTH) / (body_px * 0.55)).floor().max(1.);
    (100. / per_line).ceil().max(2.)
}

/// Room the two actions of the welcome need side by side, with the margins of their cell.
const ACTIONS_WIDTH: f32 = 2. * MARGIN + 2. * ACTION_WIDTH + ROW_PAD;
/// Height of the face for each pixel of its width.
const FACE_RATIO: f32 = PYTHON_ROWS as f32 / PYTHON_COLUMNS as f32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Welcome {
    /// Logotype and face one over the other instead of side by side.
    pub stacked: bool,
    /// Width of the cell with the logotype and of the one with the actions.
    pub left_w: f32,
    /// Width of the cell with the face.
    pub face_cell_w: f32,
    /// Height of the cell with the logotype. Fixed, because the cell is a cached view and a
    /// cached view needs a size known before it is drawn; the text gets room for four lines.
    pub top_h: f32,
    /// Height of the cell with the face.
    pub face_cell_h: f32,
    /// Size of the face, which is wider than tall.
    pub face: f32,
    pub face_h: f32,
    pub logo_h: f32,
    pub wordmark_h: f32,
    pub body_px: f32,
    /// Low window: the two actions go side by side across the whole width, in a shorter
    /// row, so they are seen without scrolling.
    pub compact: bool,
    /// Height of the row with the actions.
    pub actions_h: f32,
    /// Room over the actions, which centers them: one row, or two where the cell is too
    /// narrow for both side by side.
    pub actions_pad: f32,
    /// Room over and under the logotype cell's content.
    pub pad_top: f32,
    pub pad_bottom: f32,
}

/// `w` × `h` is the area under the title bar. The welcome without recent workspaces.
pub fn welcome(w: f32, h: f32) -> Welcome {
    let stacked = w < 720.;
    let left_w = if stacked { w } else { (w * 0.5333).round() };
    let compact = !stacked && h < 640.;
    // Taller than its buttons need where there is room: the cell beside it, with the
    // notices and the typed path, has the same height, and the logotype keeps its size.
    let actions_h = if compact {
        70.
    } else if h >= 600. {
        186.
    } else {
        150.
    };
    // The line under the top row takes a pixel of the compact window's height.
    let top_h = if compact {
        (h - actions_h - 1.).max(200.)
    } else {
        (h - actions_h).max(330.)
    };
    let actions_rows = if !compact && left_w < ACTIONS_WIDTH {
        2. * BUTTON_HEIGHT + ROW_PAD
    } else {
        BUTTON_HEIGHT
    };
    let (pad_top, pad_bottom) = if compact { (28., 24.) } else { (56., 40.) };
    let face_cell_w = if stacked { w } else { w - left_w };
    let body_px = if w >= 1000. {
        TEXT_LEAD_LARGE
    } else {
        TEXT_LEAD
    };

    // The logotype is measured as keeping 48 px before it and 24 after, keeps 56 above and
    // 40 below, and leaves room for the sentence at its widest translation.
    let avail_w = (left_w - 72.).max(0.);
    let text_h = body_lines(avail_w, body_px) * body_px * 1.32;
    let avail_h = (top_h - pad_top - pad_bottom - text_h - 24.).max(0.);
    let widest = (logo_ratio() * LOGO_PER_WORDMARK).max(wordmark_ratio());
    let tall = LOGO_PER_WORDMARK + WORDMARK_GAP + 1.;
    let wordmark_h = (avail_w / widest)
        .min(avail_h / tall)
        .clamp(28., 92.)
        .round();

    let face = if stacked {
        (w - 48.).min(300.)
    } else {
        ((top_h - 48.) / FACE_RATIO).min(face_cell_w - 48.)
    }
    .max(120.);
    let face_h = face * FACE_RATIO;
    Welcome {
        stacked,
        left_w,
        face_cell_w,
        top_h,
        face_cell_h: if stacked { face_h + 48. } else { top_h },
        face,
        face_h,
        logo_h: (wordmark_h * LOGO_PER_WORDMARK).round(),
        wordmark_h,
        body_px,
        compact,
        actions_h,
        actions_pad: (actions_h - actions_rows) / 2.,
        pad_top,
        pad_bottom,
    }
}

/// Height of a row of the recent workspaces with a one-line name, its line included.
pub const RECENT_ROW: f32 = 59.;
/// Height of the title over the list.
const RECENT_HEAD: f32 = 19.;
/// Characters of the sentence over the actions, in the longer of its translations.
const INTRO_CHARS: f32 = 57.;

/// The welcome when there are recent workspaces: the actions and the list at the left, the
/// logotype and the face at the right. Where that does not fit, the four go one over the
/// other, in that order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WelcomeRecent {
    pub stacked: bool,
    /// Width of the column with the actions and the list, and of the one with the logotype.
    pub left_w: f32,
    pub right_w: f32,
    /// Space at the sides of the left column.
    pub pad_x: f32,
    pub actions_pad_top: f32,
    pub actions_pad_bottom: f32,
    /// Between the sentence and the buttons.
    pub actions_gap: f32,
    pub button_w: f32,
    pub side_by_side: bool,
    /// Estimated height of the cell with the actions, its line included.
    pub actions_h: f32,
    pub list_pad_top: f32,
    pub list_pad_bottom: f32,
    /// Between the title and the list.
    pub list_gap: f32,
    /// The least the block of the list takes: its title and one row.
    pub recent_min_h: f32,
    /// Stacked, the most the rows take before they scroll; side by side they get what is left.
    pub list_max_h: Option<f32>,
    /// Height of the cell with the logotype, fixed because it is a cached view.
    pub top_h: f32,
    pub logo_pad_x: f32,
    pub logo_pad_top: f32,
    pub logo_pad_bottom: f32,
    pub logo_h: f32,
    pub wordmark_h: f32,
    pub body_px: f32,
    /// Height of the cell with the face; side by side it takes what the logotype leaves.
    pub face_cell_h: f32,
    pub face: f32,
    pub face_h: f32,
}

/// `w` × `h` is the area under the title bar.
pub fn welcome_recent(w: f32, h: f32) -> WelcomeRecent {
    let stacked = w < 720. || h < 520.;
    let low = h < 640.;
    let left_w = if stacked { w } else { (w * 0.48).round() };
    let right_w = if stacked { w } else { w - left_w };
    let pad_x = if left_w >= 560. {
        MARGIN
    } else {
        MARGIN_NARROW
    };
    // The line that separates the columns takes a pixel of the left one.
    let avail = (left_w - 2. * pad_x - if stacked { 0. } else { 1. }).max(0.);

    let half = ((avail - ROW_PAD) / 2.).floor();
    let side_by_side = half >= ACTION_WIDTH_MIN;
    let button_w = if side_by_side { half } else { avail }.min(ACTION_WIDTH);
    let buttons_h = if side_by_side {
        BUTTON_HEIGHT
    } else {
        2. * BUTTON_HEIGHT + ROW_PAD
    };
    let (actions_pad_top, actions_pad_bottom, actions_gap) = if low {
        (ITEM_GAP, ITEM_GAP, CONTROL_GAP)
    } else {
        (PANEL_PAD, PANEL_PAD, ITEM_GAP)
    };
    let intro_lines = (INTRO_CHARS / (avail / (TEXT * 0.6)).floor().max(1.)).ceil();
    let actions_h =
        actions_pad_top + intro_lines * 20. + actions_gap + buttons_h + actions_pad_bottom + 1.;

    let (list_pad_top, list_pad_bottom, list_gap) = if low {
        (ITEM_GAP, ITEM_GAP, CONTROL_GAP)
    } else {
        (PANEL_PAD, PANEL_PAD, ROW_PAD)
    };
    let around_rows = list_pad_top + RECENT_HEAD + list_gap + list_pad_bottom;
    let list_max_h = stacked.then(|| (h - actions_h - around_rows).max(RECENT_ROW));

    let (logo_pad_top, logo_pad_bottom) = if low { (24., 20.) } else { (40., 28.) };
    let logo_pad_x = if right_w >= 480. { 40. } else { 24. };
    let logo_avail = (right_w - 2. * logo_pad_x).max(0.);
    let widest = (logo_ratio() * LOGO_PER_WORDMARK).max(wordmark_ratio());
    let wordmark_h = (logo_avail / widest)
        .min(if low { 32. } else { 40. })
        .max(24.)
        .floor();
    let logo_h = (wordmark_h * LOGO_PER_WORDMARK).round();
    let body_px = TEXT;
    let top_h = logo_pad_top
        + logo_h
        + (wordmark_h * WORDMARK_GAP).round()
        + wordmark_h
        + ROW_PAD
        + body_lines(logo_avail.min(NOTE_WIDTH), body_px) * 20.
        + logo_pad_bottom;

    let face = if stacked {
        (w - 48.).min(240.)
    } else {
        (right_w - 48.)
            .min((h - top_h - 48.) / FACE_RATIO)
            .min(330.)
    }
    .max(120.)
    .floor();
    let face_h = face * FACE_RATIO;

    WelcomeRecent {
        stacked,
        left_w,
        right_w,
        pad_x,
        actions_pad_top,
        actions_pad_bottom,
        actions_gap,
        button_w,
        side_by_side,
        actions_h,
        list_pad_top,
        list_pad_bottom,
        list_gap,
        recent_min_h: around_rows + RECENT_ROW + 1.,
        list_max_h,
        top_h,
        logo_pad_x,
        logo_pad_top,
        logo_pad_bottom,
        logo_h,
        wordmark_h,
        body_px,
        face_cell_h: if stacked { face_h + 48. } else { h - top_h },
        face,
        face_h,
    }
}

/// Under this width the tasks use the small margins.
const TASKS_NARROW: f32 = 640.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tasks {
    pub pad_x: f32,
    pub head_pad_top: f32,
    pub head_pad_bottom: f32,
    pub title_px: f32,
    pub field_pad_y: f32,
    pub list_pad_top: f32,
    pub list_pad_bottom: f32,
    /// Whether the field has room to say that Enter adds.
    pub hint: bool,
}

/// Whether the panel of the tasks stays beside the list; else it opens over it. `w` is the
/// width right of the sidebar.
pub fn panel_fixed(w: f32) -> bool {
    w - PANEL_WIDTH >= LIST_MIN_WIDTH
}

/// Whether the detail of a task goes beside the list, with the panel; else it takes the
/// place of the list.
pub fn detail_beside(w: f32) -> bool {
    w - PANEL_WIDTH - DETAIL_WIDTH >= LIST_MIN_WIDTH
}

/// `w` is the width right of the sidebar.
pub fn tasks(w: f32) -> Tasks {
    if w < TASKS_NARROW {
        Tasks {
            pad_x: MARGIN_NARROW,
            head_pad_top: BLOCK_GAP,
            head_pad_bottom: ITEM_GAP,
            title_px: TEXT_VIEW_TITLE_COMPACT,
            field_pad_y: ROW_PAD,
            list_pad_top: ITEM_GAP,
            list_pad_bottom: BLOCK_GAP,
            hint: false,
        }
    } else {
        Tasks {
            pad_x: MARGIN,
            head_pad_top: PANEL_PAD,
            head_pad_bottom: BLOCK_GAP,
            title_px: TEXT_VIEW_TITLE,
            field_pad_y: ITEM_GAP,
            list_pad_top: ITEM_GAP,
            list_pad_bottom: PANEL_PAD,
            hint: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Home {
    /// Clock over the field, instead of beside it.
    pub stacked: bool,
    /// Width of the clock cell; the whole width when stacked.
    pub clock_w: f32,
    /// Height of the digits.
    pub clock_h: f32,
    /// Height of the clock cell.
    pub clock_cell_h: f32,
    /// Height of the top row, the axis included.
    pub top_h: f32,
    pub field_w: f32,
    pub field_h: f32,
}

/// `w` × `h` is the area right of the sidebar.
pub fn home(w: f32, h: f32) -> Home {
    let stacked = w < 480.;
    if stacked {
        let clock_h = ((w - 2. * CLOCK_PAD_X - 1.) / clock_ratio())
            .clamp(28., 64.)
            .floor();
        let field_h = 150.;
        return Home {
            stacked,
            clock_w: w,
            clock_h,
            clock_cell_h: CLOCK_PAD_TOP + clock_h + CLOCK_PAD_BOTTOM,
            top_h: CLOCK_PAD_TOP + clock_h + CLOCK_PAD_BOTTOM + 1. + field_h + AXIS_HEIGHT + 2.,
            field_w: w,
            field_h,
        };
    }
    let clock_w = (w * 0.301).clamp(216., 300.).round();
    // One pixel less than the room: the cell's own border takes it.
    let clock_h = ((clock_w - 2. * CLOCK_PAD_X - 1.) / clock_ratio())
        .min(92.)
        .floor();
    let top_h = if h >= 620. {
        246.
    } else {
        (h * 0.36).clamp(190., 246.).round()
    };
    Home {
        stacked,
        clock_w,
        clock_h,
        clock_cell_h: top_h,
        top_h,
        field_w: (w - clock_w - 1.).max(0.),
        field_h: top_h - AXIS_HEIGHT - 1.,
    }
}

/// The strip with the workspace, at the foot of Home, when its name and its button fit side
/// by side.
pub const HOME_FOOTER: f32 = 63.;
/// The grid left between the widgets and the strip, in a tall window: room for a notice
/// over the screen without pushing the strip out of sight.
const HOME_GRID: f32 = 56.;
/// The least height of a widget: under it the screen scrolls.
pub const WIDGET_MIN_H: f32 = 360.;
const WIDGET_MAX_H: f32 = 400.;
/// A line of the text under a number.
const TEXT_LINE_HEIGHT: f32 = 23.;
/// What a widget has besides its chart: its head, the number and the link, the gaps
/// between them and the space over and under.
const WIDGET_FIXED: f32 = 2. * PANEL_PAD + 20. + 32. + 3. * ITEM_GAP;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Widgets {
    /// One over the other instead of side by side.
    pub stacked: bool,
    pub pending_w: f32,
    pub overdue_w: f32,
    pub h: f32,
    /// Space at the sides of each.
    pub pad: f32,
    pub number_px: f32,
    /// The text of the pending widget goes under its number, in up to this many lines.
    pub text_below: bool,
    /// Squares a column of the days may have.
    pub columns: usize,
    /// Pixels a line of the rows has for its squares, and their "+n".
    pub row_room: f32,
    /// The date of the oldest overdue goes short, to stay beside the number.
    pub short: bool,
    /// The workspace and its button, one over the other.
    pub footer_stacked: bool,
}

/// `w` × `h` is the area right of the sidebar; `top_h` the height of the clock and the field.
pub fn widgets(w: f32, h: f32, top_h: f32) -> Widgets {
    let stacked = w < 500.;
    let (pending_w, overdue_w) = if stacked {
        (w, w)
    } else {
        let pending = if w >= 900. { w * 0.59 } else { w * 0.5 }.round();
        (pending, w - pending)
    };
    let narrow = pending_w.min(overdue_w) < 340.;
    let pad = if narrow { MARGIN_NARROW } else { MARGIN };
    let number_px = if narrow {
        TEXT_WIDGET_NUMBER_NARROW
    } else {
        TEXT_WIDGET_NUMBER
    };
    let h = if stacked {
        WIDGET_MIN_H
    } else {
        (h - top_h - HOME_FOOTER - HOME_GRID).clamp(WIDGET_MIN_H, WIDGET_MAX_H)
    };
    let text_below = pending_w - 2. * pad < 400.;
    // Three lines of text: the two it has and one more where a count is long.
    let text_h = if text_below {
        LABEL_GAP + 3. * TEXT_LINE_HEIGHT
    } else {
        0.
    };
    let room = h - WIDGET_FIXED - number_px - text_h - squares::COLUMNS_FIXED;
    Widgets {
        stacked,
        pending_w,
        overdue_w,
        h,
        pad,
        number_px,
        text_below,
        columns: squares::fit(room),
        row_room: overdue_w - 2. * pad - CHART_LABEL_WIDTH - CHART_COUNT_WIDTH - 2. * CONTROL_GAP,
        short: overdue_w < 340.,
        footer_stacked: w < 560.,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// The title and note of a group over its rows, instead of beside them.
    pub stacked_groups: bool,
    /// A control under its label, instead of at the right.
    pub stacked_rows: bool,
    /// Width of the cell with the group's title.
    pub group_w: f32,
}

/// `w` is the width right of the sidebar.
pub fn settings(w: f32) -> Settings {
    let stacked_groups = w < 760.;
    let group_w = GROUP_WIDTH;
    let rows_w = if stacked_groups { w } else { w - group_w };
    Settings {
        stacked_groups,
        stacked_rows: rows_w < 700.,
        group_w,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Conflict {
    /// Space at the sides of every part of the screen.
    pub pad_x: f32,
    /// Space over and under the title and under the buttons of the foot.
    pub pad_y: f32,
    pub title_px: f32,
}

/// `w` × `h` is the area under the title bar. The screen has no sidebar. The versions are
/// what scrolls: the title and the way out stay where they are.
pub fn conflict(w: f32, h: f32) -> Conflict {
    let low = h < 560.;
    Conflict {
        pad_x: if w >= 900. { MARGIN } else { MARGIN_NARROW },
        pad_y: if low { ITEM_GAP } else { PANEL_PAD },
        title_px: if w >= 900. {
            TEXT_VIEW_TITLE
        } else if w >= 640. {
            TEXT_VIEW_TITLE_COMPACT
        } else {
            TEXT_VIEW_TITLE_NARROW
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tasks_have_small_margins_and_no_hint_when_narrow() {
        let wide = tasks(996.);
        assert_eq!((wide.pad_x, wide.title_px, wide.hint), (28., 30., true));
        // 560 px of window with the sidebar collapsed, as in the design.
        let narrow = tasks(content(560., 760., true).0);
        assert_eq!(
            (narrow.pad_x, narrow.title_px, narrow.hint),
            (16., 26., false)
        );
        assert_eq!(tasks(TASKS_NARROW - 1.).pad_x, 16.);
        assert_eq!(tasks(TASKS_NARROW).pad_x, 28.);
    }

    #[test]
    fn the_panel_and_then_the_detail_go_beside_the_list_as_it_keeps_its_width() {
        assert!(!panel_fixed(639.));
        assert!(panel_fixed(640.));
        assert!(!detail_beside(999.));
        assert!(detail_beside(1000.));
        assert!(detail_beside(content(1200., 760., false).0));
        assert!(panel_fixed(content(800., 600., true).0));
        assert!(!panel_fixed(content(800., 600., false).0));
        assert!(!panel_fixed(content(720., 480., false).0));
    }

    /// The sizes the application has to work at, as window sizes, and the sidebar states.
    const WINDOWS: [(f32, f32); 3] = [(1200., 760.), (800., 600.), (720., 480.)];

    fn areas() -> Vec<(f32, f32)> {
        WINDOWS
            .iter()
            .flat_map(|(w, h)| {
                [false, true]
                    .into_iter()
                    .map(move |collapsed| content(*w, *h, collapsed))
            })
            .collect()
    }

    #[test]
    fn the_content_is_what_the_title_bar_and_the_sidebar_leave() {
        assert_eq!(content(1200., 760., false), (1016., 726.));
        assert_eq!(content(1200., 760., true), (1150., 726.));
        assert_eq!(content(100., 20., false), (0., 0.));
    }

    #[test]
    fn at_the_approved_size_the_numbers_are_the_ones_of_the_drawing() {
        let w = welcome(1200., 726.);
        assert!(!w.stacked);
        assert_eq!((w.left_w, w.top_h, w.body_px), (640., 540., 18.));
        assert_eq!((w.wordmark_h, w.logo_h), (92., 200.));
        // Ten pixels for each of the squares, as it was approved.
        assert_eq!((w.face / PYTHON_COLUMNS as f32).floor(), 10.);
        assert!(w.face <= w.face_cell_w - 48. && w.face_h <= w.top_h - 48.);

        let h = home(1016., 726.);
        assert!(!h.stacked);
        assert_eq!((h.clock_w, h.top_h), (300., 246.));
        // Every digit is as wide as the widest, so the clock is a little wider than the drawing's.
        assert_eq!(h.clock_h, ((300. - 49.) / clock_ratio()).floor());
        assert!((h.field_w - 715.).abs() <= 1., "{}", h.field_w);
        assert_eq!(h.field_h, 221.);

        let s = settings(1016.);
        assert!(!s.stacked_groups && !s.stacked_rows);
    }

    #[test]
    fn the_lettering_shrinks_with_the_window_and_never_overflows_its_cell() {
        for w in [1200., 1000., 900., 800., 720., 640.] {
            let welcome = welcome(w, 566.);
            let avail = welcome.left_w - 72.;
            let logo_w = welcome.logo_h * logo_ratio();
            let word_w = welcome.wordmark_h * wordmark_ratio();
            // Allowed to touch the floor of 28 only when nothing smaller exists.
            if welcome.wordmark_h > 28. {
                assert!(
                    logo_w <= avail + 1. && word_w <= avail + 1.,
                    "{w}: {logo_w} {word_w} {avail}"
                );
            }
            // Smaller text (below 1000) leaves more room, so it is not monotonic; it stays
            // within the sizes of the design.
            assert!((28.0..=92.).contains(&welcome.wordmark_h), "{w}");
            assert!(welcome.face >= 120.);
        }
    }

    #[test]
    fn the_welcome_stacks_only_below_720() {
        assert!(!welcome(720., 446.).stacked);
        assert!(welcome(719., 446.).stacked);
        let narrow = welcome(600., 600.);
        assert_eq!((narrow.left_w, narrow.face_cell_w), (600., 600.));
        assert!(narrow.face <= 300.);
    }

    /// Areas under the title bar: wide, low, narrow and the smallest window.
    const RECENT_AREAS: [(f32, f32); 9] = [
        (1200., 726.),
        (1200., 566.),
        (1200., 486.),
        (900., 620.),
        (800., 566.),
        (720., 520.),
        (720., 446.),
        (600., 466.),
        (480., 766.),
    ];

    #[test]
    fn with_recent_workspaces_the_approved_size_is_the_one_of_the_drawing() {
        let w = welcome_recent(1200., 726.);
        assert!(!w.stacked);
        assert_eq!((w.left_w, w.right_w, w.pad_x), (576., 624., 28.));
        assert!(w.side_by_side);
        assert_eq!(w.button_w, 216.);
        assert_eq!((w.wordmark_h, w.face), (40., 330.));
        assert_eq!(w.list_max_h, None);
    }

    #[test]
    fn with_recent_workspaces_narrow_or_low_windows_stack() {
        assert!(!welcome_recent(720., 520.).stacked);
        assert!(welcome_recent(719., 726.).stacked);
        assert!(welcome_recent(1200., 519.).stacked);
    }

    #[test]
    fn with_recent_workspaces_everything_fits_its_cell_and_a_row_is_seen() {
        for (w, h) in RECENT_AREAS {
            let l = welcome_recent(w, h);
            let what = format!("{w}x{h}: {l:?}");
            let avail = l.left_w - 2. * l.pad_x;
            let buttons = if l.side_by_side {
                2. * l.button_w + ROW_PAD
            } else {
                l.button_w
            };
            assert!(buttons <= avail, "{what}");
            assert!(l.button_w >= ACTION_WIDTH_MIN, "{what}");
            // The title and one row are on the first screen, under the actions.
            assert!(l.actions_h + l.recent_min_h <= h, "{what}");
            if let Some(max) = l.list_max_h {
                assert!(max >= RECENT_ROW, "{what}");
            }
            let logo_avail = l.right_w - 2. * l.logo_pad_x;
            assert!(l.logo_h * logo_ratio() <= logo_avail + 1., "{what}");
            assert!(l.wordmark_h * wordmark_ratio() <= logo_avail + 1., "{what}");
            assert!(l.face <= l.right_w - 48., "{what}");
            if !l.stacked {
                assert!(l.face_h + 48. <= l.face_cell_h, "{what}");
                assert!(l.left_w + l.right_w <= w, "{what}");
            }
        }
    }

    #[test]
    fn at_every_size_the_clock_and_the_field_share_the_row_without_overflow() {
        for (w, h) in areas() {
            let home = home(w, h);
            if home.stacked {
                assert_eq!(home.clock_w, w);
                assert_eq!(home.field_w, w);
            } else {
                assert!(home.clock_w + 1. + home.field_w <= w + 0.5, "{w}");
                assert!(home.field_w >= 280., "{w}: {}", home.field_w);
            }
            // The digits fit their cell with its 24 px of padding on both sides.
            assert!(
                home.clock_h * clock_ratio() <= home.clock_w - 48. + 1.,
                "{w}"
            );
            assert!(home.clock_h >= 28.);
            assert!(home.field_h >= 100., "{w}x{h}: {}", home.field_h);
        }
    }

    #[test]
    fn home_stacks_below_480_wide() {
        assert!(!home(480., 446.).stacked);
        let stacked = home(479., 446.);
        assert!(stacked.stacked);
        assert_eq!(stacked.clock_w, 479.);
        assert!(stacked.top_h > stacked.field_h);
    }

    #[test]
    fn the_top_row_shortens_with_the_window_but_not_below_what_the_clock_needs() {
        let tall = home(1016., 726.);
        let low = home(516., 446.);
        assert!(low.top_h < tall.top_h);
        // Padding, digits, gap and the two lines of the date.
        assert!(
            low.top_h >= CLOCK_PAD_TOP + low.clock_h + 12. + 44. + CLOCK_PAD_BOTTOM,
            "{low:?}"
        );
        assert_eq!(home(996., 620.).top_h, 246.);
        assert!(home(996., 619.).top_h < 246.);
    }

    #[test]
    fn the_settings_stack_when_the_rows_get_too_narrow() {
        let wide = settings(996.);
        assert!(!wide.stacked_groups && !wide.stacked_rows);
        // Groups stack first: 759 wide cannot hold the title cell and the rows beside it.
        let mid = settings(759.);
        assert!(mid.stacked_groups && !mid.stacked_rows);
        // The rows are the whole width then, and a control beside its label needs 700.
        assert!(!settings(700.).stacked_rows);
        assert!(settings(699.).stacked_rows);
        // Not stacked, a control still fits beside its label at 760.
        assert!(!settings(760.).stacked_groups);
        assert!(settings(760.).stacked_rows);
        assert!(!settings(920.).stacked_rows);
        assert!(settings(919.).stacked_rows);
        // The three-option control, with the row's padding, fits at the narrowest size the
        // window has.
        let narrowest = areas().iter().map(|(w, _)| *w).fold(f32::MAX, f32::min);
        assert!(narrowest - 2. * MARGIN >= 3. * SEGMENT_WIDTH, "{narrowest}");
    }

    #[test]
    fn widgets_sit_side_by_side_from_500_and_stack_below() {
        let wide = widgets(1016., 726., home(1016., 726.).top_h);
        assert!(!wide.stacked && !wide.text_below);
        assert_eq!(wide.pending_w + wide.overdue_w, 1016.);
        assert_eq!(wide.h, 361.);
        assert!(wide.columns >= 6, "{}", wide.columns);
        let small = widgets(536., 446., home(536., 446.).top_h);
        assert!(!small.stacked && small.text_below && small.short);
        assert_eq!(small.h, WIDGET_MIN_H, "what does not fit scrolls");
        assert!(small.columns >= 2, "{}", small.columns);
        assert!(small.row_room >= 30., "{}", small.row_room);
        let narrow = widgets(499., 600., home(499., 600.).top_h);
        assert!(narrow.stacked);
        assert_eq!((narrow.pending_w, narrow.overdue_w), (499., 499.));
    }

    #[test]
    fn the_widgets_never_need_more_than_the_height_they_are_given() {
        for w in (480..1400).step_by(20) {
            for h in (400..900).step_by(50) {
                let (w, h) = (w as f32, h as f32);
                let lay = widgets(w, h, home(w, h).top_h);
                assert!((WIDGET_MIN_H..=WIDGET_MAX_H).contains(&lay.h), "{w}x{h}");
                // The chart of columns, the text and the rest add up to the height.
                let text = if lay.text_below {
                    LABEL_GAP + 3. * TEXT_LINE_HEIGHT
                } else {
                    0.
                };
                let used = WIDGET_FIXED
                    + lay.number_px
                    + text
                    + squares::COLUMNS_FIXED
                    + squares::fit(1000.).min(lay.columns) as f32 * 16.;
                assert!(used <= lay.h + 4., "{w}x{h}: {used} > {}", lay.h);
            }
        }
    }
}
