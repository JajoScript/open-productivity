// SPDX-License-Identifier: GPL-3.0-or-later

//! The rows of a list from one frame to the next: which arrive, which leave and which change
//! place. Whoever draws the list says what is in it now; what is gone is kept a moment, with
//! the face it had, to be painted while it goes.
//!
//! A row is known by the part of the list it is in and its own key, so one that changes part
//! leaves the one and arrives in the other.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::component::StyledExt as _;
use gpui_kit::prelude::*;
use gpui_kit::{Bounds, Div, Pixels, ScrollHandle, canvas, div, px};

use crate::design::transitions::{CLOSE, FILL, OPEN, STAGGER, TICK, smooth_out};

/// With more rows than this changing at once, they are simply drawn anew.
const AT_ONCE: usize = 20;

#[derive(Clone, Copy)]
enum Phase {
    There,
    Coming {
        since: Instant,
        open: f32,
        alpha: f32,
    },
    Going {
        since: Instant,
        open: f32,
        alpha: f32,
        /// Time for the box to be seen filling before the row fades.
        hold: Duration,
    },
}

/// How a row is at one instant.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Look {
    /// How much of its height it takes.
    pub open: f32,
    pub alpha: f32,
    /// How far below its place it is painted.
    pub offset: f32,
    /// How much of the box is filled and of its mark drawn, while it is being completed.
    pub check: Option<(f32, f32)>,
    pub moving: bool,
}

const AT_REST: Look = Look {
    open: 1.,
    alpha: 1.,
    offset: 0.,
    check: None,
    moving: false,
};

pub(crate) struct Item<P, K, F> {
    pub part: P,
    pub key: K,
    /// What it was last drawn with.
    pub face: Option<F>,
    /// Its whole height and where it was last painted.
    pub height: Rc<Cell<f32>>,
    pub bounds: Rc<Cell<Bounds<Pixels>>>,
    /// Whether it was moving the last time it was drawn, and whether it is to be in view
    /// when it stops.
    pub was_moving: Rc<Cell<bool>>,
    pub wanted: Rc<Cell<bool>>,
    phase: Phase,
    slide: Option<(f32, Instant)>,
    /// Nobody would see it move.
    hurried: Cell<bool>,
}

fn part_of(since: Instant, now: Instant, duration: Duration) -> f32 {
    (now.saturating_duration_since(since).as_secs_f32() / duration.as_secs_f32()).min(1.)
}

impl<P, K, F> Item<P, K, F> {
    fn new(part: P, key: K, phase: Phase) -> Self {
        Self {
            part,
            key,
            face: None,
            height: Rc::default(),
            bounds: Rc::default(),
            was_moving: Rc::default(),
            wanted: Rc::default(),
            phase,
            slide: None,
            hurried: Cell::new(false),
        }
    }

    pub(crate) fn leaving(&self) -> bool {
        matches!(self.phase, Phase::Going { .. })
    }

    pub(crate) fn look(&self, now: Instant) -> Look {
        if self.hurried.get() {
            let gone = if self.leaving() { 0. } else { 1. };
            return Look {
                open: gone,
                alpha: gone,
                ..AT_REST
            };
        }
        let mut look = AT_REST;
        match self.phase {
            Phase::There => {}
            Phase::Coming { since, open, alpha } => {
                let way = smooth_out(part_of(since, now, OPEN));
                look.open = open + (1. - open) * way;
                look.alpha = alpha + (1. - alpha) * way;
                look.moving = part_of(since, now, OPEN) < 1.;
            }
            Phase::Going {
                since,
                open,
                alpha,
                hold,
            } => {
                let fading = since + hold;
                let closing = fading + CLOSE;
                look.alpha = alpha * (1. - smooth_out(part_of(fading, now, CLOSE)));
                look.open = open * (1. - smooth_out(part_of(closing, now, CLOSE)));
                if !hold.is_zero() {
                    let marked = now.saturating_duration_since(since + STAGGER);
                    look.check = Some((
                        part_of(since, now, FILL),
                        (marked.as_secs_f32() / TICK.as_secs_f32()).min(1.),
                    ));
                }
                look.moving = part_of(closing, now, CLOSE) < 1.;
            }
        }
        if let Some((from, since)) = self.slide {
            let way = part_of(since, now, OPEN);
            look.offset = from * (1. - smooth_out(way));
            look.moving |= way < 1.;
        }
        look
    }

    /// For a row out of view: it is at once where it was going.
    pub(crate) fn hurry(&self) {
        self.hurried.set(true);
    }

