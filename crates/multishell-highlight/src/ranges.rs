//! Byte ranges in ascending lists whose ends ascend, as kept ranges and blanked ranges are.

use std::ops::Range;

/// The index of the first range ending after `offset`; the length where none does.
pub(crate) fn first_ending_after(ranges: &[Range<usize>], offset: usize) -> usize {
    ranges.partition_point(|range| range.end <= offset)
}

/// Whether one of `ranges` overlaps `range`, or holds it strictly inside where it is empty.
pub(crate) fn meets_any(ranges: &[Range<usize>], range: &Range<usize>) -> bool {
    ranges
        .get(first_ending_after(ranges, range.start))
        .is_some_and(|found| found.start < range.end)
}

/// The non-empty pieces of `range` outside `ranges`, which ascend and do not overlap.
pub(crate) fn subtract(range: &Range<usize>, ranges: &[Range<usize>]) -> Vec<Range<usize>> {
    let mut pieces = Vec::new();
    let mut start = range.start;
    for cut in ranges
        .iter()
        .skip(first_ending_after(ranges, range.start))
        .take_while(|cut| cut.start < range.end)
    {
        if start < cut.start {
            pieces.push(start..cut.start);
        }
        start = start.max(cut.end);
    }
    if start < range.end {
        pieces.push(start..range.end);
    }
    pieces
}

/// `range` moved on by `offset`, as from an injection's own text to its file's.
pub(crate) fn shifted_by(range: &Range<usize>, offset: usize) -> Range<usize> {
    range.start + offset..range.end + offset
}

/// `range` moved back by `offset` and kept inside `0..len`, empty where it falls outside.
pub(crate) fn shifted_back_within(range: &Range<usize>, offset: usize, len: usize) -> Range<usize> {
    let end = range.end.saturating_sub(offset).min(len);
    range.start.saturating_sub(offset).min(end)..end
}

#[cfg(test)]
mod tests {
    use super::{meets_any, subtract};

    const RANGES: [std::ops::Range<usize>; 2] = [2..5, 9..12];

    #[test]
    fn a_range_overlapping_one_of_the_ranges_meets_it() {
        assert!(meets_any(&RANGES, &(4..7)));
        assert!(meets_any(&RANGES, &(0..20)));
    }

    #[test]
    fn a_range_only_touching_or_between_the_ranges_meets_none() {
        assert!(!meets_any(&RANGES, &(5..9)));
        assert!(!meets_any(&RANGES, &(0..2)));
        assert!(!meets_any(&RANGES, &(12..14)));
    }

    #[test]
    fn an_empty_range_meets_one_only_strictly_inside_it() {
        assert!(meets_any(&RANGES, &(3..3)));
        assert!(!meets_any(&RANGES, &(2..2)));
    }

    #[test]
    fn subtracting_leaves_the_pieces_outside_every_range() {
        assert_eq!(subtract(&(0..14), &RANGES), [0..2, 5..9, 12..14]);
        let between = 5..9;
        assert_eq!(subtract(&(3..10), &RANGES), [between]);
        assert!(subtract(&(2..5), &RANGES).is_empty());
    }
}
