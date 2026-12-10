//! What a typed value means once its blank edges are gone. Two widths of
//! blank, as a field that takes one line and a script that takes many differ.

/// A space or a tab, or any other space separator; not a line break.
pub(crate) fn is_space(character: char) -> bool {
    character.is_whitespace()
        && !matches!(
            character,
            '\n' | '\u{0B}' | '\u{0C}' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}'
        )
}

pub(crate) fn trimmed_spaces(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// Trimmed of spaces and tabs, line breaks kept, or `None` where nothing is left.
pub(crate) fn trimmed_or_none(text: &str) -> Option<&str> {
    Some(trimmed_spaces(text)).filter(|it| !it.is_empty())
}

/// Trimmed of every blank, line breaks too, or `None` where nothing is left.
pub(crate) fn trimmed_of_all_whitespace_or_none(text: &str) -> Option<&str> {
    Some(text.trim()).filter(|it| !it.is_empty())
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
}