    fn done(&self, now: Instant) -> bool {
        !self.look(now).moving
    }

    fn settle(&mut self) {
        self.phase = Phase::There;
        self.slide = None;
        self.hurried.set(false);
    }

    /// The row in its frame: cut to the height it has now, moved and faded as `look` says.
    pub(crate) fn frame(&self, look: Look, content: impl IntoElement) -> Div {
        let (height, bounds) = (self.height.clone(), self.bounds.clone());
        let drawn = self.height.get();
        div()
            .flex_none()
            .v_flex()
            .when(look.open < 1., |this| {
                this.h(px(drawn * look.open)).overflow_hidden()
            })
            .child(
                div()
                    .relative()
                    .flex_none()
                    .v_flex()
                    .when(look.offset != 0., |this| this.top(px(look.offset)))
                    .when(look.alpha < 1., |this| this.opacity(look.alpha))
                    .child(content)
                    .child(
                        canvas(
                            move |drawn, _, _| {
                                height.set(f32::from(drawn.size.height));
                                bounds.set(drawn);
                            },
                            |_, (), _, _| {},
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                    ),
            )
    }

    /// Whether it was last painted outside what `scroll` shows. Never painted, it is not.
    pub(crate) fn out_of_view(&self, scroll: &ScrollHandle) -> bool {
        let (at, view) = (self.bounds.get(), scroll.bounds());
        at.size.width > px(0.) && (at.top() > view.bottom() || at.bottom() < view.top())
    }
}

/// `old` and `new` as one: the order of `new`, with what is only in `old` after whatever it
/// was after.
pub(crate) fn merge<T: Copy + Eq + Hash>(old: &[T], new: &[T]) -> Vec<T> {
    let present: HashSet<T> = new.iter().copied().collect();
    let mut after: HashMap<Option<T>, Vec<T>> = HashMap::new();
    let mut previous = None;
    for &item in old {
        if !present.contains(&item) {
            after.entry(previous).or_default().push(item);
        }
        previous = Some(item);
    }
    fn push<T: Copy + Eq + Hash>(out: &mut Vec<T>, after: &HashMap<Option<T>, Vec<T>>, item: T) {
        out.push(item);
        for &next in after.get(&Some(item)).into_iter().flatten() {
            push(out, after, next);
        }
    }
    let mut out = Vec::with_capacity(new.len() + old.len());
    for &first in after.get(&None).into_iter().flatten() {
        push(&mut out, &after, first);
    }
    for &item in new {
        push(&mut out, &after, item);
    }
    out
}

pub(crate) struct Rows<P, K, F> {
    /// What the rows are of: with another, they are simply drawn.
    context: Option<u64>,
    items: Vec<Item<P, K, F>>,
}

impl<P, K, F> Default for Rows<P, K, F> {
    fn default() -> Self {
        Self {
            context: None,
            items: Vec::new(),
        }
    }
}

impl<P: Copy + Eq + Hash, K: Copy + Eq + Hash, F> Rows<P, K, F> {
    /// The rows there are, those leaving among them, in the order they are drawn.
    pub(crate) fn items(&self) -> &[Item<P, K, F>] {
        &self.items
    }

    pub(crate) fn items_mut(&mut self) -> &mut [Item<P, K, F>] {
        &mut self.items
    }

    /// Forgets the rows leaving that would not be seen to: with nothing painted of them,
    /// nobody asks for the frame that would take them away.
    pub(crate) fn forget_leaving(&mut self, unseen: impl Fn(&Item<P, K, F>) -> bool) {
        self.items.retain(|item| !item.leaving() || !unseen(item));
    }

