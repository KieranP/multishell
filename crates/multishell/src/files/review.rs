//! Review comments on a file's rows: the composer, the cards and how each
//! keeps to its lines. See Docs/design/files/review-comments.md.

mod anchoring;
mod cards;
mod composer;
mod gutter_mark;
mod line_selection;
mod placement;

pub(super) use anchoring::{follow_comments, nearest_block};
pub(super) use cards::{CARD_MARGIN, CARD_SIDE_MARGIN, card};
pub(crate) use composer::HostsReviewCards;
pub(super) use composer::ReviewComposer;
pub(super) use gutter_mark::{
    GutterDrag, GutterMark, GutterMarkColors, GutterPointer, gutter_mark, plus_width,
};
pub(super) use line_selection::line_selection;
pub(super) use placement::{CardKey, CardPlacement, placements};
