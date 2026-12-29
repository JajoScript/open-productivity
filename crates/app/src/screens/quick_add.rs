// SPDX-License-Identifier: GPL-3.0-or-later

//! The box to write a task in one line. Ctrl+N opens it over any screen of the workspace; it
//! shows how the line was understood, and creates the task where the person was, without
//! leaving it. The reading of the line is the core's (`quick_add::parse`); what is here is
//! the box, the list of groups for a `#`, and what the person can still take off.

mod draw;

use std::ops::Range;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, FocusHandle, ScrollHandle, SharedString, Subscription, Window,
};

use open_productivity_core::quick_add::{QuickTask, group_tag, matching_groups, parse};

use crate::app::view::AppView;
use crate::state::Section;
use crate::state::cause::Cause;
use crate::text::{self, Datum};

/// The parts of a line that can be taken off, in the order they are shown.
const ORDER: [Datum; 4] = [Datum::Repeat, Datum::Date, Datum::Time, Datum::Group];

const CLOCK_ICON: &[u8] = concat!(
    r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3">"#,
    r#"<circle cx="8" cy="8" r="6.5"/><path d="M8 4.5V8l2.5 1.5"/></svg>"#
)
.as_bytes();

/// What the box keeps while it is open, and the line while it is closed.
pub(crate) struct QuickState {
    pub open: bool,
    /// Ctrl+N asked for it: it opens on the next frame, which has the window.
    pub want_open: bool,
    input: Entity<InputState>,
    /// The line as the spans of `ignored` know it.
    text: String,
    /// What the person took off the reading of the line.
    ignored: Vec<Range<usize>>,
    /// The list of groups was closed with Esc, until the line changes.
    dismissed: bool,
    chosen: usize,
    list_scroll: ScrollHandle,
    body_scroll: ScrollHandle,
    /// What was created with Shift+Enter, and which time, so that the next one is told as new.
    created: Option<(u64, Cause)>,
    created_count: u64,
    /// The key that is going is the repetition of one that was already pressed.
    held: bool,
    /// What had the focus before the box opened.
    came_from: Option<FocusHandle>,
    pub new_task: FocusHandle,
    trap: FocusHandle,
    parts: [FocusHandle; 4],
    placeholder: SharedString,
    _subscriptions: [Subscription; 2],
}

impl QuickState {
    pub fn new(window: &mut Window, cx: &mut Context<AppView>, placeholder: &str) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder.to_string()));
        let events = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::Change => this.quick_changed(cx),
            InputEvent::PressEnter { shift, .. } => this.quick_enter(*shift, window, cx),
            _ => {}
        });
        // The cursor decides which word the list of groups is for.
        let watch = cx.observe(&input, |this, _, cx| {
            if this.quick.open {
                cx.notify();
            }
        });
        Self {
            open: false,
            want_open: false,
            input,
            text: String::new(),
            ignored: Vec::new(),
            dismissed: false,
            chosen: 0,
            list_scroll: ScrollHandle::default(),
            body_scroll: ScrollHandle::default(),
            created: None,
            created_count: 0,
            held: false,
            came_from: None,
            new_task: cx.focus_handle().tab_stop(true),
            trap: cx.focus_handle(),
            parts: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            placeholder: placeholder.to_string().into(),
            _subscriptions: [events, watch],
        }
    }

    /// Another workspace: what was written for the one before is dropped.
    pub fn forget(&mut self) {
        self.text.clear();
        self.ignored.clear();
        self.dismissed = false;
        self.chosen = 0;
        self.created = None;
    }

    #[cfg(test)]
    pub fn trap_for_tests(&self) -> FocusHandle {
        self.trap.clone()
    }

    #[cfg(test)]
    pub fn input_for_tests(&self) -> Entity<InputState> {
        self.input.clone()
    }

    fn handle(&self, datum: Datum) -> &FocusHandle {
        &self.parts[ORDER.iter().position(|d| *d == datum).unwrap_or(0)]
    }
}

