//! Where review's cards part a file tab's rows. Every row of the list is one
//! slot and a gap whole slots more, so the list stays one of equal heights.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct RowGaps {
    /// By row, each row once.
    gaps: Vec<Gap>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Gap {
    after_row: usize,
    slots: usize,
    slots_before: usize,
}

impl Gap {
    fn start(&self) -> usize {
        self.after_row + 1 + self.slots_before
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Slot {
    Row(usize),
    /// `depth` slots into the gap under `after_row`.
    Gap {
        after_row: usize,
        depth: usize,
    },
}

impl RowGaps {
    /// `gaps` as a row and the slots open under it, in the order of their rows.
    pub(super) fn new(gaps: impl IntoIterator<Item = (usize, usize)>) -> RowGaps {
        let mut slots_before = 0;
        let gaps = gaps
            .into_iter()
            .map(|(after_row, slots)| {
                let gap = Gap {
                    after_row,
                    slots,
                    slots_before,
                };
                slots_before += slots;
                gap
            })
            .collect();
        RowGaps { gaps }
    }

    /// Every gap's slots together.
    pub(super) fn slot_count(&self) -> usize {
        self.gaps
            .last()
            .map_or(0, |last| last.slots_before + last.slots)
    }

    pub(super) fn slot_of(&self, row: usize) -> usize {
        let above = self.gaps.partition_point(|gap| gap.after_row < row);
        let slots = above
            .checked_sub(1)
            .and_then(|last| self.gaps.get(last))
            .map_or(0, |gap| gap.slots_before + gap.slots);
        row + slots
    }

    pub(super) fn at(&self, slot: usize) -> Slot {
        let reached = self.gaps.partition_point(|gap| gap.start() <= slot);
        let Some(gap) = reached.checked_sub(1).and_then(|last| self.gaps.get(last)) else {
            return Slot::Row(slot);
        };
        let depth = slot - gap.start();
        if depth < gap.slots {
            Slot::Gap {
                after_row: gap.after_row,
                depth,
            }
        } else {
            Slot::Row(slot - gap.slots_before - gap.slots)
        }
    }

    /// How many rows start above `slot`.
    pub(super) fn rows_before(&self, slot: usize) -> usize {
        match self.at(slot) {
            Slot::Row(row) => row,
            Slot::Gap { after_row, .. } => after_row + 1,
        }
    }

    /// The row, and how far down it, at a place among the slots; a place in a
    /// gap is the top of the row after.
    pub(super) fn row_place(&self, slot_place: f64) -> f64 {
        let (slot, cut) = split_place(slot_place);
        match self.at(slot) {
            Slot::Row(row) => row as f64 + cut,
            Slot::Gap { after_row, .. } => (after_row + 1) as f64,
        }
    }

    pub(super) fn slot_place(&self, row_place: f64) -> f64 {
        let (row, cut) = split_place(row_place);
        self.slot_of(row) as f64 + cut
    }

    /// Where the rows at `slot_place` are once the gaps are `next`: a row stays
    /// put, as does a place in a gap that stays open.
    pub(super) fn carried_to(&self, next: &RowGaps, slot_place: f64) -> f64 {
        let (slot, cut) = split_place(slot_place);
        if let Slot::Gap { after_row, depth } = self.at(slot)
            && let Some(gap) = next.gaps.iter().find(|gap| gap.after_row == after_row)
        {
            return (gap.start() as f64 + depth as f64 + cut).min((gap.start() + gap.slots) as f64);
        }
        next.slot_place(self.row_place(slot_place))
    }
}

fn split_place(place: f64) -> (usize, f64) {
    let whole = place.max(0.0).floor();
    (whole as usize, place.max(0.0) - whole)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_and_slots_convert_both_ways_past_every_gap() {
        let gaps = RowGaps::new([(1, 3), (4, 2)]);

        assert_eq!(gaps.slot_count(), 5);
        for row in 0..8 {
            assert_eq!(gaps.at(gaps.slot_of(row)), Slot::Row(row), "{row}");
        }
        let in_gap = |slot| match gaps.at(slot) {
            Slot::Gap { after_row, depth } => Some((after_row, depth)),
            Slot::Row(_) => None,
        };
        let found: Vec<_> = (0..12).filter_map(in_gap).collect();
        assert_eq!(found, [(1, 0), (1, 1), (1, 2), (4, 0), (4, 1)]);
        assert_eq!(gaps.rows_before(3), 2);
    }

    #[test]
    fn the_row_at_the_top_stays_put_as_a_gap_opens_above_it_or_closes() {
        let (closed, open) = (RowGaps::default(), RowGaps::new([(2, 4)]));

        assert_eq!(closed.carried_to(&open, 10.5), 14.5);
        assert_eq!(open.carried_to(&closed, 14.5), 10.5);
        assert_eq!(closed.carried_to(&open, 1.5), 1.5);
    }

    #[test]
    fn a_top_inside_a_gap_stays_there_while_it_is_open_and_goes_to_the_row_after_once_closed() {
        let open = RowGaps::new([(2, 4)]);

        assert_eq!(open.carried_to(&RowGaps::new([(0, 1), (2, 6)]), 5.5), 6.5);
        assert_eq!(open.carried_to(&RowGaps::new([(2, 1)]), 5.5), 4.0);
        assert_eq!(open.carried_to(&RowGaps::default(), 5.5), 3.0);
    }
}
