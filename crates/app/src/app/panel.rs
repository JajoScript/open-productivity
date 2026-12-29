// SPDX-License-Identifier: GPL-3.0-or-later

//! A piece of a screen that is drawn again only when what it shows changes.
//!
//! The cell field asks for a new frame twelve times a second, and GPUI draws again every
//! view above it. A `Panel` is a view of its own that is shown with `cached`: while its
//! props are the same, GPUI replays what it drew before instead of building it again. A
//! cached view needs a size known before it is drawn, so whoever places it gives one. That
//! size is all the cache layer knows: the panel draws its own borders and background.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, Entity, StyleRefinement, WeakEntity, Window, div};

use super::view::AppView;

type Build<P> = fn(&P, &WeakEntity<AppView>, &mut Window, &mut App) -> AnyElement;

pub struct Panel<P: 'static> {
    props: P,
    app: WeakEntity<AppView>,
    build: Build<P>,
    renders: Rc<Cell<u64>>,
}

impl<P: PartialEq + 'static> Panel<P> {
    pub fn new(props: P, app: WeakEntity<AppView>, build: Build<P>) -> Self {
        Self {
            props,
            app,
            build,
            renders: Rc::default(),
        }
    }

    /// Redraws the panel only if the props are not the ones it already has.
    pub fn set(&mut self, props: P, cx: &mut Context<Self>) {
        if self.props != props {
            self.props = props;
            cx.notify();
        }
    }

    /// How many times the panel was built. Shared, so a test can read it from outside.
    #[cfg(test)]
    pub fn render_counter(&self) -> Rc<Cell<u64>> {
        self.renders.clone()
    }
}

impl<P: 'static> Render for Panel<P> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        (self.build)(&self.props, &self.app, window, cx)
    }
}

/// The panel in its place. `style` gives it its size.
///
/// With a screen reader connected the panel is not cached: a cached view is replayed
/// without the nodes it gave the accessibility tree, and the sidebar, the logotype and the
/// clock would vanish from it. The size is the same either way.
pub fn show<P: 'static>(
    panel: &Entity<Panel<P>>,
    style: StyleRefinement,
    window: &Window,
) -> AnyElement {
    if window.is_a11y_active() {
        let mut frame = div();
        *frame.style() = style;
        frame.child(panel.clone()).into_any_element()
    } else {
        panel.clone().cached(style).into_any_element()
    }
}