/// Moves what was ignored along with an edit of the line: what is before it stays, what is
/// after it moves as much as the text did, and what it touches is forgotten. The edit is
/// what is between the text both lines share at their start and at their end.
fn shift_spans(old: &str, new: &str, spans: &mut Vec<Range<usize>>) {
    if old == new {
        return;
    }
    let start: usize = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    let room = old.len().min(new.len()) - start;
    let mut shared_end = 0;
    for (a, b) in old[start..].chars().rev().zip(new[start..].chars().rev()) {
        if a != b || shared_end + a.len_utf8() > room {
            break;
        }
        shared_end += a.len_utf8();
    }
    let old_end = old.len() - shared_end;
    let delta = new.len() as isize - old.len() as isize;
    spans.retain_mut(|span| {
        if span.end <= start {
            true
        } else if span.start >= old_end {
            span.start = (span.start as isize + delta) as usize;
            span.end = (span.end as isize + delta) as usize;
            true
        } else {
            false
        }
    });
}

/// The word the cursor is in or at the end of: from the space before it to the space after.
fn word_at(text: &str, cursor: usize) -> Range<usize> {
    let cursor = cursor.min(text.len());
    let start = text[..cursor]
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_whitespace())
        .map_or(0, |(at, c)| at + c.len_utf8());
    let end = text[cursor..]
        .find(char::is_whitespace)
        .map_or(text.len(), |at| cursor + at);
    start..end
}

/// A group the list offers: what is written for it, and how it is shown.
struct Choice {
    tag: String,
    name: String,
    parent: Option<String>,
}

impl Choice {
    fn said(&self, l: open_productivity_core::Language) -> String {
        match &self.parent {
            Some(parent) => format!("{}, {}", self.name, text::quick_in_group(l, parent)),
            None => self.name.clone(),
        }
    }
}

struct GroupList {
    word: Range<usize>,
    choices: Vec<Choice>,
}

impl AppView {
    /// What the line says now, with what the person took off left as text.
    pub(crate) fn quick_task(&self, cx: &App) -> QuickTask {
        let line = self.quick.input.read(cx).value();
        let ignored: Vec<Range<usize>> = self
            .quick
            .ignored
            .iter()
            .filter(|span| {
                span.start < span.end
                    && span.end <= line.len()
                    && line.is_char_boundary(span.start)
                    && line.is_char_boundary(span.end)
            })
            .cloned()
            .collect();
        parse(
            &line,
            &ignored,
            self.today(),
            self.session.language(),
            self.session.groups(),
        )
    }

    /// The list for the word with the cursor, if it starts with `#` and there is something to
    /// offer: not when the group is already written in full and nobody else answers to it.
    fn quick_list(&self, cx: &App) -> Option<GroupList> {
        if !self.quick.open || self.quick.dismissed {
            return None;
        }
        let input = self.quick.input.read(cx);
        let line = input.value();
        let word = word_at(&line, input.cursor());
        let typed = line.get(word.clone())?;
        let query = typed.strip_prefix('#')?;
        if self
            .quick
            .ignored
            .iter()
            .any(|span| span.start < word.end && word.start < span.end)
        {
            return None;
        }
        let groups = self.session.groups();
        let read = self.quick_task(cx);
        if let Some(group) = &read.group
            && group.span.start <= word.start
            && word.end <= group.span.end
        {
            return None;
        }
        let choices: Vec<Choice> = matching_groups(query, groups)
            .into_iter()
            .filter_map(|group| {
                Some(Choice {
                    tag: group_tag(group.id, groups)?,
                    name: group.name.clone(),
                    parent: group
                        .parent
                        .and_then(|parent| self.session.group(parent))
                        .map(|parent| parent.name.clone()),
                })
            })
            .collect();
        (!choices.is_empty()).then_some(GroupList { word, choices })
    }

    // -----------------------------------------------------------------------------------
    // Opening and closing

    fn quick_possible(&self) -> bool {
        self.workspace_open() && self.session.opening().is_none()
    }

