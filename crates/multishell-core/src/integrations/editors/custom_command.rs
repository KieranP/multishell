//! The custom editor command as its shell reads it, the path it opens read from
//! a variable; see docs/design/agents/launch-arguments.md.

use crate::integrations::shells::{LineCharacter, QuoteReader, ShellLine, Substitution};
use crate::trimming::trimmed_of_all_whitespace_or_none;

const PATH_TOKEN: &str = "{path}";
const OPERATORS: [char; 5] = [';', '&', '|', '(', ')'];

/// The line as typed with `path` read from `variable`, empty for a blank one.
/// A line without `{path}` is given it after the command's words.
pub fn custom_editor_command_line(
    line: &str,
    variable: &str,
    path: &str,
    shell_name: &str,
) -> ShellLine {
    let Some(line) = trimmed_of_all_whitespace_or_none(line) else {
        return ShellLine::default();
    };
    let path = Substitution {
        token: PATH_TOKEN,
        variable,
        value: path,
    };
    ShellLine::substituting(&with_path_token(line, shell_name), &[path], shell_name)
}

/// Past a trailing `&` or `;` the path would be run as a command, and in a
/// comment it would be lost.
fn with_path_token(line: &str, shell_name: &str) -> String {
    let (command, _comment) = line.split_at(comment_start(line, shell_name));
    if command.contains(PATH_TOKEN) {
        return line.to_owned();
    }
    let (words, rest) = line.split_at(end_of_words(command));
    format!("{words} {PATH_TOKEN}{rest}")
}

/// Where an unquoted `#` starts a word, which a shell reads as a comment.
fn comment_start(line: &str, shell_name: &str) -> usize {
    let mut quotes = QuoteReader::in_shell(shell_name);
    let mut starts_word = true;
    let mut characters = line.char_indices().peekable();
    while let Some((index, character)) = characters.next() {
        if character == '#' && starts_word {
            return index;
        }
        let next = characters.peek().map(|(_, next)| *next);
        starts_word = quotes.read(character, next) == LineCharacter::Plain
            && quotes.quote().is_none()
            && (character.is_whitespace() || OPERATORS.contains(&character));
    }
    line.len()
}

/// Where the command's last word ends, before any unescaped `&`, `;` and
/// blanks after it.
fn end_of_words(command: &str) -> usize {
    let mut words = command;
    while let Some(last) = words.chars().next_back() {
        let before = words.strip_suffix(last).unwrap_or_default();
        let is_separator = matches!(last, '&' | ';') || last.is_whitespace();
        if !is_separator || ends_escaping(before) {
            break;
        }
        words = before;
    }
    words.len()
}

fn ends_escaping(text: &str) -> bool {
    (text.len() - text.trim_end_matches('\\').len()) % 2 == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    const VARIABLE: &str = "MULTISHELL_WORKTREE_PATH";

    fn text(line: &str) -> String {
        custom_editor_command_line(line, VARIABLE, "/repo", "zsh")
            .text()
            .to_owned()
    }

    #[test]
    fn the_path_is_read_from_its_variable_wherever_the_line_names_it() {
        let line = custom_editor_command_line(
            "code-insiders {path} && echo '{path}'",
            VARIABLE,
            "/Users/dev/My Work/repo",
            "zsh",
        );

        assert_eq!(
            line.text(),
            r#"code-insiders "$MULTISHELL_WORKTREE_PATH" && echo ''"$MULTISHELL_WORKTREE_PATH"''"#
        );
        assert_eq!(
            line.environment().collect::<Vec<_>>(),
            [(VARIABLE, "/Users/dev/My Work/repo")]
        );
    }

    #[test]
    fn a_blank_line_is_no_command() {
        assert!(custom_editor_command_line(" \n ", VARIABLE, "/repo", "zsh").is_empty());
    }

    #[test]
    fn a_line_without_the_path_is_given_it_before_a_trailing_separator_or_comment() {
        let expectations = [
            ("  micro  ", "micro PATH"),
            ("subl &", "subl PATH &"),
            ("nvim;", "nvim PATH;"),
            ("code # mine", "code PATH # mine"),
            ("vim ; # x", "vim PATH ; # x"),
            ("nvim;# mine", "nvim PATH;# mine"),
            ("code # opens {path}", "code PATH # opens PATH"),
            (r"tool {} \;", r"tool {} \; PATH"),
            ("tool '# quoted' a#b", "tool '# quoted' a#b PATH"),
            (r"tool \ #b", r"tool \ #b PATH"),
        ];
        for (typed, expected) in expectations {
            let expected = expected.replace("PATH", r#""$MULTISHELL_WORKTREE_PATH""#);
            assert_eq!(text(typed), expected, "{typed}");
        }
    }

    #[test]
    fn a_quote_fish_alone_escapes_inside_single_quotes_starts_no_comment_after_it() {
        let typed = r"code 'it\'s #1'";
        let line = custom_editor_command_line(typed, VARIABLE, "/repo", "fish");
        assert_eq!(
            line.text(),
            r#"code 'it\'s #1' "$MULTISHELL_WORKTREE_PATH""#
        );
    }
}
