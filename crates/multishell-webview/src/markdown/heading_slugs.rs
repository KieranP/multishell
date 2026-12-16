use std::collections::HashMap;

use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};

/// github-slugger's ids, so a `#heading` link written against GitHub lands here too. comrak's
/// own keep numbers such as `²` and drop letters such as `Ⓐ`, the opposite of GitHub's.
#[derive(Default)]
pub(super) struct HeadingSlugs {
    repeats: HashMap<String, usize>,
}

impl HeadingSlugs {
    pub(super) fn next_for(&mut self, text: &str) -> String {
        let first = slug(text);
        let mut next = first.clone();
        while self.repeats.contains_key(&next) {
            let count = self.repeats.entry(first.clone()).or_default();
            *count += 1;
            next = format!("{first}-{count}");
        }
        self.repeats.insert(next.clone(), 0);
        next
    }
}

fn slug(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter_map(|character| match character {
            ' ' | '-' => Some('-'),
            _ => is_kept(character).then_some(character),
        })
        .collect()
}

/// Letters, marks, decimal and letter numbers, `_`, and any symbol Unicode calls alphabetic,
/// such as a circled letter.
fn is_kept(character: char) -> bool {
    character.is_alphabetic()
        || matches!(
            character.general_category(),
            GeneralCategory::ConnectorPunctuation
                | GeneralCategory::DecimalNumber
                | GeneralCategory::EnclosingMark
                | GeneralCategory::LetterNumber
                | GeneralCategory::NonspacingMark
                | GeneralCategory::SpacingMark
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slug_is_lowercased_with_punctuation_dropped_and_spaces_hyphened() {
        assert_eq!(slug("Running Locally"), "running-locally");
        assert_eq!(slug("What's new? (v2.0)"), "whats-new-v20");
        assert_eq!(
            slug("snake_case and kebab-case"),
            "snake_case-and-kebab-case"
        );
        assert_eq!(slug("Café über"), "café-über");
    }

    #[test]
    fn a_slug_drops_other_numbers_and_keeps_alphabetic_symbols_as_github_slugger_does() {
        assert_eq!(slug("Step ² setup"), "step--setup");
        assert_eq!(slug("Ⓐ grade"), "ⓐ-grade");
    }

    #[test]
    fn a_repeat_takes_the_next_free_number_as_github_slugger_does() {
        let mut slugs = HeadingSlugs::default();

        assert_eq!(slugs.next_for("Usage"), "usage");
        assert_eq!(slugs.next_for("Usage"), "usage-1");
        assert_eq!(slugs.next_for("Usage 1"), "usage-1-1");
        assert_eq!(slugs.next_for("Usage"), "usage-2");
    }
}
