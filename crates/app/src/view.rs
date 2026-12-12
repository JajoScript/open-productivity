// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::PathBuf;

use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _, TitleBar,
    alert::Alert,
    button::{Button, ButtonVariants as _},
};
use gpui_kit::prelude::*;
use gpui_kit::{Context, PathPromptOptions, TestSupportExt as _, Window, div, px};

use crate::state::{Notice, NoticeKind, Screen, Session};
use crate::text;

pub struct AppView {
    pub session: Session,
}

impl AppView {
    pub fn new(session: Session) -> Self {
        Self { session }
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
                    Ok(Err(e)) => this.session.picker_failed(&e.to_string()),
                    Err(e) => this.session.picker_failed(&e.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn apply_choice(&mut self, create: bool, path: PathBuf) {
        if create {
            self.session.create(&path);
        } else {
            self.session.open(&path);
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
    }
}

impl Render for AppView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
            let v = cx.new(|_| AppView::new(Session::start(dirs)));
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
}
