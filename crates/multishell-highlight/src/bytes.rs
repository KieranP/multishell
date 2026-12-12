//! Byte tests and walks more than one scanner here shares. Every scanner compares ASCII alone,
//! so a byte of a multi-byte character never matches one.

use std::ops::Range;

pub(crate) fn is_line_break(byte: u8) -> bool {
    matches!(byte, b'\n' | b'\r')
}

/// HTML's ASCII whitespace, form feed included; JavaScript's U+000B, U+00A0 and U+FEFF are not,
/// so a block head spaced with them is not cut.
pub(crate) fn is_html_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | 0x0C | b'\r')
}

/// What CommonMark counts as a block's indent.
pub(crate) fn is_indent(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t')
}

/// Just past the first `closing` at or after `start`, or the end where none follows, as an
/// unclosed comment or tag runs to the end of the file.
pub(crate) fn index_past(bytes: &[u8], closing: &[u8], start: usize) -> usize {
    bytes
        .get(start..)
        .and_then(|rest| {
            rest.windows(closing.len())
                .position(|window| window == closing)
        })
        .map_or(bytes.len(), |offset| start + offset + closing.len())
}

/// `text` with each character that meets one of `ranges` a space a byte, but where `keeps` it,
/// so every offset is the text's. A range cutting a character blanks it whole.
pub(crate) fn blanked(
    text: &str,
    ranges: impl IntoIterator<Item = Range<usize>>,
    keeps: impl Fn(char) -> bool,
) -> String {
    let mut is_blank = vec![false; text.len()];
    for range in ranges {
        let end = range.end.min(text.len());
        let start = range.start.min(end);
        is_blank[start..end].fill(true);
    }
    let mut blanked = String::with_capacity(text.len());
    for (index, character) in text.char_indices() {
        let width = character.len_utf8();
        if !keeps(character) && is_blank[index..index + width].contains(&true) {
            blanked.extend(std::iter::repeat_n(' ', width));
        } else {
            blanked.push(character);
        }
    }
    blanked
}

/// Each line's range without its `\n`; a last `\n` starts no empty line after it.
pub(crate) fn lines(bytes: &[u8]) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut start = 0;
    std::iter::from_fn(move || {
        if start >= bytes.len() {
            return None;
        }
        let end = bytes[start..]
            .iter()
            .position(|&byte| byte == b'\n')
            .map_or(bytes.len(), |offset| start + offset);
        let line = start..end;
        start = end + 1;
        Some(line)
    })
}

#[cfg(test)]
mod tests {
    use std::iter::once;

    use super::blanked;

    #[test]
    fn a_blanked_range_becomes_a_space_a_byte_and_kept_characters_stay() {
        assert_eq!(blanked("ab\ncd", once(0..4), |c| c == '\n'), "  \n d");
    }

    #[test]
    fn a_range_cutting_a_character_blanks_it_whole_and_keeps_the_length() {
        let text = "aé b";

        assert_eq!(blanked(text, once(2..3), |_| false), "a   b");
        assert_eq!(blanked(text, once(2..3), |_| false).len(), text.len());
    }

    #[test]
    fn a_range_past_the_end_blanks_to_the_end() {
        assert_eq!(blanked("abc", [1..10, 20..30], |_| false), "a  ");
    }
}
