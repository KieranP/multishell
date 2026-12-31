//! Characters that make a command read as another one, spelled out where the
//! user is shown what would run.

use icu_properties::CodePointSetData;
use icu_properties::props::Emoji;
use multishell_terminal::links::is_disguising_character;

const ZERO_WIDTH_JOINER: char = '\u{200d}';
const TEXT_STYLE_SELECTOR: char = '\u{fe0e}';
const EMOJI_STYLE_SELECTOR: char = '\u{fe0f}';

/// A bidirectional override or a zero-width space makes a command read as
/// another one.
pub(crate) fn with_hidden_characters_spelled_out(text: &str) -> String {
    let mut previous = None;
    text.chars()
        .map(
            |character| match is_hidden(character, previous.replace(character)) {
                true => character.escape_unicode().to_string(),
                false => character.to_string(),
            },
        )
        .collect()
}

/// What emoji are made with is let through: the joiner, and a style selector
/// right after one.
fn is_hidden(character: char, previous: Option<char>) -> bool {
    match character {
        '\n' | '\t' | ZERO_WIDTH_JOINER => false,
        TEXT_STYLE_SELECTOR | EMOJI_STYLE_SELECTOR => !previous.is_some_and(is_emoji),
        _ => is_disguising_character(character),
    }
}

/// Unicode counts the digits, `#` and `*` as emoji too, for keycaps.
fn is_emoji(character: char) -> bool {
    !character.is_ascii() && CodePointSetData::new::<Emoji>().contains(character)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_character_that_draws_nothing_or_reorders_text_is_spelled_out() {
        for character in [
            '\u{3164}',
            '\u{115f}',
            '\u{1160}',
            '\u{ffa0}',
            '\u{34f}',
            '\u{180e}',
            '\u{fff9}',
            '\u{fe0f}',
            '\u{e0100}',
            '\u{200b}',
            '\u{202e}',
            '\r',
        ] {
            let spelled_out = character.escape_unicode();
            assert_eq!(
                with_hidden_characters_spelled_out(&format!("rm{character} a")),
                format!("rm{spelled_out} a")
            );
        }
    }

    #[test]
    fn an_emoji_a_newline_and_a_tab_stay_as_written() {
        let text = "echo \u{1f469}\u{200d}\u{1f4bb} \u{2764}\u{fe0f} \u{21a9}\u{fe0e}\n\tdone";
        assert_eq!(with_hidden_characters_spelled_out(text), text);
    }
}
