//! A text as its grammar is given it. Each rewrite keeps the length, so every node's range is
//! the text's, but for Markdown's added newline past its end.

mod format_patch;
mod patch_description;
mod svelte;

use std::borrow::Cow;
use std::ops::Range;

use crate::Language;
use crate::bytes::{blanked, is_line_break};

pub(crate) fn grammar_input(text: &str, language: Language) -> Cow<'_, str> {
    match language {
        Language::Svelte => svelte::input(text),
        Language::Diff => match format_patch::input(text) {
            Cow::Borrowed(text) => patch_description::input(text),
            Cow::Owned(blanked) => Cow::Owned(patch_description::input(&blanked).into_owned()),
        },
        // Markdown's grammar, unlike CommonMark, closes no fence on a last line without a newline.
        Language::Markdown if !text.ends_with('\n') => Cow::Owned(format!("{text}\n")),
        _ => Cow::Borrowed(text),
    }
}

/// `source` with every character of `lines` but their line breaks a space a byte.
fn blank_lines(source: &str, lines: impl IntoIterator<Item = Range<usize>>) -> String {
    blanked(source, lines, |character| {
        u8::try_from(character).is_ok_and(is_line_break)
    })
}

#[cfg(test)]
mod tests {
    use super::grammar_input;
    use crate::Language;

    #[test]
    fn markdown_ending_in_a_crlf_is_given_to_its_grammar_unchanged() {
        assert_eq!(grammar_input("a\r\n", Language::Markdown), "a\r\n");
    }

    #[test]
    fn markdown_with_no_last_newline_is_given_one() {
        assert_eq!(grammar_input("a", Language::Markdown), "a\n");
    }
}
