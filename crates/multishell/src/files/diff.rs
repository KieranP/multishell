//! A diff's rows as plain values: how they are built and coloured, and what is
//! found, selected, stepped to and kept in place among them. Nothing here draws.

pub(super) mod across_layouts;
pub(super) mod caret_movement;
pub(super) mod change_anchor;
pub(super) mod change_steps;
mod cut_line;
pub(super) mod diff_rows;
pub(super) mod find_matches;
pub(super) mod layers;
pub(super) mod row_gaps;
pub(super) mod rows_column;
pub(super) mod scroll_place;
mod side_spans;
pub(super) mod text_selection;
mod word_diff;
