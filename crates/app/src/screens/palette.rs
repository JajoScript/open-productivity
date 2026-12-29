// SPDX-License-Identifier: GPL-3.0-or-later

//! The palette of commands: Ctrl+Shift+P opens a box over any screen of the workspace to
//! find an action by what it is called and run it. What there is to run is not here but in
//! `app::view::commands`; this is the box, the filter and what happens to the focus.

mod draw;

use std::ops::Range;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Entity, FocusHandle, KeyBinding, OperatingSystem, ScrollHandle, SharedString,
    Subscription, Window,
};

use crate::app::view::AppView;
use crate::app::view::commands::Command;
use crate::components::matching::find_words;
use crate::screens::layout;
use crate::state::Section;
use crate::text;

pub(crate) struct PaletteState {
    pub open: bool,
    /// Ctrl+Shift+P asked for it: it opens on the next frame, which has the window.
    pub want_open: bool,
    input: Entity<InputState>,
    /// The place in the list of what is shown, not in the list of commands.
    chosen: usize,
    scroll: ScrollHandle,
    /// The highlighted one changed: it is brought into view when the list is drawn.
    scroll_to_chosen: bool,
    /// The key that is going is the repetition of one that was already pressed.
    held: bool,
    /// What had the focus before the box opened.
    came_from: Option<FocusHandle>,
    /// The button of the sidebar that opens it: where the focus goes when nothing else can
    /// have it.
    pub button: FocusHandle,
    trap: FocusHandle,
    placeholder: SharedString,
    /// What the live region says now.
    pub said: SharedString,
    _subscription: Subscription,
}

impl PaletteState {
    pub fn new(window: &mut Window, cx: &mut Context<AppView>, placeholder: &str) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder.to_string()));
        let subscription =
            cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
                InputEvent::Change => this.palette_changed(cx),
                InputEvent::PressEnter { .. } => this.palette_enter(window, cx),
                _ => {}
            });
        Self {
            open: false,
            want_open: false,
            input,
            chosen: 0,
            scroll: ScrollHandle::default(),
            scroll_to_chosen: false,
            held: false,
            came_from: None,
            button: cx.focus_handle().tab_stop(true),
            trap: cx.focus_handle(),
            placeholder: placeholder.to_string().into(),
            said: SharedString::default(),
            _subscription: subscription,
        }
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

/// A command that the filter leaves: its place among all of them, and what to mark of its name.
pub(crate) struct Found {
    pub at: usize,
    pub marks: Vec<Range<usize>>,
}

/// What the keymap says of a binding, as it is written in the box: "Ctrl+Shift+P".
pub(crate) fn shortcut_label(binding: &KeyBinding) -> Option<String> {
    let stroke = binding.keystrokes().first()?;
    Some(spell(&stroke.unparse(OperatingSystem::Linux)))
}

/// `ctrl-shift-p` as `Ctrl+Shift+P`. The key is last and may itself be a `-`.
fn spell(unparsed: &str) -> String {
    let mut rest = unparsed;
    let mut parts: Vec<String> = Vec::new();
    for (prefix, shown) in [
        ("ctrl-", "Ctrl"),
        ("alt-", "Alt"),
        ("shift-", "Shift"),
        ("super-", "Super"),
        ("cmd-", "Cmd"),
        ("win-", "Win"),
    ] {
        if let Some(after) = rest.strip_prefix(prefix) {
            parts.push(shown.to_string());
            rest = after;
        }
    }
    let mut chars = rest.chars();
    let key = match (chars.next(), chars.next()) {
        // One letter is written in capitals; a name (enter, tab) only its first letter.
        (Some(first), None) => first.to_uppercase().collect(),
        (Some(first), Some(_)) => first.to_uppercase().chain(rest.chars().skip(1)).collect(),
        _ => String::new(),
    };
    parts.push(key);
    parts.join("+")
}

impl AppView {
    /// The commands the filter leaves, in the order they are declared.
    pub(crate) fn palette_found(&self, commands: &[Command], cx: &gpui_kit::App) -> Vec<Found> {
        let typed = self.palette.input.read(cx).value();
        commands
            .iter()
            .enumerate()
            .filter(|(_, command)| command.available)
            .filter_map(|(at, command)| {
                find_words(&command.name, &typed).map(|marks| Found { at, marks })
            })
            .collect()
    }

    fn palette_possible(&self) -> bool {
        self.workspace_open() && self.session.opening().is_none()
    }

