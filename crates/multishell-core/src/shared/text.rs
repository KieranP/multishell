//! Small string rules more than one crate or module reads.

use caseless::Caseless;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;
use unicode_segmentation::UnicodeSegmentation;

/// An ASCII letter or digit, `-` or `_`: safe in a file name and a socket path.
pub fn is_portable_name_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '-' || character == '_'
}

/// The first `max_length` characters of `text` as a reader counts them, each one a
/// file name or socket path cannot hold made `-`.
pub fn portable_name(text: &str, max_length: usize) -> String {
    text.graphemes(true)
        .take(max_length)
        .map(|it| match it.chars().all(is_portable_name_character) {
            true => it,
            false => "-",
        })
        .collect()
}

const BYTE_ORDER_MARK: &str = "\u{feff}";

/// Some editors open a file with one, which `serde_json` refuses.
pub fn without_byte_order_mark(text: &str) -> &str {
    text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(text)
}

pub fn bytes_without_byte_order_mark(utf8: &[u8]) -> &[u8] {
    utf8.strip_prefix(BYTE_ORDER_MARK.as_bytes())
        .unwrap_or(utf8)
}

/// FNV-1a of the UTF-8, the same every launch, which `std`'s hasher is not.
pub fn stable_hash(text: &str) -> u32 {
    text.bytes().fold(2_166_136_261, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(16_777_619)
    })
}

pub fn slash_separated_parts(path: &str) -> Vec<&str> {
    path.split('/').filter(|part| !part.is_empty()).collect()
}

/// tcsh refuses a line break inside quotes and inside a quoted variable
/// read alike, so a value a shell line reads goes to every shell as one line.
pub(crate) fn one_line(text: &str) -> String {
    text.split(is_line_break)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// `\r\n` and `\r` each as `\n`.
pub fn with_newline_breaks(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Every break a reader may honour ends a line, where `str::lines` knows `\n`
/// and `\r\n` only.
pub fn lines_of_any_break(text: &str) -> Vec<String> {
    text.replace("\r\n", "\n")
        .split(is_line_break)
        .map(str::to_owned)
        .collect()
}

fn is_line_break(character: char) -> bool {
    matches!(
        character,
        '\n' | '\u{b}' | '\u{c}' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// A web page's copied text can end in one, and Unicode calls it no white space.
const ZERO_WIDTH_SPACE: char = '\u{200b}';

pub(crate) fn is_space_or_line_break(character: char) -> bool {
    character.is_whitespace() || character == ZERO_WIDTH_SPACE
}

/// A space or a tab, or any other space separator; not a line break.
pub(crate) fn is_space(character: char) -> bool {
    is_space_or_line_break(character) && !is_line_break(character)
}

/// The grammar `/etc/shells` and a worktree's file lists share: an entry a line, trimmed,
/// without blanks or `#` lines.
pub fn listed_entries(list: &str) -> impl Iterator<Item = &str> {
    list.split(is_line_break)
        .map(|line| line.trim_matches(is_space))
        .filter(|entry| !entry.is_empty() && !entry.starts_with('#'))
}

/// Nothing but spaces: a line break is text, as every typed value's trim keeps it.
pub fn is_blank(text: &str) -> bool {
    text.chars().all(is_space)
}

/// In UTF-16 units, as AppKit and JavaScript count a string.
pub fn utf16_length(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// The byte where `units` UTF-16 units in falls, moved on to a character's start.
pub fn byte_at_utf16(text: &str, units: usize) -> usize {
    let mut counted = 0;
    for (byte, character) in text.char_indices() {
        if counted >= units {
            return byte;
        }
        counted += character.len_utf16();
    }
    text.len()
}

/// The first `limit` characters as a reader counts them, and `…` where any
/// were cut, so a flag or an accented letter is never split.
pub fn truncated(text: &str, limit: usize) -> String {
    match text.grapheme_indices(true).nth(limit) {
        Some((end, _)) => {
            let (kept, _) = text.split_at(end);
            format!("{kept}…")
        }
        None => text.to_owned(),
    }
}

/// Letters that differ only in case, or in how their accents are written, come
/// out the same, as a case-blind APFS disk has it: `ß` as `ss`.
pub fn case_folded(text: &str) -> impl Iterator<Item = char> {
    text.nfd().default_case_fold().nfd()
}

/// Whether `text` holds `part` with case and accents set aside: `Cafe` finds
/// `café`, and `strasse` finds `Straße`.
pub fn folded_contains(text: &str, part: &str) -> bool {
    folded(text).contains(&folded(part))
}

/// Case and accents set aside, as `folded_contains` compares. A letter may fold
/// to several, so an offset into this is none into `text`.
pub fn folded(text: &str) -> String {
    // A filter folds 200,000 paths on a key: 4 ms so, against 170 ms.
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    text.nfd()
        .filter(|character| !is_combining_mark(*character))
        .default_case_fold()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folded_search_sets_case_and_accents_aside() {
        assert!(folded_contains("feat/Café-menu", "cafe"));
        assert!(folded_contains("Widgets", "DGE"));
        assert!(!folded_contains("widgets", "gadget"));
    }

    #[test]
    fn a_folded_search_meets_a_letter_with_the_letters_it_folds_to() {
        for (text, part) in [
            ("Straße", "strasse"),
            ("STRASSE", "straße"),
            ("GROẞ", "gross"),
            ("ﬁle", "File"),
            ("ΟΔΟΣ", "οδός"),
        ] {
            assert!(folded_contains(text, part), "{part} in {text}");
        }
    }

    #[test]
    fn case_folding_meets_a_sharp_s_with_two_and_keeps_accents_apart() {
        let is_same = |a: &str, b: &str| case_folded(a).eq(case_folded(b));
        assert!(is_same("straße", "STRASSE"));
        assert!(is_same("caf\u{e9}", "CAFE\u{301}"));
        assert!(!is_same("café", "cafe"));
    }

    #[test]
    fn a_letter_and_its_combining_marks_are_one_character_of_a_portable_name() {
        assert_eq!(portable_name("cafe\u{301}-menu", 6), "caf--m");
    }

    #[test]
    fn a_portable_name_respells_what_a_socket_path_cannot_hold() {
        assert_eq!(portable_name("feat.two wd", 20), "feat-two-wd");
        assert_eq!(portable_name("abcdef", 3), "abc");
    }

    #[test]
    fn the_stable_hash_is_fnv_1a() {
        assert_eq!(stable_hash(""), 2_166_136_261);
        assert_eq!(stable_hash("a"), 0xe40c_292c);
    }

    #[test]
    fn line_breaks_of_every_kind_become_one_space_and_blank_lines_go() {
        assert_eq!(
            one_line("Fix the redirect.\n\nThen\r\nthe tests.\u{2028}Done"),
            "Fix the redirect. Then the tests. Done"
        );
        assert_eq!(one_line("\n\n"), "");
    }

    #[test]
    fn a_carriage_return_with_or_without_its_newline_is_one_newline() {
        assert_eq!(with_newline_breaks("a\r\nb\rc\nd\r\r\n"), "a\nb\nc\nd\n\n");
    }

    #[test]
    fn a_cut_text_ends_in_an_ellipsis_and_never_splits_a_character() {
        assert_eq!(truncated("abcdef", 3), "abc…");
        assert_eq!(truncated("abc", 3), "abc");
        assert_eq!(truncated("e\u{301}e\u{301}e", 2), "e\u{301}e\u{301}…");
        assert_eq!(truncated("🇳🇿🇳🇿", 1), "🇳🇿…");
    }
}
