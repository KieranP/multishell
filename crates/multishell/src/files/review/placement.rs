//! The rows a comment's card or the composer opens under.

use std::collections::HashMap;
use std::ops::RangeInclusive;

use multishell_core::model::review_comment::{DiffSide, ReviewCommentId};

use crate::files::diff_rows::DiffRow;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CardKey {
    Comment(ReviewCommentId),
    Composer,
}

/// A card and the lines it is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CardLines {
    pub(crate) card: CardKey,
    pub(crate) side: DiffSide,
    pub(crate) lines: RangeInclusive<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CardPlacement {
    pub(crate) card: CardKey,
    pub(crate) after_row: usize,
}

/// Top to bottom, cards under one row in the order given. Lines past the
/// side's end, which a missed quote leaves, sit under its last line.
pub(crate) fn placements(cards: &[CardLines], rows: &[DiffRow]) -> Vec<CardPlacement> {
    if cards.is_empty() {
        return Vec::new();
    }
    let last_line = |side| {
        rows.iter()
            .rev()
            .find(|row| row.is_on(side))
            .and_then(|row| row.number_on(side))
    };
    let wanted: Vec<(CardKey, DiffSide, u32)> = cards
        .iter()
        .filter_map(|it| {
            let line = (*it.lines.end()).min(last_line(it.side)?);
            Some((it.card, it.side, line))
        })
        .collect();
    // Only the numbers the cards name are kept: a 1 MiB file has tens of thousands of rows.
    let mut row_of: HashMap<(DiffSide, u32), usize> = HashMap::new();
    for (index, row) in rows.iter().enumerate() {
        for (_, side, line) in &wanted {
            if row.is_on(*side) && row.number_on(*side) == Some(*line) {
                row_of.insert((*side, *line), index);
            }
        }
    }
    let mut placed: Vec<CardPlacement> = wanted
        .iter()
        .filter_map(|(card, side, line)| {
            let after_row = *row_of.get(&(*side, *line))?;
            Some(CardPlacement {
                card: *card,
                after_row,
            })
        })
        .collect();
    placed.sort_by_key(|it| it.after_row);
    placed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::diff_rows::tests::patched_rows;

    fn on(side: DiffSide, lines: RangeInclusive<u32>) -> CardLines {
        CardLines {
            card: CardKey::Comment(ReviewCommentId::new()),
            side,
            lines,
        }
    }

    fn rows_under(cards: &[CardLines], lines: &[&str]) -> Vec<Option<usize>> {
        let placed = placements(cards, &patched_rows(lines).unified);
        cards
            .iter()
            .map(|card| {
                let found = placed.iter().find(|it| it.card == card.card);
                found.map(|it| it.after_row)
            })
            .collect()
    }

    #[test]
    fn a_card_opens_under_its_last_line_on_its_own_side() {
        let cards = [
            on(DiffSide::Committed, 2..=2),
            on(DiffSide::OnDisk, 1..=2),
            on(DiffSide::OnDisk, 3..=3),
        ];

        let rows = rows_under(&cards, &[" a", "-b", "+B", " c"]);

        assert_eq!(rows, [Some(1), Some(2), Some(3)]);
    }

    #[test]
    fn lines_past_the_files_end_sit_under_its_last_and_an_emptied_side_places_none() {
        let cards = [
            on(DiffSide::OnDisk, 40..=44),
            on(DiffSide::Committed, 1..=9),
        ];

        assert_eq!(rows_under(&cards, &["+a", "+b"]), [Some(1), None]);
    }

    #[test]
    fn cards_under_one_row_keep_their_order_after_those_above() {
        let cards = [
            on(DiffSide::OnDisk, 2..=2),
            on(DiffSide::OnDisk, 1..=2),
            on(DiffSide::OnDisk, 1..=1),
        ];

        let placed = placements(&cards, &patched_rows(&[" a", " b"]).unified);

        let order: Vec<CardKey> = placed.iter().map(|it| it.card).collect();
        assert_eq!(order, [cards[2].card, cards[0].card, cards[1].card]);
    }
}
