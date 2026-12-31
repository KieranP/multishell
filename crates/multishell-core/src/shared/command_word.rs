//! A choice the command line names by one word.

use strum::VariantArray;

pub trait CommandWord: VariantArray + Copy {
    fn word(self) -> &'static str;

    fn from_word(word: &str) -> Option<Self> {
        Self::VARIANTS.iter().copied().find(|it| it.word() == word)
    }

    /// Every word, joined by commas, as an error lists them.
    fn word_list() -> String {
        let words: Vec<&str> = Self::VARIANTS.iter().map(|it| it.word()).collect();
        words.join(", ")
    }
}
