//! The custom editor command as its shell reads it, the path it opens read from
//! a variable; see docs/design/agents/launch-arguments.md.

use crate::integrations::shells::{ShellLine, Substitution};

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
    let line = line.trim();
    if line.is_empty() {
        return ShellLine::default();
    }
    let path = Substitution {
        token: PATH_TOKEN,
        variable,
        value: path,
    };
    ShellLine::substituting(&with_path_token(line), &[path], shell_name)
}

/// Past a trailing `&` or `;` the path would be run as a command, and in a
/// comment it would be lost.
fn with_path_token(line: &str) -> String {
    let (command, _comment) = line.split_at(comment_start(line));
    if command.contains(PATH_TOKEN) {
        return line.to_owned();
    }
    let (words, rest) = line.split_at(end_of_words(command));
    format!("{words} {PATH_TOKEN}{rest}")
}

/// Where an unquoted `#` starts a word, which a shell reads as a comment.
fn comment_start(line: &str) -> usize {
    let mut quote: Option<char> = None;
    let mut escaping = false;
    let mut starts_word = true;
    for (index, character) in line.char_indices() {
        if character == '#' && starts_word {
            return index;
        }
        starts_word = false;
        if escaping {
            escaping = false;
        } else if character == '\\' && quote != Some('\'') {
            escaping = true;
        } else if let Some(open) = quote {
            if character == open {
                quote = None;
            }
        } else if character == '\'' || character == '"' {
            quote = Some(character);
        } else {
            starts_word = character.is_whitespace() || OPERATORS.contains(&character);
        }
    }
    line.len()
}

/// Where the command's last word ends, before any unescaped `&`, `;` and
/// blanks after it.
fn end_of_words(command: &str) -> usize {
    let mut words = command;
    while let Some(last) = words.chars().next_back() {
        let before = &words[..words.len() - last.len_utf8()];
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
}
