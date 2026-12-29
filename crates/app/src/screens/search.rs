// SPDX-License-Identifier: GPL-3.0-or-later

//! The box to search the tasks. Ctrl+F opens it over any screen of the workspace; the search
//! itself is the core's (`search::search`), what is here is the box, the choice among the
//! results and what opening one does. The box is built like the one for a new task.

mod draw;

use std::rc::Rc;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Entity, FocusHandle, ListAlignment, ListOffset, ListState, SharedString, Subscription,
    Window, px,
};

use open_productivity_core::dates::Date;
use open_productivity_core::quick_add::{QuickTask, parse};
use open_productivity_core::search::{Hit, search};
use open_productivity_core::{Language, TaskId};

use crate::app::view::AppView;
use crate::state::{Section, TaskList};
use crate::text;

/// What the list of results is made of: the headings and the results between them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Item {
    Heading { completed: bool, count: usize },
    Result(usize),
}

pub(crate) struct SearchState {
    pub open: bool,
    /// Ctrl+F asked for it: it opens on the next frame, which has the window.
    pub want_open: bool,
    input: Entity<InputState>,
    query: String,
    hits: Vec<Hit>,
    items: Vec<Item>,
    /// The result Enter would open, as a place in `hits`.
    chosen: usize,
    /// The tasks were this version when `hits` was made.
    revision: u64,
    list: ListState,
    /// What each result says, and what it was made for.
    rows: Rc<Vec<draw::Row>>,
    rows_for: Option<(u64, Language, Date)>,
    /// What had the focus before the box opened.
    came_from: Option<FocusHandle>,
    /// What a screen reader was last told of the results.
    said: SharedString,
    trap: FocusHandle,
    placeholder: SharedString,
    _subscriptions: [Subscription; 1],
}

impl SearchState {
    pub fn new(window: &mut Window, cx: &mut Context<AppView>, placeholder: &str) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder.to_string()));
        let events = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::Change => this.search_changed(cx),
            InputEvent::PressEnter { .. } => this.search_enter(window, cx),
            _ => {}
        });
        Self {
            open: false,
            want_open: false,
            input,
            query: String::new(),
            hits: Vec::new(),
            items: Vec::new(),
            chosen: 0,
            revision: 0,
            rows: Rc::default(),
            rows_for: None,
            list: ListState::new(0, ListAlignment::Top, px(SEARCH_OVERDRAW)),
            came_from: None,
            said: SharedString::default(),
            trap: cx.focus_handle(),
            placeholder: placeholder.to_string().into(),
            _subscriptions: [events],
        }
    }

    /// Another workspace: what was searched for the one before is dropped.
    pub fn forget(&mut self) {
        self.query.clear();
        self.hits.clear();
        self.items.clear();
        self.chosen = 0;
        self.said = SharedString::default();
    }

    #[cfg(test)]
    pub fn input_for_tests(&self) -> Entity<InputState> {
        self.input.clone()
    }

    #[cfg(test)]
    pub fn chosen_for_tests(&self) -> usize {
        self.chosen
    }
}

/// Rows drawn above and below what is seen, so scrolling does not show them arriving.
const SEARCH_OVERDRAW: f32 = 120.;

impl AppView {
    fn search_possible(&self) -> bool {
        self.workspace_open() && self.session.opening().is_none()
    }

    /// Opens the box on whatever screen it is asked on; the one function the sidebar, the
    /// shortcut and a palette of commands call. With it open, it only gives it the focus.
    /// Another box that is open keeps its place: nothing opens over it.
    pub(crate) fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.search_possible() {
            return;
        }
        if self.search.open {
            self.focus_search_line(window, cx);
            return;
        }
        if self.quick.open || self.is_deleting() {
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
        self.search.came_from = came_from;
        self.search.open = true;
        // What was searched last is there, selected, so that writing replaces it.
        self.search.input.update(cx, |input, cx| {
            let end = input.value().len();
            input.set_selected_range(0..end, cx);
        });
        self.refresh_search(true, cx);
        self.focus_search_line(window, cx);
        cx.notify();
    }

    fn focus_search_line(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .input
            .update(cx, |input, cx| input.focus(window, cx));
    }

    /// Closes the box, and the focus goes back to what had it, or to something alive.
    pub(crate) fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.search.open {
            return;
        }
        self.search.open = false;
        match self
            .search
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

    // -----------------------------------------------------------------------------------
    // The results

    fn search_changed(&mut self, cx: &mut Context<Self>) {
        let query = self.search.input.read(cx).value().to_string();
        if query == self.search.query {
            return;
        }
        self.search.query = query;
        self.refresh_search(true, cx);
        cx.notify();
    }

    /// Looks again. With `restart` the first result is the chosen; without it, the chosen
    /// stays on its task if that is still found.
    fn refresh_search(&mut self, restart: bool, cx: &mut Context<Self>) {
        let was = self.search_chosen_task();
        self.search.revision = self.session.tasks_revision();
        self.search.hits = search(self.session.tasks(), &self.search.query);
        let pending = self
            .search
            .hits
            .iter()
            .take_while(|hit| !hit.completed)
            .count();
        let done = self.search.hits.len() - pending;
        let mut items = Vec::with_capacity(self.search.hits.len() + 2);
        if pending > 0 {
            items.push(Item::Heading {
                completed: false,
                count: pending,
            });
            items.extend((0..pending).map(Item::Result));
        }
        if done > 0 {
            items.push(Item::Heading {
                completed: true,
                count: done,
            });
            items.extend((pending..pending + done).map(Item::Result));
        }
        self.search.chosen = match (restart, was) {
            (false, Some(id)) => self
                .search
                .hits
                .iter()
                .position(|hit| hit.task == id)
                .unwrap_or(0),
            _ => 0,
        };
        self.search.rows_for = None;
        self.search.list.reset(items.len());
        self.search.items = items;
        self.search_reveal();
        cx.notify();
    }

