//! A line split into words as a shell splits it, quotes and escapes taken
//! off; see docs/design/agents/launch-arguments.md.

const LAUNCHERS: [&str; 3] = ["env", "command", "exec"];
/// `env -u NAME` and `exec -a NAME`, whose value is not the program.
const OPTIONS_TAKING_A_VALUE: [&str; 2] = ["-u", "-a"];
/// Inside double quotes a backslash guards only these, so `"\d+"` keeps its
/// backslash where `\d` outside quotes loses it.
const GUARDED_IN_DOUBLE_QUOTES: [char; 4] = ['\\', '"', '$', '`'];

/// Words the way a shell reads them, by scalar so a combining mark cannot
/// hide a quote. A quote left open takes the rest of the line.
pub(crate) fn split_words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    // A word starts on what an escape or a quote carries, never the mark
    // itself: a trailing backslash or half a flag being typed passes nothing.
    let mut has_word = false;
    let mut quote: Option<char> = None;
    let mut escaping = false;
    for character in line.chars() {
        if escaping {
            if quote == Some('"') && !GUARDED_IN_DOUBLE_QUOTES.contains(&character) {
                word.push('\\');
            }
            word.push(character);
            has_word = true;
            escaping = false;
        } else if character == '\\' && quote != Some('\'') {
            escaping = true;
        } else if let Some(open) = quote {
            if character == open {
                quote = None;
            } else {
                word.push(character);
            }
            has_word = true;
        } else if character == '\'' || character == '"' {
            quote = Some(character);
        } else if character.is_whitespace() {
            if has_word {
                words.push(std::mem::take(&mut word));
            }
            has_word = false;
        } else {
            word.push(character);
            has_word = true;
        }
    }
    if has_word {
        words.push(word);
    }
    words
}

/// The program a line runs: past leading `NAME=value` words and `env`,
/// `command` or `exec` with their options, `None` where none is left.
pub fn program_of(line: &str) -> Option<String> {
    let mut is_after_launcher = false;
    let mut skips_next = false;
    for word in split_words(line) {
        if skips_next {
            skips_next = false;
        } else if is_assignment(&word) {
            continue;
        } else if LAUNCHERS.contains(&word.as_str()) {
            is_after_launcher = true;
        } else if is_after_launcher && word.starts_with('-') {
            skips_next = OPTIONS_TAKING_A_VALUE.contains(&word.as_str());
        } else {
            return Some(word);
        }
    }
    None
}

/// A program's own name, without the directories it was written with.
pub fn program_name(program: &str) -> &str {
    program.rsplit('/').next().unwrap_or(program)
}

fn is_assignment(word: &str) -> bool {
    let Some((name, _)) = word.split_once('=') else {
        return false;
    };
    let mut characters = name.chars();
    characters
        .next()
        .is_some_and(|first| first == '_' || first.is_ascii_alphabetic())
        && characters.all(|it| it == '_' || it.is_ascii_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_words_stay_whole_and_an_open_quote_takes_the_rest() {
        assert_eq!(split_words(r#"--a "b c" d\ e"#), ["--a", "b c", "d e"]);
        assert_eq!(split_words("--a ''"), ["--a", ""]);
        assert_eq!(split_words("--a 'b c"), ["--a", "b c"]);
        assert_eq!(
            split_words("--a \"\u{0301}b c\" d"),
            ["--a", "\u{0301}b c", "d"]
        );
    }

    #[test]
    fn a_backslash_inside_double_quotes_guards_only_the_four_the_shell_guards() {
        assert_eq!(split_words(r#""\d+""#), [r"\d+"]);
        assert_eq!(split_words(r#""\\""#), [r"\"]);
        assert_eq!(split_words(r#""\"""#), ["\""]);
        assert_eq!(split_words(r#""\$""#), ["$"]);
        assert_eq!(split_words(r#""\`""#), ["`"]);
        assert_eq!(split_words(r"\d"), ["d"]);
        assert_eq!(split_words(r"'\d'"), [r"\d"]);
    }

    #[test]
    fn an_unterminated_quote_with_nothing_in_it_passes_nothing() {
        assert_eq!(split_words("--prompt \""), ["--prompt"]);
        assert_eq!(split_words("--prompt '"), ["--prompt"]);
        assert_eq!(split_words("--prompt ''"), ["--prompt", ""]);
        assert_eq!(split_words("--prompt 'b"), ["--prompt", "b"]);
    }

    #[test]
    fn a_trailing_backslash_passes_nothing_rather_than_an_empty_argument() {
        assert_eq!(split_words("--model opus \\"), ["--model", "opus"]);
        assert!(split_words("\\").is_empty());
        assert_eq!(split_words("\\a"), ["a"]);
    }

    #[test]
    fn a_lines_program_is_the_word_past_assignments_and_a_launcher_with_its_options() {
        let program = |line| program_of(line);
        assert_eq!(
            program("NVIM_APPNAME=lazy nvim {path}").as_deref(),
            Some("nvim")
        );
        assert_eq!(
            program(r#"FOO="a b" BAR=a\ b /opt/bin/hx x"#).as_deref(),
            Some("/opt/bin/hx")
        );
        assert_eq!(program("env -i FOO=1 nvim").as_deref(), Some("nvim"));
        assert_eq!(program("env -u FOO code .").as_deref(), Some("code"));
        assert_eq!(program("exec -a ed nvim").as_deref(), Some("nvim"));
        assert_eq!(program("command -p vim").as_deref(), Some("vim"));
        assert_eq!(program("FOO=1"), None);
    }

    #[test]
    fn a_word_starting_with_a_digit_or_an_equals_sign_is_no_assignment() {
        assert_eq!(program_of("1X=2 nvim").as_deref(), Some("1X=2"));
        assert_eq!(program_of("=x nvim").as_deref(), Some("=x"));
        assert_eq!(program_of("_X=2 nvim").as_deref(), Some("nvim"));
    }
}
