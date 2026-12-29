// SPDX-License-Identifier: GPL-3.0-or-later

//! Pieces that several screens reuse and that know nothing of tasks: controls, fields and
//! the small parts of a layout. They only use `design` and `text`.

pub(crate) mod cell_field;
pub(crate) mod controls;
pub(crate) mod date_picker;
pub(crate) mod matching;
pub(crate) mod parts;
pub(crate) mod scene_view;
pub(crate) mod squares;
pub(crate) mod widget;