    fn search_chosen_task(&self) -> Option<TaskId> {
        self.search.hits.get(self.search.chosen).map(|hit| hit.task)
    }

    /// Brings the chosen result into view, with its heading if it is the first of its kind.
    fn search_reveal(&self) {
        let Some(at) = self
            .search
            .items
            .iter()
            .position(|item| *item == Item::Result(self.search.chosen))
        else {
            self.search.list.scroll_to(ListOffset {
                item_ix: 0,
                offset_in_item: px(0.),
            });
            return;
        };
        let first = at > 0 && matches!(self.search.items[at - 1], Item::Heading { .. });
        self.search
            .list
            .scroll_to_reveal_item(if first { at - 1 } else { at });
    }

    fn search_jump(&self) {
        if let Some(at) = self
            .search
            .items
            .iter()
            .position(|item| *item == Item::Result(self.search.chosen))
        {
            let at = if matches!(
                self.search.items[at.saturating_sub(1)],
                Item::Heading { .. }
            ) {
                at - 1
            } else {
                at
            };
            self.search.list.scroll_to(ListOffset {
                item_ix: at,
                offset_in_item: px(0.),
            });
        }
    }

    pub(crate) fn walk_search(&mut self, by: isize, cx: &mut Context<Self>) {
        let count = self.search.hits.len() as isize;
        if count == 0 {
            return;
        }
        let before = self.search.chosen;
        self.search.chosen = (before as isize + by).rem_euclid(count) as usize;
        self.search_reveal();
        // Going round is a jump to an item that was never measured: put it at the top.
        if self.search.chosen.abs_diff(before) > 1 {
            self.search_jump();
        }
        cx.notify();
    }

    fn search_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.search.open {
            return;
        }
        if self.search.hits.is_empty() {
            self.create_from_search(window, cx);
        } else {
            self.open_found(self.search.chosen, window, cx);
        }
    }

    /// What the words written would create, by the rules of the box for a new task.
    pub(crate) fn search_task(&self) -> QuickTask {
        parse(
            &self.search.query,
            &[],
            self.today(),
            self.session.language(),
            self.session.groups(),
        )
    }

    // -----------------------------------------------------------------------------------
    // Opening and creating

    /// Closes the box and shows the task of result `at` with its detail open, in the list on
    /// screen if it has it, else in All, with what holds it open.
    pub(crate) fn open_found(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.search.hits.get(at).map(|hit| hit.task) else {
            return;
        };
        self.search.open = false;
        self.search.came_from = None;
        self.reveal_task_in_list(id, cx);
        self.open_detail(id, window, cx);
        cx.notify();
    }

    /// Creates the task of what was written, in the place the rules of the box for a new
    /// task give, and says so as it does. If it cannot be saved the box stays, with the
    /// warning in it.
    pub(crate) fn create_from_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let read = self.search_task();
        if read.title.trim().is_empty() {
            return;
        }
        let today = self.today();
        let Some((id, _)) = self.session.create_task(&read, today, true) else {
            cx.notify();
            return;
        };
        self.changed(cx);
        self.search.query.clear();
        self.search
            .input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.search.forget();
        if matches!(self.session.section, Section::Tasks(_)) {
            self.task_reveal = self.shown_rows().iter().position(|(_, other)| *other == id);
        }
        self.close_search(window, cx);
    }

    /// Empties the line and keeps the focus in it.
    pub(crate) fn search_clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.focus_search_line(window, cx);
    }

    /// Before the screen is drawn: what Ctrl+F asked, and what the box keeps up with.
    pub(crate) fn sync_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.search.want_open) {
            self.open_search(window, cx);
        }
        // A workspace that is gone, or in conflict, takes the box with it.
        if self.search.open && !self.search_possible() {
            self.search.open = false;
            self.search.came_from = None;
        }
        if self.search.open && self.search.revision != self.session.tasks_revision() {
            self.refresh_search(false, cx);
        }
        let placeholder: SharedString = text::search_placeholder(self.session.language()).into();
        if self.search.placeholder != placeholder {
            self.search.placeholder = placeholder.clone();
            self.search.input.update(cx, |input, cx| {
                input.set_placeholder(placeholder, window, cx)
            });
        }
    }

    /// Where the tasks go to when a result opens: the list on screen if it holds the task.
    fn list_for(&self, id: TaskId) -> TaskList {
        match self.session.section {
            Section::Tasks(list) if self.list_has(list, id).is_some() => list,
            _ => TaskList::All,
        }
    }

    fn reveal_task_in_list(&mut self, id: TaskId, cx: &mut Context<Self>) {
        let list = self.list_for(id);
        self.go_to(Section::Tasks(list), cx);
        // A part that is closed is opened for it.
        match self.list_has(list, id) {
            Some(crate::screens::tasks::list::Part::Completed) => self.completed_open = true,
            Some(crate::screens::tasks::list::Part::Overdue) => self.overdue_open = true,
            _ => {}
        }
        self.task_reveal = self.shown_rows().iter().position(|(_, other)| *other == id);
    }
}
