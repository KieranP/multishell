//! Where each character of a line sits among a shell's quotes and escapes.

/// Read a line through it from the start, a scalar at a time: a combining mark after a quote is
/// no part of the quote.
#[derive(Debug, Default)]
pub(crate) struct QuoteReader {
    quote: Option<char>,
    is_escaping: bool,
    escapes_in_single_quotes: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LineCharacter {
    /// The backslash that escapes the next character.
    Escape,
    Escaped,
    OpeningQuote,
    ClosingQuote,
    /// Any other, inside quotes or out.
    Plain,
}

impl QuoteReader {
    /// fish alone reads `\'` and `\\` inside single quotes; tcsh keeps both as typed.
    pub(crate) fn in_shell(shell_name: &str) -> QuoteReader {
        QuoteReader {
            escapes_in_single_quotes: shell_name == "fish",
            ..QuoteReader::default()
        }
    }

    /// The quote open after the characters read so far.
    pub(crate) fn quote(&self) -> Option<char> {
        self.quote
    }

    /// Whether the last character read escapes the next.
    pub(super) fn is_escaping(&self) -> bool {
        self.is_escaping
    }

    /// `next` is the character after `character`.
    pub(crate) fn read(&mut self, character: char, next: Option<char>) -> LineCharacter {
        if std::mem::take(&mut self.is_escaping) {
            return LineCharacter::Escaped;
        }
        if character == '\\' && self.escapes(next) {
            self.is_escaping = true;
            return LineCharacter::Escape;
        }
        match self.quote {
            Some(open) if character == open => {
                self.quote = None;
                LineCharacter::ClosingQuote
            }
            None if matches!(character, '\'' | '"') => {
                self.quote = Some(character);
                LineCharacter::OpeningQuote
            }
            _ => LineCharacter::Plain,
        }
    }

    fn escapes(&self, next: Option<char>) -> bool {
        self.quote != Some('\'')
            || (self.escapes_in_single_quotes && matches!(next, Some('\'' | '\\')))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quote_left_open(line: &str, shell_name: &str) -> Option<char> {
        let mut quotes = QuoteReader::in_shell(shell_name);
        let mut characters = line.chars().peekable();
        while let Some(character) = characters.next() {
            quotes.read(character, characters.peek().copied());
        }
        quotes.quote()
    }

    #[test]
    fn a_backslash_in_single_quotes_escapes_a_quote_or_a_backslash_in_fish_alone() {
        assert_eq!(quote_left_open(r"'it\'s", "fish"), Some('\''));
        assert_eq!(quote_left_open(r"'it\'s", "zsh"), None);
        assert_eq!(quote_left_open(r"'a\\'", "fish"), None);
        assert_eq!(quote_left_open(r"'a\d'", "fish"), None);
    }

    #[test]
    fn a_quote_inside_the_other_kind_or_after_a_backslash_opens_nothing() {
        assert_eq!(quote_left_open(r#""it's""#, "zsh"), None);
        assert_eq!(quote_left_open(r"it\'s", "zsh"), None);
        assert_eq!(quote_left_open(r#""a\"b"#, "zsh"), Some('"'));
    }
}
