// SPDX-License-Identifier: GPL-3.0-or-later

// Release builds on Windows must not open a console.
#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod assets;
mod cells;
mod clock;
mod fonts;
mod lettering;
mod logo;
mod motion;
mod state;
mod text;
mod theme;
mod view;

use gpui_kit::component::TitleBar;
use gpui_kit::{AppContext as _, Bounds, TaskExt as _, WindowBounds, px, size};

use crate::state::{Dirs, Session};
use crate::view::AppView;

fn main() {
    let dirs = match Dirs::from_env() {
        Ok(dirs) => dirs,
        Err(e) => {
            eprintln!("{}: {e}", text::APP_TITLE);
            std::process::exit(1);
        }
    };

    gpui_kit::application()
        .with_assets(assets::AppAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            view::bind_keys(cx);
            fonts::load(cx);

            // Closing the window ends the application.
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let mut options = TitleBar::window_options();
            if let Some(titlebar) = options.titlebar.as_mut() {
                titlebar.title = Some(text::APP_TITLE.into());
            }
            options.app_id = Some("open-productivity".into());
            #[cfg(target_os = "linux")]
            {
                options.icon = logo::window_icon();
            }
            // On Linux the window also holds its shadow and frame: 21 px on each side.
            let frame = if cfg!(target_os = "linux") { 42. } else { 0. };
            options.window_bounds = Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(1200. + frame), px(760. + frame)),
                cx,
            )));
            options.window_min_size = Some(size(px(720.), px(480.)));

            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| {
                    AppView::new(Session::start(dirs, sys_locale::get_locale()), window, cx)
                })
            })
            .detach_and_log_err(cx);
        });
}