    /// Takes what is in the list now. `still` settles everything, and `held` says for how long
    /// a row that leaves stays before it fades.
    pub(crate) fn update(
        &mut self,
        context: u64,
        live: &[(P, K)],
        now: Instant,
        still: bool,
        held: impl Fn(&K, Option<&F>) -> Duration,
    ) {
        let first = self.context.replace(context) != Some(context);
        self.items.retain(|item| !item.leaving() || !item.done(now));
        for item in &mut self.items {
            if !item.leaving() && item.done(now) {
                item.settle();
            }
        }
        let is_live: HashSet<(P, K)> = live.iter().copied().collect();
        let old: HashMap<(P, K), usize> = self
            .items
            .iter()
            .enumerate()
            .map(|(at, item)| ((item.part, item.key), at))
            .collect();
        let stays =
            |item: &Item<P, K, F>| !item.leaving() && is_live.contains(&(item.part, item.key));

        // The rows that stay, in the order they had and in the one they have, and how far
        // each was from the top of them.
        let mut was = HashMap::new();
        let mut heights: HashMap<P, (f32, usize)> = HashMap::new();
        for item in self.items.iter().filter(|item| stays(item)) {
            let at = heights.entry(item.part).or_default();
            was.insert((item.part, item.key), *at);
            *at = (at.0 + item.height.get(), at.1 + 1);
        }
        let mut heights: HashMap<P, (f32, usize)> = HashMap::new();
        let mut moved = Vec::new();
        for id in live {
            let Some(&(top, place)) = was.get(id) else {
                continue;
            };
            let at = heights.entry(id.0).or_default();
            if place != at.1 {
                moved.push((*id, top - at.0));
            }
            *at = (at.0 + self.items[old[id]].height.get(), at.1 + 1);
        }

        let arriving = live
            .iter()
            .filter(|id| old.get(id).is_none_or(|&at| self.items[at].leaving()))
            .count();
        let leaving = self
            .items
            .iter()
            .filter(|item| !item.leaving() && !is_live.contains(&(item.part, item.key)))
            .count();
        if first || still || arriving + leaving + moved.len() > AT_ONCE {
            let mut kept: HashMap<(P, K), Item<P, K, F>> = std::mem::take(&mut self.items)
                .into_iter()
                .map(|item| ((item.part, item.key), item))
                .collect();
            self.items = live
                .iter()
                .map(|&(part, key)| {
                    let mut item = kept
                        .remove(&(part, key))
                        .unwrap_or_else(|| Item::new(part, key, Phase::There));
                    item.settle();
                    item
                })
                .collect();
            return;
        }

        for (id, delta) in moved {
            let item = &mut self.items[old[&id]];
            // It goes on from where it is painted now.
            let from = item.look(now).offset + delta;
            item.slide = (from.abs() >= 0.5).then_some((from, now));
        }
        for item in &mut self.items {
            let live = is_live.contains(&(item.part, item.key));
            let look = item.look(now);
            if !live && !item.leaving() {
                item.phase = Phase::Going {
                    since: now,
                    open: look.open,
                    alpha: look.alpha,
                    hold: held(&item.key, item.face.as_ref()),
                };
            } else if live && item.leaving() {
                item.phase = Phase::Coming {
                    since: now,
                    open: look.open,
                    alpha: look.alpha,
                };
            }
            item.hurried.set(false);
        }

        // Part by part, and within each, row by row.
        let mut old_parts: Vec<P> = Vec::new();
        for item in &self.items {
            if old_parts.last() != Some(&item.part) {
                old_parts.push(item.part);
            }
        }
        let mut new_parts: Vec<P> = Vec::new();
        let mut new_rows: HashMap<P, Vec<K>> = HashMap::new();
        for &(part, key) in live {
            if new_parts.last() != Some(&part) {
                new_parts.push(part);
            }
            new_rows.entry(part).or_default().push(key);
        }
        let mut old_rows: HashMap<P, Vec<K>> = HashMap::new();
        for item in &self.items {
            old_rows.entry(item.part).or_default().push(item.key);
        }
        let order: Vec<(P, K)> = merge(&old_parts, &new_parts)
            .into_iter()
            .flat_map(|part| {
                let empty = Vec::new();
                let old = old_rows.get(&part).unwrap_or(&empty);
                let new = new_rows.get(&part).unwrap_or(&empty);
                merge(old, new).into_iter().map(move |key| (part, key))
            })
            .collect();
        let mut kept: HashMap<(P, K), Item<P, K, F>> = std::mem::take(&mut self.items)
            .into_iter()
            .map(|item| ((item.part, item.key), item))
            .collect();
        self.items = order
            .into_iter()
            .map(|(part, key)| {
                kept.remove(&(part, key)).unwrap_or_else(|| {
                    let coming = Phase::Coming {
                        since: now,
                        open: 0.,
                        alpha: 0.,
                    };
                    Item::new(part, key, coming)
                })
            })
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::merge;

    #[test]
    fn what_is_gone_stays_after_what_it_was_after() {
        assert_eq!(merge(&[1, 2, 3, 4], &[1, 3, 4]), [1, 2, 3, 4]);
        // 2 was after 1, and 1 was first: they stay at the start.
        assert_eq!(merge(&[1, 2, 3, 4], &[4, 5, 3]), [1, 2, 4, 5, 3]);
        assert_eq!(merge(&[1, 2, 3], &[]), [1, 2, 3]);
        assert_eq!(merge(&[1, 2, 3], &[0, 2]), [1, 0, 2, 3]);
    }
}
