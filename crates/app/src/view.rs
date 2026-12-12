// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::PathBuf;

use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _, TitleBar,
    alert::Alert,
    button::{Button, ButtonVariants as _},
    input::{Input, InputEvent, InputState},
};
use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Entity, PathPromptOptions, Subscription, TestSupportExt as _, Window, div, px,
};

use crate::state::{Notice, NoticeKind, Screen, Session, parse_typed_path};
use crate::text;

pub struct AppView {
    pub session: Session,
    /// Set once the picker failed: the typed-path field is shown and this is its action
    /// (`true` = create, `false` = open).
    manual: Option<bool>,
    path_input: Entity<InputState>,
    focus_pending: bool,
    _subscription: Subscription,
}

impl AppView {
    pub fn new(session: Session, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let path_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(text::PATH_PLACEHOLDER));
        let subscription = cx.subscribe_in(&path_input, window, |this, _, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.submit_typed(window, cx);
            }
        });
        Self {
            session,
            manual: None,
            path_input,
            focus_pending: false,
            _subscription: subscription,
        }
    }

    fn show_field(&mut self, create: bool) {
        self.manual = Some(create);
        self.focus_pending = true;
    }

    /// Runs the field's action on the typed path. The text stays if it fails.
    pub fn submit_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(create) = self.manual else { return };
        let typed = self.path_input.read(cx).value();
        match parse_typed_path(&typed, dirs::home_dir().as_deref()) {
            Ok(path) => self.apply_choice(create, path),
            Err(message) => self.session.path_error(message),
        }
        if matches!(self.session.screen, Screen::Workspace(_)) {
            self.manual = None;
            self.path_input
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
        cx.notify();
    }

    fn choose_folder(&mut self, create: bool, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(text::PICKER_PROMPT.into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = picked.await;
            this.update(cx, |this, cx| {
                match result {
                    // Cancelled: nothing changes.
                    Ok(Ok(None)) => return,
                    Ok(Ok(Some(paths))) => match paths.into_iter().next() {
                        Some(path) => this.apply_choice(create, path),
                        None => return,
                    },
                    Ok(Err(e)) => this.picker_failed(create, &e.to_string()),
                    Err(e) => this.picker_failed(create, &e.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The detail goes to stderr; the screen asks for a typed path instead.
    pub fn picker_failed(&mut self, create: bool, detail: &str) {
        eprintln!("{}: folder picker failed: {detail}", text::APP_TITLE);
        self.session.picker_failed();
        self.show_field(create);
    }

    pub fn apply_choice(&mut self, create: bool, path: PathBuf) {
        if create {
            self.session.create(&path);
        } else {
            self.session.open(&path);
        }
        if matches!(self.session.screen, Screen::Workspace(_)) {
            self.manual = None;
        }
    }

    fn notice(notice: &Notice) -> impl IntoElement {
        let alert = match notice.kind {
            NoticeKind::Error => Alert::error("alert", notice.text.clone()),
            NoticeKind::Warning => Alert::warning("alert", notice.text.clone()),
        };
        div()
            .id("notice")
            .test_support()
            .aria_label(notice.text.clone())
            .w(px(520.))
            .child(alert)
    }

    fn welcome(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        div()
            .v_flex()
            .gap_4()
            .items_center()
            .child(div().text_2xl().font_semibold().child(text::WELCOME_TITLE))
            .child(
                div()
                    .max_w(px(520.))
                    .text_center()
                    .text_color(cx.theme().muted_foreground)
                    .child(text::WELCOME_BODY),
            )
            .child(
                div()
                    .h_flex()
                    .gap_3()
                    .child(
                        Button::new("create")
                            .primary()
                            .label(text::CREATE_WORKSPACE)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.choose_folder(true, window, cx)
                            })),
                    )
                    .child(Button::new("open").label(text::OPEN_WORKSPACE).on_click(
                        cx.listener(|this, _, window, cx| this.choose_folder(false, window, cx)),
                    )),
            )
            .children(self.manual.map(|create| {
                let label = if create {
                    text::CREATE_WORKSPACE
                } else {
                    text::OPEN_WORKSPACE
                };
                div()
                    .h_flex()
                    .gap_3()
                    .w(px(520.))
                    .child(Input::new(&self.path_input).id("path").flex_1())
                    .child(
                        Button::new("path-submit").primary().label(label).on_click(
                            cx.listener(|this, _, window, cx| this.submit_typed(window, cx)),
                        ),
                    )
            }))
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.focus_pending && self.manual.is_some() {
            self.focus_pending = false;
            self.path_input
                .update(cx, |input, cx| input.focus(window, cx));
        }
        let body = match &self.session.screen {
            Screen::Welcome => self.welcome(cx),
            Screen::Workspace(ws) => div()
                .v_flex()
                .gap_4()
                .items_center()
                .child(div().text_2xl().font_semibold().child(ws.name.clone()))
                .child(div().text_color(cx.theme().muted_foreground).child(format!(
                    "{}: {}",
                    text::PATH_LABEL,
                    ws.root.display()
                )))
                .child(
                    Button::new("change")
                        .label(text::CHANGE_WORKSPACE)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.session.leave();
                            cx.notify();
                        })),
                ),
        };

        div()
            .size_full()
            .v_flex()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(TitleBar::new().child(text::APP_TITLE))
            .child(
                div()
                    .id("content")
                    .flex_1()
                    .v_flex()
                    .items_center()
                    .justify_center()
                    .gap_6()
                    .p_6()
                    .children(self.session.notice.as_ref().map(Self::notice))
                    .child(body),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Dirs;
    use gpui_kit::base::Root;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{TestAppContext, px, size};

    fn dirs(tmp: &tempfile::TempDir) -> Dirs {
        Dirs {
            data: tmp.path().join("data"),
            config: tmp.path().join("config"),
        }
    }

    fn open_view(
        cx: &mut TestAppContext,
        dirs: Dirs,
    ) -> (gpui_kit::WindowHandle<Root>, gpui_kit::Entity<AppView>) {
        cx.update(gpui_kit::init);
        let mut view = None;
        let handle = cx.open_window(size(px(1100.), px(720.)), |window, cx| {
            let v = cx.new(|cx| AppView::new(Session::start(dirs), window, cx));
            view = Some(v.clone());
            Root::new(v, window, cx)
        });
        (handle, view.unwrap())
    }

    #[gpui_kit::test]
    fn welcome_shows_both_buttons(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, _view) = open_view(cx, dirs(&tmp));
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.find("create").visible());
            assert!(window.find("open").visible());
            assert!(window.try_find("change").is_none());
            assert!(window.try_find("notice").is_none());
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn workspace_view_replaces_welcome_and_can_go_back(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, view) = open_view(cx, dirs(&tmp));
        let root = tmp.path().join("ws").join("Mine");
        cx.update(|cx| {
            view.update(cx, |v, cx| {
                v.apply_choice(true, root.clone());
                cx.notify();
            })
        });
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.find("change").visible());
            assert!(window.try_find("create").is_none());
            window.click("change", cx);
            assert!(window.find("create").visible());
        })
        .unwrap();
        cx.update(|cx| assert!(matches!(view.read(cx).session.screen, Screen::Welcome)));
    }

    #[gpui_kit::test]
    fn errors_are_drawn_on_the_welcome_screen(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, view) = open_view(cx, dirs(&tmp));
        cx.update(|cx| {
            view.update(cx, |v, cx| {
                v.apply_choice(false, tmp.path().to_path_buf());
                cx.notify();
            })
        });
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let notice = window.find("notice");
            assert!(notice.visible());
            assert!(notice.label().unwrap().contains("no es un workspace"));
            assert!(window.find("create").visible());
        })
        .unwrap();
    }

    fn fail_picker(cx: &mut TestAppContext, view: &gpui_kit::Entity<AppView>, create: bool) {
        cx.update(|cx| {
            view.update(cx, |v, cx| {
                v.picker_failed(create, "portal missing");
                cx.notify();
            })
        });
    }

    #[gpui_kit::test]
    fn path_field_is_hidden_until_the_picker_fails(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, view) = open_view(cx, dirs(&tmp));
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("path").is_none());
        })
        .unwrap();
        fail_picker(cx, &view, true);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.find("path").visible());
            assert!(window.find("path-submit").visible());
            assert_eq!(window.find("notice").label().unwrap(), text::PICKER_FAILED);
            // The field has the focus as soon as it appears.
            assert_eq!(window.find("path").focused(), Some(true));
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn typing_a_path_and_pressing_enter_creates_the_workspace(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, view) = open_view(cx, dirs(&tmp));
        let root = tmp.path().join("ws").join("Typed");
        fail_picker(cx, &view, true);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.input(&format!("  {}  ", root.display()), cx);
            window.press("enter", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update(|cx| match &view.read(cx).session.screen {
            Screen::Workspace(ws) => assert_eq!(ws.name, "Typed"),
            Screen::Welcome => panic!("expected the workspace"),
        });
        assert!(root.join("workspace.json").exists());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("path").is_none());
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn the_button_acts_like_enter_and_follows_the_last_action(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, view) = open_view(cx, dirs(&tmp));
        let root = tmp.path().join("ws").join("Button");
        fail_picker(cx, &view, true);
        // A second failure from the other button switches the action to "open".
        fail_picker(cx, &view, false);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.input(&root.display().to_string(), cx);
            window.click("path-submit", cx);
        })
        .unwrap();
        cx.run_until_parked();
        // Opening a folder that does not exist is an error, and nothing is created.
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(!root.exists());
            assert!(
                window
                    .find("notice")
                    .label()
                    .unwrap()
                    .contains("No se encontró")
            );
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn a_failed_action_keeps_the_typed_text_and_the_field(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (handle, view) = open_view(cx, dirs(&tmp));
        fail_picker(cx, &view, false);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.input("relative/dir", cx);
            window.press("enter", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let notice = window.find("notice");
            let notice = notice.label().unwrap();
            assert!(notice.contains("no es absoluta"), "{notice}");
            assert_eq!(window.find("path").value(), Some("relative/dir"));
        })
        .unwrap();
    }
}
