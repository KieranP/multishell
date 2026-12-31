//! What a typed value means once its blank edges are gone. Two widths of
//! blank, as a field that takes one line and a script that takes many differ.

use crate::shared::text::{is_space, is_space_or_line_break};

/// Trimmed of spaces and tabs, line breaks kept.
pub fn trimmed_spaces(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// Trimmed of spaces and tabs, line breaks kept, or `None` where nothing is left.
pub(crate) fn trimmed_or_none(text: &str) -> Option<&str> {
    Some(trimmed_spaces(text)).filter(|it| !it.is_empty())
}

/// Trimmed of every blank, line breaks too.
pub fn trimmed_of_all_whitespace(text: &str) -> &str {
    text.trim_matches(is_space_or_line_break)
}

/// `trimmed_of_all_whitespace`, or `None` where nothing is left.
pub fn trimmed_of_all_whitespace_or_none(text: &str) -> Option<&str> {
    Some(trimmed_of_all_whitespace(text)).filter(|it| !it.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_break_is_kept_by_the_narrow_trim_and_dropped_by_the_wide_one() {
        assert_eq!(trimmed_or_none(" \tx\n "), Some("x\n"));
        assert_eq!(trimmed_or_none("\u{a0}\u{3000}"), None);
        assert_eq!(trimmed_or_none("\n"), Some("\n"));
        assert_eq!(trimmed_of_all_whitespace_or_none(" \n\r\t"), None);
        assert_eq!(trimmed_of_all_whitespace_or_none("\u{2028}x "), Some("x"));
    }

    #[test]
    fn a_zero_width_space_at_an_edge_is_dropped_by_both_and_kept_inside() {
        let pasted = "\u{200b}a\u{200b}b \u{200b}";
        assert_eq!(trimmed_or_none(pasted), Some("a\u{200b}b"));
        assert_eq!(
            trimmed_of_all_whitespace_or_none(pasted),
            Some("a\u{200b}b")
        );
        assert_eq!(trimmed_or_none("\u{200b}"), None);
    }
}
