//! A diff's rows as plain values: how they are built and coloured, and what is
//! found, selected, stepped to and kept in place among them. Nothing here draws.

pub(super) mod change_anchor;
pub(super) mod change_steps;
pub(super) mod diff_rows;
pub(super) mod find_matches;
pub(super) mod row_gaps;
pub(super) mod scroll_place;
mod side_spans;
pub(super) mod text_selection;
mod word_diff;