    /// Opens the box on whatever screen it is asked on; with it open, only gives it the focus.
    pub(crate) fn open_quick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.quick_possible() {
            return;
        }
        // Another box that is open keeps its place: nothing opens over it.
        if self.search.open {
            return;
        }
        if self.quick.open {
            self.focus_quick_line(window, cx);
            return;
        }
        let came_from = window.focused(cx);
        // What was being done behind is kept as it is when the focus leaves it.
        self.flush_detail(window, cx);
        if self.drag.is_some() {
            self.cancel_drag(window, cx);
        }
        self.close_picker(cx);
        self.close_menu(cx);
        self.quick.came_from = came_from;
        self.quick.open = true;
        self.quick.dismissed = false;
        self.quick.created = None;
        self.quick
            .body_scroll
            .set_offset(gpui_kit::Point::default());
        // The text is as it was left, not selected, with the cursor at its end.
        self.quick.input.update(cx, |input, cx| {
            let end = input.value().len();
            input.set_selected_range(end..end, cx);
        });
        self.focus_quick_line(window, cx);
        cx.notify();
    }

    fn focus_quick_line(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.quick
            .input
            .update(cx, |input, cx| input.focus(window, cx));
    }

    /// Closes the box, and the focus goes back to what had it, or to something alive.
    pub(crate) fn close_quick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.quick.open {
            return;
        }
        self.quick.open = false;
        self.quick.created = None;
        self.quick.dismissed = false;
        match self
            .quick
            .came_from
            .take()
            .filter(|handle| handle.is_rendered(window))
        {
            Some(handle) => handle.focus(window, cx),
            None => match self.session.section {
                Section::Tasks(_) => self.focus_row(None, window, cx),
                _ => self.quick.new_task.focus(window, cx),
            },
        }
        cx.notify();
    }

    /// Esc: the list of groups if it is open, else the box.
    fn quick_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.quick_list(cx).is_some() {
            self.quick.dismissed = true;
            cx.notify();
        } else {
            self.close_quick(window, cx);
        }
    }

    // -----------------------------------------------------------------------------------
    // The line

    fn quick_changed(&mut self, cx: &mut Context<Self>) {
        let line = self.quick.input.read(cx).value().to_string();
        shift_spans(&self.quick.text, &line, &mut self.quick.ignored);
        self.quick.text = line;
        self.quick.dismissed = false;
        self.quick.chosen = 0;
        self.quick.created = None;
        self.quick.list_scroll.scroll_to_item(0);
        cx.notify();
    }

    /// Empties the line, and what was taken off with it.
    pub(crate) fn quick_clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.quick
            .input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.quick.forget();
    }

    fn quick_enter(&mut self, shift: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.quick.open || self.quick.held {
            return;
        }
        if self.quick_list(cx).is_some() {
            self.choose_group(self.quick.chosen, window, cx);
        } else {
            self.create_quick(shift, window, cx);
        }
    }

    /// Takes the part off: its words are the title again, and what comes next has the focus.
    fn remove_datum(&mut self, datum: Datum, window: &mut Window, cx: &mut Context<Self>) {
        let read = self.quick_task(cx);
        let span = match datum {
            Datum::Repeat => read.recurrence.map(|found| found.span),
            Datum::Date => read.date.map(|found| found.span),
            Datum::Time => read.time.map(|found| found.span),
            Datum::Group => read.group.map(|found| found.span),
        };
        let Some(span) = span else { return };
        self.quick.ignored.push(span);
        let after = self.quick_task(cx);
        let present = |datum: Datum| match datum {
            Datum::Repeat => after.recurrence.is_some(),
            Datum::Date => after.date.is_some(),
            Datum::Time => after.time.is_some(),
            Datum::Group => after.group.is_some(),
        };
        let at = ORDER.iter().position(|d| *d == datum).unwrap_or(0);
        match ORDER[at + 1..].iter().find(|next| present(**next)) {
            Some(next) => self.quick.handle(*next).clone().focus(window, cx),
            None => self.focus_quick_line(window, cx),
        }
        cx.notify();
    }

    // -----------------------------------------------------------------------------------
    // The list of groups

    fn walk_groups(&mut self, by: isize, cx: &mut Context<Self>) {
        let Some(list) = self.quick_list(cx) else {
            return;
        };
        let count = list.choices.len() as isize;
        self.quick.chosen = (self.quick.chosen as isize + by).rem_euclid(count) as usize;
        self.quick.list_scroll.scroll_to_item(self.quick.chosen);
        cx.notify();
    }

    /// Writes the group at `at` in place of the word, with the cursor behind it.
    fn choose_group(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(list) = self.quick_list(cx) else {
            return;
        };
        // The list may have changed under the highlight.
        let Some(choice) = list.choices.get(at).or(list.choices.last()) else {
            return;
        };
        let line = self.quick.input.read(cx).value().to_string();
        let mut written = line.clone();
        written.replace_range(list.word.clone(), &choice.tag);
        let cursor = list.word.start + choice.tag.len();
        shift_spans(&line, &written, &mut self.quick.ignored);
        self.quick.text = written.clone();
        self.quick.chosen = 0;
        self.quick.input.update(cx, |input, cx| {
            input.set_value(written, window, cx);
            input.set_selected_range(cursor..cursor, cx);
        });
        self.focus_quick_line(window, cx);
        cx.notify();
    }

    // -----------------------------------------------------------------------------------
    // Creating

    /// Creates what the line says. With `keep_open` the line is emptied for another and the
    /// box says what was created; else it closes and the screen does. If it cannot be saved
    /// the box stays as it was, with the warning in it.
    fn create_quick(&mut self, keep_open: bool, window: &mut Window, cx: &mut Context<Self>) {
        let read = self.quick_task(cx);
        if read.title.trim().is_empty() {
            return;
        }
        let today = self.today();
        let Some((id, cause)) = self.session.create_task(&read, today, !keep_open) else {
            cx.notify();
            return;
        };
        self.changed(cx);
        // Where the list shows it, it is brought into view; nothing else changes.
        if matches!(self.session.section, Section::Tasks(_)) {
            self.task_reveal = self.shown_rows().iter().position(|(_, other)| *other == id);
        }
        self.quick_clear(window, cx);
        if keep_open {
            self.quick.created_count += 1;
            self.quick.created = Some((self.quick.created_count, cause));
            self.focus_quick_line(window, cx);
            cx.notify();
        } else {
            self.close_quick(window, cx);
        }
    }

    // -----------------------------------------------------------------------------------
    // Drawing

    /// Before the screen is drawn: what Ctrl+N asked, and what the box keeps up with.
    pub(crate) fn sync_quick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.quick.want_open) {
            self.open_quick(window, cx);
        }
        // A workspace that is gone, or in conflict, takes the box with it.
        if self.quick.open && !self.quick_possible() {
            self.quick.open = false;
            self.quick.came_from = None;
            self.quick.created = None;
        }
        let placeholder: SharedString = text::quick_placeholder(self.session.language()).into();
        if self.quick.placeholder != placeholder {
            self.quick.placeholder = placeholder.clone();
            self.quick.input.update(cx, |input, cx| {
                input.set_placeholder(placeholder, window, cx)
            });
        }
    }
}

