//! The switcher's typed text as words, each folded once.

use super::folding::folded_for_matching;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SwitcherQuery {
    /// Each word folded whole, for the search through file paths.
    pub(super) folded_words: Vec<String>,
    /// Each word as its folded letters, for the match through a title.
    pub(super) words: Vec<Vec<char>>,
}

impl SwitcherQuery {
    pub(crate) fn new(text: &str) -> SwitcherQuery {
        let folded_words: Vec<String> = text.split_whitespace().map(folded_for_matching).collect();
        let words = folded_words
            .iter()
            .map(|word| word.chars().collect())
            .collect();
        SwitcherQuery {
            folded_words,
            words,
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.words.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_of_only_spaces_is_no_query() {
        assert!(SwitcherQuery::new("   ").is_empty());
        assert_eq!(
            SwitcherQuery::new(" Port  FIX ").folded_words,
            ["port", "fix"]
        );
    }
}
