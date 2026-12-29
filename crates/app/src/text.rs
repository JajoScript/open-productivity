// SPDX-License-Identifier: GPL-3.0-or-later

//! Every user-facing string, in both languages. Each function takes the language and
//! must give both versions, so a missing translation does not compile.
//!
//! They are written by area, in the files of this folder, and used from here: `text::name`.

use open_productivity_core::Language;

mod board;
mod cause;
mod commands;
mod conflict;
mod dates;
mod empty;
mod groups;
mod home;
mod lists;
mod quick_add;
mod repeat;
mod search;
mod settings;
mod tasks;
#[cfg(test)]
mod tests;
mod welcome;

pub use self::board::*;
pub use self::cause::*;
pub use self::commands::*;
pub use self::conflict::*;
pub use self::dates::*;
pub use self::empty::*;
pub use self::groups::*;
pub use self::home::*;
pub use self::lists::*;
pub use self::quick_add::*;
pub use self::repeat::*;
pub use self::search::*;
pub use self::settings::*;
pub use self::tasks::*;
pub use self::welcome::*;

pub const APP_TITLE: &str = "Open Productivity";

fn pick(l: Language, es: &'static str, en: &'static str) -> &'static str {
    match l {
        Language::Es => es,
        Language::En => en,
    }
}

fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}
