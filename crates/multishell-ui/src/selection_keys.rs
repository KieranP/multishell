//! Where the keys that go by a word land, and what Shift keeps selected, for a
//! field and for text drawn elsewhere alike.

use unicode_segmentation::UnicodeSegmentation;

/// Shift with a key that goes to an end keeps all that was selected in AppKit,
/// where GTK moves the caret's end past it.
pub const KEEPS_SELECTION_TO_AN_END: bool = cfg!(target_os = "macos");

/// `None` with no word before `offset`.
pub fn previous_word_start(text: &str, offset: usize) -> Option<usize> {
    text.split_word_bound_indices()
        .rfind(|(start, segment)| *start < offset && is_word(segment))
        .map(|(start, _)| start)
}

/// `None` with no word past `offset`.
pub fn next_word_end(text: &str, offset: usize) -> Option<usize> {
    text.split_word_bound_indices()
        .map(|(start, segment)| (start + segment.len(), segment))
        .find(|(end, segment)| *end > offset && is_word(segment))
        .map(|(end, _)| end)
}

/// A segment a word move stops at, rather than a run of spaces or marks.
fn is_word(segment: &str) -> bool {
    segment.chars().any(char::is_alphanumeric)
}
