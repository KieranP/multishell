//! Small string rules the helper and the app share.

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

/// FNV-1a of the UTF-8, the same every launch, which `std`'s hasher is not.
pub fn stable_hash(text: &str) -> u32 {
    text.bytes().fold(2_166_136_261, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(16_777_619)
    })
}

/// tcsh refuses a line break inside quotes and inside a quoted variable
/// read alike, so a value a shell line reads goes to every shell as one line.
pub fn one_line(text: &str) -> String {
    text.split(is_line_break)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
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

/// The first `limit` characters as a reader counts them, and `…` where any
/// were cut, so a flag or an accented letter is never split.
pub fn truncated(text: &str, limit: usize) -> String {
    match text.grapheme_indices(true).nth(limit) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// Whether `text` holds `part` with case and accents set aside, as Swift's
/// `localizedStandardContains` read: `Cafe` finds `café`.
pub fn folded_contains(text: &str, part: &str) -> bool {
    folded(text).contains(&folded(part))
}

/// Case and accents set aside, as `folded_contains` compares.
pub fn folded(text: &str) -> String {
    text.nfd()
        .filter(|character| !is_combining_mark(*character))
        .flat_map(char::to_lowercase)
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
    fn a_cut_text_ends_in_an_ellipsis_and_never_splits_a_character() {
        assert_eq!(truncated("abcdef", 3), "abc…");
        assert_eq!(truncated("abc", 3), "abc");
        assert_eq!(truncated("e\u{301}e\u{301}e", 2), "e\u{301}e\u{301}…");
        assert_eq!(truncated("🇳🇿🇳🇿", 1), "🇳🇿…");
    }
}
