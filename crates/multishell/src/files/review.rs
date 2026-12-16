//! Review comments on a file's rows: the composer, the cards and how each
//! keeps to its lines. See Docs/design/files/review-comments.md.

mod anchoring;
mod cards;
mod comment_menu;
mod comment_on_lines;
mod composer;
mod gutter_mark;
mod line_selection;
mod placement;
mod reveal;
#[cfg(test)]
pub(super) mod test_support;

pub(super) use anchoring::{follow_comments, nearest_block, scope_read_against};
pub(super) use cards::{CARD_MARGIN, CARD_SIDE_MARGIN, card};
pub(super) use comment_menu::comment_items;
pub(crate) use comment_on_lines::{UncommentableLines, comment_on_lines};
pub(crate) use composer::HostsReviewCards;
pub(super) use composer::{ReviewComposer, take_keyboard_from_composer};
pub(super) use gutter_mark::{
    GutterMark, GutterMarkColors, GutterPointer, GutterSpot, gutter_at, gutter_mark, plus_width,
};
pub(super) use line_selection::{LineSelection, line_selection};
#[cfg(test)]
pub(super) use placement::CardPlacement;
pub(super) use placement::{CardKey, PlacedCard};
pub(super) use reveal::scroll_showing;
