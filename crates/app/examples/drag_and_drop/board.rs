// SPDX-License-Identifier: GPL-3.0-or-later

//! Pure board model: ordering and drop-position maths, with no GPUI types.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CardId(pub u32);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub id: CardId,
    pub title: String,
    /// Lines below the title; gives cards different heights.
    pub extra_lines: u8,
}

#[derive(Clone, Debug)]
pub struct Column {
    pub title: &'static str,
    pub cards: Vec<Card>,
}

#[derive(Clone, Debug)]
pub struct Board {
    pub columns: Vec<Column>,
}

/// `index` is a gap between cards, counted before the dragged card is removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    pub column: usize,
    pub index: usize,
}

impl Board {
    pub fn demo() -> Self {
        let card = |id: u32, title: &str| Card {
            id: CardId(id),
            title: format!("{title} {id}"),
            extra_lines: (id % 3) as u8,
        };
        Self {
            columns: vec![
                Column {
                    title: "Pendiente",
                    cards: (1..=30).map(|id| card(id, "Tarea")).collect(),
                },
                Column {
                    title: "En curso",
                    cards: (101..=104).map(|id| card(id, "Tarea")).collect(),
                },
                Column {
                    title: "Hecho",
                    cards: Vec::new(),
                },
            ],
        }
    }

    /// Where the card is now (its real index, not a gap).
    pub fn locate(&self, card: CardId) -> Option<Position> {
        self.columns.iter().enumerate().find_map(|(column, col)| {
            col.cards
                .iter()
                .position(|c| c.id == card)
                .map(|index| Position { column, index })
        })
    }

    /// Dropping into one of the two gaps next to the card itself changes nothing.
    pub fn is_noop(&self, card: CardId, to: Position) -> bool {
        match self.locate(card) {
            Some(from) => {
                from.column == to.column && (to.index == from.index || to.index == from.index + 1)
            }
            None => true,
        }
    }

    /// Returns false when nothing changed.
    pub fn move_card(&mut self, card: CardId, to: Position) -> bool {
        if to.column >= self.columns.len() || self.is_noop(card, to) {
            return false;
        }
        let Some(from) = self.locate(card) else {
            return false;
        };
        let moved = self.columns[from.column].cards.remove(from.index);
        let target = &mut self.columns[to.column].cards;
        let mut index = to.index;
        // Removing the card shifted every later gap in its own column.
        if from.column == to.column && index > from.index {
            index -= 1;
        }
        target.insert(index.min(target.len()), moved);
        true
    }
}

/// Gap under the pointer for cards given as `(top, height)` in order. Above a card's
/// middle is before it, below is after it, so the spaces between cards belong to the
/// nearest card half.
pub fn drop_index(slots: &[(f32, f32)], y: f32) -> usize {
    slots
        .iter()
        .position(|&(top, height)| y < top + height / 2.)
        .unwrap_or(slots.len())
}

/// Distance from a column edge, in pixels, where automatic scrolling starts.
pub const EDGE_ZONE: f32 = 48.;
/// Speed at the very edge, in pixels per second.
pub const MAX_SPEED: f32 = 1200.;

