//! Text folded for matching, as the sidebar's filter folds it, with each
//! folded letter traced back to the character it came from.

use multishell_core::shared::text::folded;
use unicode_segmentation::UnicodeSegmentation;

/// Case and accents set aside, and ß as the two letters it folds to, so
/// `strasse` finds `Straße`.
pub(super) fn folded_for_matching(text: &str) -> String {
    folded(text).replace('ß', "ss")
}

/// A title's characters folded, each folded letter beside the offset of the
/// character it came from, counted as a reader counts characters.
pub(super) struct FoldedCharacters {
    pub(super) letters: Vec<char>,
    pub(super) source_offsets: Vec<usize>,
}

impl FoldedCharacters {
    pub(super) fn new(text: &str) -> FoldedCharacters {
        let mut letters = Vec::new();
        let mut source_offsets = Vec::new();
        for (offset, character) in text.graphemes(true).enumerate() {
            for letter in folded_for_matching(character).chars() {
                letters.push(letter);
                source_offsets.push(offset);
            }
        }
        FoldedCharacters {
            letters,
            source_offsets,
        }
    }
}

/// How many characters `text` has as a reader counts them.
pub(super) fn character_count(text: &str) -> usize {
    text.graphemes(true).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_letter_folding_to_two_traces_both_back_to_itself() {
        let folded = FoldedCharacters::new("Straße");
        assert_eq!(folded.letters.iter().collect::<String>(), "strasse");
        assert_eq!(folded.source_offsets, [0, 1, 2, 3, 4, 4, 5]);
    }

    #[test]
    fn a_decomposed_accent_is_one_character_and_folds_away() {
        let folded = FoldedCharacters::new("cafe\u{301}");
        assert_eq!(folded.letters.iter().collect::<String>(), "cafe");
        assert_eq!(character_count("cafe\u{301}"), 4);
    }
}
