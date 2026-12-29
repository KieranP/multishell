use std::ops::Range;

use multishell_core::shared::text::utf16_length;

/// `ranges` of bytes of `text`, leftmost first and apart, in the units JavaScript counts in.
pub(super) fn utf16_ranges<'ranges>(
    text: &str,
    ranges: impl Iterator<Item = &'ranges Range<usize>>,
) -> Vec<Range<usize>> {
    let (mut offset, mut units) = (0, 0);
    let mut units_at = |next: usize| {
        let between = text.get(offset..next).unwrap_or_default();
        units += utf16_length(between);
        offset = next;
        units
    };
    ranges
        .map(|range| units_at(range.start)..units_at(range.end))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_letter_past_the_basic_plane_counts_twice_and_an_accented_one_once() {
        let text = "a\u{1F600}\u{E9}bb\u{1F600}b";
        let bytes: Vec<_> = text.match_indices('b').map(|(at, _)| at..at + 1).collect();

        let units = utf16_ranges(text, bytes.iter());

        assert_eq!(units, [4..5, 5..6, 8..9]);
        assert!(utf16_ranges(text, [].iter()).is_empty());
    }
}
