//! Bold where a person reads the help on a terminal; plain where it is piped,
//! as an agent reads it, or where `NO_COLOR` or a dumb terminal asks.

use std::io::IsTerminal;

use crate::Environment;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TextStyle {
    is_bold: bool,
}

impl TextStyle {
    pub(crate) fn new(is_terminal: bool, environment: &Environment) -> TextStyle {
        let asks_plain = environment
            .get("NO_COLOR")
            .is_some_and(|value| !value.is_empty())
            || environment.get("TERM").is_some_and(|term| term == "dumb");
        TextStyle {
            is_bold: is_terminal && !asks_plain,
        }
    }

    /// For what is written to `stream`: standard output or standard error.
    pub(crate) fn writing_to(stream: impl IsTerminal, environment: &Environment) -> TextStyle {
        TextStyle::new(stream.is_terminal(), environment)
    }

    #[cfg(test)]
    pub(crate) fn plain() -> TextStyle {
        TextStyle { is_bold: false }
    }

    pub(crate) fn bold(self, text: &str) -> String {
        if self.is_bold {
            format!("\u{1B}[1m{text}\u{1B}[22m")
        } else {
            text.to_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style(is_terminal: bool, variables: &[(&str, &str)]) -> TextStyle {
        let environment = variables
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect();
        TextStyle::new(is_terminal, &environment)
    }

    #[test]
    fn bold_only_on_a_terminal_that_has_not_asked_for_plain_text() {
        assert!(style(true, &[]).is_bold);
        assert!(!style(false, &[]).is_bold);
        assert!(!style(true, &[("NO_COLOR", "1")]).is_bold);
        assert!(!style(true, &[("TERM", "dumb")]).is_bold);
        assert!(style(true, &[("NO_COLOR", "")]).is_bold);
    }
}
