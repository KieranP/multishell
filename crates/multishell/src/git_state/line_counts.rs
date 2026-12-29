//! A change's `+N −N`: its words, and how a file's row, a bar and a header draw it.

use std::iter::Sum;

use gpui::{Div, Hsla, SharedString, div, prelude::*, px};
use multishell_platform::{grouped_thousands, grouping_separator};
use multishell_ui::fonts::MONOSPACED_FAMILY;
use multishell_ui::metrics::width_with_gaps;
use multishell_ui::text_width::{TextFace, TextWidth};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use crate::words::t;

const SIDE_GAP: f32 = 5.0;
/// Counts from this many digits are grouped, where `+16621` was hard to
/// read; below it `+1,204` reads no easier.
const GROUPED_FROM: usize = 10_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LineCounts {
    pub(crate) insertions: usize,
    pub(crate) deletions: usize,
}

impl LineCounts {
    pub(crate) fn new(insertions: usize, deletions: usize) -> LineCounts {
        LineCounts {
            insertions,
            deletions,
        }
    }

    pub(crate) fn is_empty(self) -> bool {
        self.insertions == 0 && self.deletions == 0
    }
}

impl Sum for LineCounts {
    fn sum<I: Iterator<Item = LineCounts>>(counts: I) -> LineCounts {
        counts.fold(LineCounts::default(), |total, more| {
            LineCounts::new(
                total.insertions + more.insertions,
                total.deletions + more.deletions,
            )
        })
    }
}

/// `+16,621` and `−10`, as a badge words a change's lines.
pub(crate) fn line_count_words(counts: LineCounts) -> (String, String) {
    let separator = grouping_separator();
    let insertions = line_count_text(counts.insertions, separator);
    let deletions = line_count_text(counts.deletions, separator);
    (
        t!("status-insertions", count = insertions),
        t!("status-deletions", count = deletions),
    )
}

/// `16,621` from five digits, plain below, grouped by the user's `separator`.
fn line_count_text(count: usize, separator: &str) -> String {
    let digits = count.to_string();
    if count < GROUPED_FROM {
        return digits;
    }
    grouped_thousands(&digits, separator)
}

/// In the git colours; a side at zero is left out unless `shows_zero_sides`.
pub(crate) fn line_counts(
    counts: LineCounts,
    shows_zero_sides: bool,
    theme: &Theme,
    size: f32,
) -> Div {
    let git = |key| theme.interface_color(key, InterfaceSection::Git);
    let colors = [InterfaceColorKey::Added, InterfaceColorKey::Removed].map(git);
    line_counts_in(colors, counts, shows_zero_sides, size)
}

/// `line_counts` in the colours given for its insertions and its deletions.
pub(crate) fn line_counts_in(
    [inserted_color, deleted_color]: [Hsla; 2],
    counts: LineCounts,
    shows_zero_sides: bool,
    size: f32,
) -> Div {
    let (inserted, deleted) = line_count_words(counts);
    div()
        .flex_none()
        .flex()
        .flex_row()
        .gap(px(SIDE_GAP))
        .font_family(MONOSPACED_FAMILY)
        .whitespace_nowrap()
        .text_size(px(size))
        .when(shows_zero_sides || counts.insertions > 0, |sides| {
            sides.child(
                div()
                    .text_color(inserted_color)
                    .child(SharedString::from(inserted)),
            )
        })
        .when(shows_zero_sides || counts.deletions > 0, |sides| {
            sides.child(
                div()
                    .text_color(deleted_color)
                    .child(SharedString::from(deleted)),
            )
        })
}

/// What `line_counts` draws across with its zero sides left out.
pub(crate) fn line_counts_width(counts: LineCounts, size: f32, width_of: TextWidth) -> f32 {
    let (inserted, deleted) = line_count_words(counts);
    let sides = [(counts.insertions, inserted), (counts.deletions, deleted)]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(_, text)| width_of(&text, TextFace::Monospaced, size));
    width_with_gaps(sides, SIDE_GAP)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_are_grouped_from_five_digits() {
        assert_eq!(line_count_text(9_999, ","), "9999");
        assert_eq!(line_count_text(16_621, ","), "16,621");
        assert_eq!(line_count_text(1_234_567, ","), "1,234,567");
    }

    #[test]
    fn counts_are_grouped_with_the_locales_separator() {
        assert_eq!(line_count_text(16_621, "."), "16.621");
        assert_eq!(
            line_count_text(1_234_567, "\u{202F}"),
            "1\u{202F}234\u{202F}567"
        );
    }
}