/// Two arrows, one each way: a task that repeats.
const REPEAT_ICON: &[u8] = concat!(
    r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3">"#,
    r#"<path d="M2 5h12M11 2l3 3-3 3M14 11H2M5 8l-3 3 3 3"/></svg>"#
)
.as_bytes();

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the span is after the edit, if it is still there.
    fn moved(old: &str, new: &str, span: Range<usize>) -> Option<Range<usize>> {
        let mut spans = vec![span];
        shift_spans(old, new, &mut spans);
        spans.pop()
    }

    #[test]
    fn what_is_before_an_edit_stays_and_what_is_after_it_moves() {
        let line = "Leer Viernes";
        assert_eq!(moved(line, "Leer Viernes!", 5..12), Some(5..12));
        assert_eq!(moved(line, "Ya leer Viernes", 5..12), Some(8..15));
        assert_eq!(moved(line, "Lee Viernes", 5..12), Some(4..11));
    }

    #[test]
    fn an_edit_that_touches_what_was_ignored_forgets_it() {
        let line = "Leer Viernes";
        assert_eq!(moved(line, "Leer Vierne", 5..12), None);
        assert_eq!(moved(line, "Leer Vi ernes", 5..12), None);
        assert_eq!(moved(line, "Leer", 5..12), None);
    }

    #[test]
    fn accents_and_emoji_are_edited_by_letters_and_the_spans_are_bytes() {
        let old = "Café 🎉 mañana";
        let at = old.find("mañana").unwrap();
        let span = at..old.len();
        assert_eq!(
            moved(old, "Cafés 🎉 mañana", span.clone()),
            Some(span.start + 1..span.end + 1)
        );
        assert_eq!(
            moved(old, "Caf 🎉 mañana", span.clone()),
            Some(span.start - 2..span.end - 2)
        );
        assert_eq!(moved(old, old, span.clone()), Some(span.clone()));
        // An edit inside the accented letters of what was ignored forgets it.
        assert_eq!(moved(old, "Café 🎉 manana", span), None);
    }

    #[test]
    fn the_word_is_the_one_with_the_cursor_or_ending_at_it() {
        let line = "Comprar pan #coc más";
        assert_eq!(word_at(line, 16), 12..16);
        assert_eq!(&line[word_at(line, 16)], "#coc");
        assert_eq!(&line[word_at(line, 13)], "#coc");
        assert_eq!(&line[word_at(line, 0)], "Comprar");
        assert_eq!(&line[word_at(line, line.len())], "más");
        assert_eq!(word_at("", 0), 0..0);
    }
}
