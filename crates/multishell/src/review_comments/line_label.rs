//! How a comment's lines are named, on its card and over the composer.

use std::ops::RangeInclusive;

use multishell_core::model::review_comment::DiffSide;

use crate::words::t;

/// "Line 811", "Lines 58–61", "Removed line 806".
pub(crate) fn line_label(side: DiffSide, lines: &RangeInclusive<u32>) -> String {
    let (first, last) = (*lines.start(), *lines.end());
    match (side, first == last) {
        (DiffSide::OnDisk, true) => t!("review-line", line = first),
        (DiffSide::OnDisk, false) => t!("review-lines", first = first, last = last),
        (DiffSide::Committed, true) => t!("review-removed-line", line = first),
        (DiffSide::Committed, false) => t!("review-removed-lines", first = first, last = last),
    }
}

/// "Comment on lines 806–810".
pub(crate) fn composer_label(side: DiffSide, lines: &RangeInclusive<u32>) -> String {
    let (first, last) = (*lines.start(), *lines.end());
    match (side, first == last) {
        (DiffSide::OnDisk, true) => t!("review-composer-line", line = first),
        (DiffSide::OnDisk, false) => t!("review-composer-lines", first = first, last = last),
        (DiffSide::Committed, true) => t!("review-composer-removed-line", line = first),
        (DiffSide::Committed, false) => {
            t!("review-composer-removed-lines", first = first, last = last)
        }
    }
}
