// SPDX-License-Identifier: GPL-3.0-or-later

//! The scale of the design: every size of text, height, space and width of the screens, named
//! by what it is for. The clock, the logotype and the figure of squares are the identity of
//! the application and are sized apart, in `layout`.

// Sizes of text.
pub const TEXT_VIEW_TITLE: f32 = 30.;
/// The title of a view where the window leaves less room for it.
pub const TEXT_VIEW_TITLE_COMPACT: f32 = 26.;
pub const TEXT_VIEW_TITLE_NARROW: f32 = 22.;
pub const TEXT_DETAIL_TITLE: f32 = 18.;
/// The date beside the clock.
pub const TEXT_DATE: f32 = 18.;
/// The number of a recent workspace.
pub const TEXT_NUMBER: f32 = 20.;
pub const TEXT_SECTION: f32 = 16.;
/// The sentence under the logotype, in a wide window and in a narrower one.
pub const TEXT_LEAD_LARGE: f32 = 18.;
pub const TEXT_LEAD: f32 = 16.;
/// Controls and rows.
pub const TEXT: f32 = 14.;
pub const TEXT_SECONDARY: f32 = 12.;
pub const TEXT_TITLE_BAR: f32 = 13.;

// Heights.
/// A line of the text of a step, the same written and being written, so its row does not
/// change of height.
pub const STEP_LINE: f32 = 20.;
pub const BUTTON_HEIGHT: f32 = 40.;
/// Fields and options.
pub const FIELD_HEIGHT: f32 = 34.;
pub const NAV_ITEM_HEIGHT: f32 = 34.;
/// The head of the sidebar and of the detail of a task.
pub const HEADER_HEIGHT: f32 = 44.;
/// A small action, such as the shortcuts of the calendar.
pub const CHIP_HEIGHT: f32 = 28.;
pub const DAY_HEIGHT: f32 = 32.;
pub const WEEKDAY_HEIGHT: f32 = 20.;
/// The preview of the week in the settings.
pub const WEEK_HEIGHT: f32 = 56.;

// Notices.
/// A line of the text of a notice. The icon, the actions and the button that closes it are
/// centered on the first one: `NOTICE_FIRST` is the height of the tallest of them.
pub const NOTICE_LINE: f32 = 20.;
pub const NOTICE_FIRST: f32 = CHIP_HEIGHT;
/// The widest the notice at the bottom gets.
pub const NOTICE_MAX_WIDTH: f32 = 560.;

// Squares.
/// A button with only an icon.
pub const ICON_BUTTON: f32 = 32.;
pub const ICON: f32 = 16.;
pub const ICON_SMALL: f32 = 12.;
/// The box of a task in its row and in its detail, and what can be pressed around the first.
pub const CHECK_ROW: f32 = 16.;
pub const CHECK_DETAIL: f32 = 18.;
pub const CHECK_TARGET: f32 = 32.;
/// The corner cut off the primary action.
pub const CUT: f32 = 10.;

// Spaces.
pub const HAIR_GAP: f32 = 2.;
pub const LABEL_GAP: f32 = 4.;
pub const INLINE_GAP: f32 = 6.;
pub const CONTROL_GAP: f32 = 8.;
/// Above and below the text of a row, and inside a field.
pub const ROW_PAD: f32 = 10.;
pub const ITEM_GAP: f32 = 12.;
pub const BLOCK_GAP: f32 = 16.;
pub const PANEL_PAD: f32 = 20.;
/// At the sides of the content of a screen.
pub const MARGIN: f32 = 28.;
pub const MARGIN_NARROW: f32 = 16.;