    /// Opens the box over the screen it is asked on. With it open, only gives it the focus;
    /// with another box open, does nothing.
    pub(crate) fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.palette_possible() {
            return;
        }
        if self.palette.open {
            self.focus_palette_line(window, cx);
            return;
        }
        if self.box_open(cx) {
            return;
        }
        self.close_view_menu(cx);
        let came_from = window.focused(cx);
        // What was being done behind is kept as it is when the focus leaves it.
        self.flush_detail(window, cx);
        if self.drag.is_some() {
            self.cancel_drag(window, cx);
        }
        self.palette.came_from = came_from;
        self.palette.open = true;
        self.palette.chosen = 0;
        self.palette.scroll_to_chosen = true;
        self.palette
            .input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.focus_palette_line(window, cx);
        cx.notify();
    }

    fn focus_palette_line(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette
            .input
            .update(cx, |input, cx| input.focus(window, cx));
    }

    /// Closes the box, and the focus goes back to what had it, or to something alive.
    pub(crate) fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.palette.open {
            return;
        }
        self.palette.open = false;
        match self
            .palette
            .came_from
            .take()
            .filter(|handle| handle.is_rendered(window))
        {
            Some(handle) => handle.focus(window, cx),
            None => self.focus_somewhere_alive(window, cx),
        }
        cx.notify();
    }

    /// The list of tasks when that is what is shown, else the button of the sidebar.
    pub(crate) fn focus_somewhere_alive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.session.section {
            Section::Tasks(_) => self.focus_row(None, window, cx),
            _ => self.palette.button.focus(window, cx),
        }
    }

    fn palette_changed(&mut self, cx: &mut Context<Self>) {
        self.palette.chosen = 0;
        self.palette.scroll_to_chosen = true;
        cx.notify();
    }

    fn palette_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.palette.open || self.palette.held {
            return;
        }
        self.run_command_at(self.palette.chosen, window, cx);
    }

    fn walk_commands(&mut self, by: isize, cx: &mut Context<Self>) {
        let count = self.palette_found(&self.commands(), cx).len() as isize;
        if count == 0 {
            return;
        }
        self.palette.chosen = (self.palette.chosen as isize + by).rem_euclid(count) as usize;
        self.palette.scroll_to_chosen = true;
        cx.notify();
    }

    /// Closes the box and runs the command at `place` among those shown. The box goes first:
    /// a command that opens another box or takes the focus does so on a screen with none, and
    /// one that does neither leaves the focus where it was.
    pub(crate) fn run_command_at(
        &mut self,
        place: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let commands = self.commands();
        let Some(found) = self.palette_found(&commands, cx).into_iter().nth(place) else {
            return;
        };
        let run = commands[found.at].run.clone();
        self.close_palette(window, cx);
        run(self, window, cx);
    }

    /// Esc.
    pub(crate) fn palette_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_palette(window, cx);
    }

    /// Before the screen is drawn: what Ctrl+Shift+P asked, and what the box keeps up with.
    pub(crate) fn sync_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.palette.want_open) {
            self.open_palette(window, cx);
        }
        // A workspace that is gone, or in conflict, takes the box with it.
        if self.palette.open && !self.palette_possible() {
            self.palette.open = false;
            self.palette.came_from = None;
        }
        let placeholder: SharedString = text::commands_placeholder(self.session.language()).into();
        if self.palette.placeholder != placeholder {
            self.palette.placeholder = placeholder.clone();
            self.palette.input.update(cx, |input, cx| {
                input.set_placeholder(placeholder, window, cx)
            });
        }
    }

    /// Goes to a place from the palette. If that is another place, what had the focus is gone
    /// from the screen and the focus is given to what the new one has.
    pub(crate) fn go_from_palette(
        &mut self,
        section: Section,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if section == self.session.section {
            return;
        }
        self.go_to(section, cx);
        self.focus_somewhere_alive(window, cx);
    }

    /// "New group": the name is written in the panel of the tasks, which opens over the list
    /// where it does not fit beside it.
    pub(crate) fn start_new_group(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.session.section, Section::Tasks(_)) {
            self.open_tasks(cx);
        }
        let size = crate::app::view::draw::inner_bounds(window).size;
        let (width, _) = layout::content(
            f32::from(size.width),
            f32::from(size.height),
            self.session.sidebar_collapsed(),
        );
        if !layout::panel_fixed(width) {
            self.panel.overlay = true;
        }
        self.begin_group_name(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::spell;

    #[test]
    fn a_binding_is_written_with_its_modifiers_and_the_key_in_capitals() {
        assert_eq!(spell("ctrl-shift-p"), "Ctrl+Shift+P");
        assert_eq!(spell("ctrl-n"), "Ctrl+N");
        assert_eq!(spell("ctrl-,"), "Ctrl+,");
        assert_eq!(spell("ctrl-1"), "Ctrl+1");
        assert_eq!(spell("ctrl--"), "Ctrl+-");
        assert_eq!(spell("alt-enter"), "Alt+Enter");
    }
}