/// Signed speed in px/s (negative scrolls up) for a pointer at `y` over a viewport
/// spanning `top..bottom`. Grows linearly with the closeness to the edge.
pub fn autoscroll_velocity(y: f32, top: f32, bottom: f32) -> f32 {
    let depth = |d: f32| (d / EDGE_ZONE).clamp(0., 1.);
    if y < top + EDGE_ZONE {
        -MAX_SPEED * depth(top + EDGE_ZONE - y)
    } else if y > bottom - EDGE_ZONE {
        MAX_SPEED * depth(y - (bottom - EDGE_ZONE))
    } else {
        0.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(board: &Board, column: usize) -> Vec<u32> {
        board.columns[column].cards.iter().map(|c| c.id.0).collect()
    }

    fn all_ids(board: &Board) -> Vec<u32> {
        let mut all: Vec<u32> = (0..board.columns.len())
            .flat_map(|c| ids(board, c))
            .collect();
        all.sort_unstable();
        all
    }

    fn pos(column: usize, index: usize) -> Position {
        Position { column, index }
    }

    #[test]
    fn moving_down_in_the_same_column() {
        let mut b = Board::demo();
        assert!(b.move_card(CardId(1), pos(0, 4)));
        assert_eq!(&ids(&b, 0)[..5], [2, 3, 4, 1, 5]);
    }

    #[test]
    fn moving_up_in_the_same_column() {
        let mut b = Board::demo();
        assert!(b.move_card(CardId(5), pos(0, 1)));
        assert_eq!(&ids(&b, 0)[..5], [1, 5, 2, 3, 4]);
    }

    #[test]
    fn moving_to_the_very_end_of_the_same_column() {
        let mut b = Board::demo();
        assert!(b.move_card(CardId(1), pos(0, 30)));
        assert_eq!(ids(&b, 0).last(), Some(&1));
        assert_eq!(ids(&b, 0).len(), 30);
    }

    #[test]
    fn moving_to_start_middle_and_end_of_another_column() {
        for (index, expected) in [
            (0, vec![1, 101, 102, 103, 104]),
            (2, vec![101, 102, 1, 103, 104]),
            (4, vec![101, 102, 103, 104, 1]),
        ] {
            let mut b = Board::demo();
            assert!(b.move_card(CardId(1), pos(1, index)));
            assert_eq!(ids(&b, 1), expected);
            assert_eq!(ids(&b, 0).len(), 29);
            assert!(!ids(&b, 0).contains(&1));
        }
    }

    #[test]
    fn moving_into_the_empty_column() {
        let mut b = Board::demo();
        assert!(b.move_card(CardId(7), pos(2, 0)));
        assert_eq!(ids(&b, 2), [7]);
    }

    #[test]
    fn moving_the_last_card_out_leaves_an_empty_column() {
        let mut b = Board::demo();
        b.move_card(CardId(7), pos(2, 0));
        assert!(b.move_card(CardId(7), pos(0, 0)));
        assert!(b.columns[2].cards.is_empty());
    }

    #[test]
    fn dropping_in_the_same_place_changes_nothing() {
        let mut b = Board::demo();
        let before = ids(&b, 0);
        // Both gaps next to card 3 (index 2).
        assert!(!b.move_card(CardId(3), pos(0, 2)));
        assert!(!b.move_card(CardId(3), pos(0, 3)));
        assert_eq!(ids(&b, 0), before);
        assert!(b.is_noop(CardId(3), pos(0, 2)));
        assert!(!b.is_noop(CardId(3), pos(0, 4)));
        assert!(!b.is_noop(CardId(3), pos(1, 2)));
    }

    #[test]
    fn invalid_moves_change_nothing() {
        let mut b = Board::demo();
        assert!(!b.move_card(CardId(999), pos(0, 0)));
        assert!(!b.move_card(CardId(1), pos(9, 0)));
        assert_eq!(all_ids(&b).len(), 34);
    }

    #[test]
    fn no_card_is_lost_or_duplicated() {
        let original = all_ids(&Board::demo());
        let mut b = Board::demo();
        let moves = [
            (1, pos(1, 2)),
            (101, pos(2, 0)),
            (30, pos(0, 0)),
            (2, pos(0, 29)),
            (104, pos(2, 1)),
            (1, pos(0, 5)),
            (15, pos(2, 0)),
            (3, pos(9, 0)),
        ];
        for (id, to) in moves {
            b.move_card(CardId(id), to);
            assert_eq!(all_ids(&b), original, "after moving {id} to {to:?}");
        }
    }

    #[test]
    fn drop_index_uses_the_middle_of_each_card() {
        // Heights differ: 30, 50, 70, with 8 px gaps.
        let slots = [(0., 30.), (38., 50.), (96., 70.)];
        assert_eq!(drop_index(&slots, -10.), 0);
        assert_eq!(drop_index(&slots, 14.), 0);
        assert_eq!(drop_index(&slots, 16.), 1);
        // The gap between cards 0 and 1 goes with the nearer half.
        assert_eq!(drop_index(&slots, 33.), 1);
        assert_eq!(drop_index(&slots, 62.), 1);
        assert_eq!(drop_index(&slots, 64.), 2);
        assert_eq!(drop_index(&slots, 130.), 2);
        assert_eq!(drop_index(&slots, 132.), 3);
        assert_eq!(drop_index(&slots, 500.), 3);
    }

    #[test]
    fn drop_index_on_an_empty_column_is_zero() {
        assert_eq!(drop_index(&[], 123.), 0);
    }

    #[test]
    fn autoscroll_grows_towards_the_edges_and_is_zero_in_the_middle() {
        let (top, bottom) = (100., 700.);
        assert_eq!(autoscroll_velocity(400., top, bottom), 0.);
        assert_eq!(autoscroll_velocity(top + EDGE_ZONE, top, bottom), 0.);
        let near = autoscroll_velocity(top + 40., top, bottom);
        let closer = autoscroll_velocity(top + 10., top, bottom);
        assert!(near < 0. && closer < near);
        assert_eq!(autoscroll_velocity(top - 30., top, bottom), -MAX_SPEED);
        let down = autoscroll_velocity(bottom - 10., top, bottom);
        assert!(down > 0. && down < MAX_SPEED);
        assert_eq!(autoscroll_velocity(bottom + 30., top, bottom), MAX_SPEED);
    }
}