// Widths.
pub const NAV_WIDTH: f32 = 184.;
pub const NAV_COLLAPSED: f32 = 50.;
/// A menu of the actions on a group.
pub const GROUP_MENU_WIDTH: f32 = 250.;
/// The button that shows the subgroups, and the small ones of a group.
pub const CHEVRON_WIDTH: f32 = 16.;
pub const SMALL_BUTTON: f32 = 24.;
/// Where a group starts in the panel, before its chevron, and how much deeper a subgroup.
pub const GROUP_INDENT: f32 = 14.;
pub const SUBGROUP_INDENT: f32 = 16.;
/// The list of where a task can be moved, and the most its options take before they scroll.
pub const PICKER_WIDTH: f32 = 320.;
pub const PICKER_LIST_HEIGHT: f32 = 200.;
/// The copy of a row that follows the pointer while it is dragged.
pub const DRAG_COPY_WIDTH: f32 = 240.;
/// A menu of dates, wide enough for a day and its date.
/// Kept between a menu and the edge of the window.
pub const MENU_MARGIN: f32 = 8.;
pub const MENU_WIDTH: f32 = 220.;
/// The panel of the tasks beside their list, and over it where there is no room for both.
pub const PANEL_WIDTH: f32 = 200.;
pub const PANEL_OVERLAY_WIDTH: f32 = 240.;
/// The least a list of tasks takes with something beside it.
pub const LIST_MIN_WIDTH: f32 = 440.;
/// The least a column of a day takes in the week view.
pub const WEEK_DAY_MIN_WIDTH: f32 = 150.;
/// The detail of a task when it sits beside the list.
pub const DETAIL_WIDTH: f32 = 360.;
pub const TIME_WIDTH: f32 = 100.;
/// The number of days, weeks, months or years a rule counts.
pub const REPEAT_NUMBER_WIDTH: f32 = 84.;
/// The most a menu of the detail takes before it scrolls.
pub const REPEAT_MENU_HEIGHT: f32 = 240.;
pub const CALENDAR_WIDTH: f32 = 280.;
/// One option of a segmented control.
pub const SEGMENT_WIDTH: f32 = 96.;
/// A segment of the views of a list, with its icon: "Eisenhower" fits in it.
pub const VIEW_SEGMENT_WIDTH: f32 = 114.;
/// Room the title of a list keeps beside its views: "Programadas" whole.
pub const VIEW_TITLE_WIDTH: f32 = 264.;
/// An action of the welcome, and the narrowest it gets beside the other one.
pub const ACTION_WIDTH: f32 = 216.;
pub const ACTION_WIDTH_MIN: f32 = 168.;
/// An action of the screens that stand in for a workspace.
pub const ACTION_WIDTH_SHORT: f32 = 180.;
pub const NUMBER_WIDTH: f32 = 36.;
/// The cell with the title of a group of settings, and the text of one of them.
pub const GROUP_WIDTH: f32 = 220.;
pub const SETTING_TEXT_WIDTH: f32 = 260.;
/// The longest lines of each kind of text.
pub const LEAD_WIDTH: f32 = 420.;
pub const NOTE_WIDTH: f32 = 400.;
pub const PARAGRAPH_WIDTH: f32 = 600.;
/// The card that says what a list has to say, and the one of the wait.
pub const CARD_WIDTH: f32 = 360.;
pub const DIALOG_WIDTH: f32 = 440.;
/// The box to write a task in one line, and how far from the top of the window it sits.
pub const QUICK_WIDTH: f32 = 560.;
pub const QUICK_TOP: f32 = 76.;
/// The results of a search: a row with the task only, one with where it matched, and the
/// heading of pending and of completed.
pub const SEARCH_ROW: f32 = 36.;
pub const SEARCH_ROW_TALL: f32 = 56.;
pub const SEARCH_HEADING: f32 = 28.;
/// The most the results take before they scroll.
pub const SEARCH_LIST_HEIGHT: f32 = 320.;
/// The line under a search that says what Enter does.
pub const SEARCH_FOOTER: f32 = 40.;

// Widgets of Home.
/// The big number of a widget, and where the window leaves less room for it.
pub const TEXT_WIDGET_NUMBER: f32 = 64.;
pub const TEXT_WIDGET_NUMBER_NARROW: f32 = 48.;
/// Room for the label of a row of squares, and for its count.
pub const CHART_LABEL_WIDTH: f32 = 116.;
pub const CHART_COUNT_WIDTH: f32 = 32.;
/// Height of a row of the chart of rows, and of the labels under the columns.
pub const CHART_ROW: f32 = 35.;
pub const CHART_AXIS: f32 = 24.;
