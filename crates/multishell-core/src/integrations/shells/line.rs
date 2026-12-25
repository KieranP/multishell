//! A line the user wrote for their shell, each value it names handed over in the
//! environment rather than written into it; see docs/design/agents/launch-arguments.md.

use std::collections::BTreeMap;

use super::quoting::any_shell_quoted;

/// A token in a user's line, and the variable its value is read from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Substitution<'a> {
    pub token: &'a str,
    pub variable: &'a str,
    pub value: &'a str,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ShellLine {
    text: String,
    environment: BTreeMap<String, String>,
}

impl ShellLine {
    /// Trimmed, so an empty line is one with nothing to run.
    pub(crate) fn new(text: &str, environment: BTreeMap<String, String>) -> ShellLine {
        ShellLine {
            text: text.trim().to_owned(),
            environment,
        }
    }

    /// `line` with each token read from its variable. The read is quoted for
    /// where the token sits, so it is one word inside any quotes.
    pub(crate) fn substituting(
        line: &str,
        substitutions: &[Substitution<'_>],
        shell_name: &str,
    ) -> ShellLine {
        // fish alone reads `\'` and `\\` inside single quotes; tcsh keeps both as typed.
        let escapes_in_single_quotes = shell_name == "fish";
        let mut text = String::with_capacity(line.len());
        let mut environment = BTreeMap::new();
        let mut quote: Option<char> = None;
        let mut escaping = false;
        // By scalar: a combining mark after a quote is no part of the quote.
        let mut rest = line;
        while let Some(character) = rest.chars().next() {
            if !escaping
                && let Some(found) = substitutions.iter().find(|it| rest.starts_with(it.token))
            {
                text.push_str(&reading(found.variable, quote));
                environment.insert(found.variable.to_owned(), found.value.to_owned());
                rest = &rest[found.token.len()..];
                continue;
            }
            let next = rest[character.len_utf8()..].chars().next();
            let escapes = character == '\\'
                && (quote != Some('\'')
                    || (escapes_in_single_quotes && matches!(next, Some('\'' | '\\'))));
            if escaping {
                escaping = false;
            } else if escapes {
                escaping = true;
            } else if let Some(open) = quote {
                if character == open {
                    quote = None;
                }
            } else if character == '\'' || character == '"' {
                quote = Some(character);
            }
            text.push(character);
            rest = &rest[character.len_utf8()..];
        }
        ShellLine::new(&text, environment)
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// The values the line reads, to set around the shell that runs it so no
    /// shell parses one on the way.
    pub fn environment(&self) -> impl Iterator<Item = (&str, &str)> {
        self.environment
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
    }

    /// The line after a statement setting each value it reads, for a caller
    /// that can keep only text. csh takes no newline in a value.
    pub fn text_setting_its_values(&self, shell_name: &str) -> String {
        let is_csh = matches!(shell_name, "csh" | "tcsh");
        let mut text = String::new();
        for (variable, value) in self.environment() {
            let value = any_shell_quoted(value);
            text.push_str(&if is_csh {
                format!("setenv {variable} {value}; ")
            } else {
                format!("export {variable}={value}; ")
            });
        }
        text + &self.text
    }
}

/// Closes the user's quote, reads the variable double-quoted, and reopens
/// it: one spelling sh, zsh, bash, dash, tcsh and fish read as one word.
fn reading(variable: &str, quote: Option<char>) -> String {
    match quote {
        Some(quote) => format!("{quote}\"${variable}\"{quote}"),
        None => format!("\"${variable}\""),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::Path;
    use std::process::Command;

    use multishell_test_support::scratch::scratch_dir;
    use multishell_test_support::shells::{bare_shell_environment, fish, installed};

    use super::*;

    const POSIX_AND_CSH_SHELLS: [&str; 5] =
        ["/bin/zsh", "/bin/bash", "/bin/sh", "/bin/tcsh", "/bin/dash"];
    const BRANCH: &str = "{{branch}}";

    fn branch(value: &str) -> [Substitution<'_>; 1] {
        [Substitution {
            token: BRANCH,
            variable: "MULTISHELL_BRANCH",
            value,
        }]
    }

    /// `line` run by `shell` with its environment, the scratch `directory`
    /// its home and working directory.
    pub(crate) fn run(shell: &str, line: &ShellLine, directory: &Path) -> String {
        let output = Command::new(shell)
            .args(["-c", line.text()])
            .env_clear()
            .envs(bare_shell_environment(directory))
            .envs(line.environment())
            .current_dir(directory)
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    fn shell_name(path: &str) -> &str {
        path.rsplit('/').next().unwrap_or(path)
    }

    #[test]
    fn a_line_is_trimmed_and_one_with_nothing_left_is_empty() {
        let line = ShellLine::substituting("  \n vim {{branch}} \t", &branch("x"), "zsh");
        assert_eq!(line.text(), "vim \"$MULTISHELL_BRANCH\"");
        assert!(ShellLine::substituting(" \n ", &[], "zsh").is_empty());
    }

    #[test]
    fn a_placeholder_is_read_from_its_variable_in_one_word_whatever_quotes_it_sits_in() {
        let text = |line| ShellLine::substituting(line, &branch("v"), "zsh").text;
        assert_eq!(text("a {{branch}}"), r#"a "$MULTISHELL_BRANCH""#);
        assert_eq!(text("a 'x{{branch}}'"), r#"a 'x'"$MULTISHELL_BRANCH"''"#);
        assert_eq!(text(r#"a "x{{branch}}""#), r#"a "x""$MULTISHELL_BRANCH""""#);
        assert_eq!(text(r"a \{{branch}}"), r"a \{{branch}}");
    }

    #[test]
    fn the_environment_holds_each_value_the_line_reads() {
        let line = ShellLine::substituting("x {{branch}}", &branch("main"), "zsh");
        assert_eq!(
            line.environment().collect::<Vec<_>>(),
            [("MULTISHELL_BRANCH", "main")]
        );
        assert_eq!(
            ShellLine::new("x", BTreeMap::new()).environment().count(),
            0
        );
    }

    #[test]
    fn a_line_setting_its_own_values_names_each_in_its_shells_words() {
        let line = ShellLine::substituting("vim {{branch}}", &branch("a b"), "zsh");
        assert_eq!(
            line.text_setting_its_values("fish"),
            "export MULTISHELL_BRANCH='a b'; vim \"$MULTISHELL_BRANCH\""
        );
        assert_eq!(
            line.text_setting_its_values("tcsh"),
            "setenv MULTISHELL_BRANCH 'a b'; vim \"$MULTISHELL_BRANCH\""
        );
        let plain = ShellLine::substituting("vim", &branch("a b"), "zsh");
        assert_eq!(plain.text_setting_its_values("zsh"), "vim");
    }

    #[test]
    fn a_placeholder_the_user_quoted_still_arrives_as_text() {
        for shell in installed(&POSIX_AND_CSH_SHELLS) {
            for hostile in ["feat$(date>ran)", "feat`date>ran`'\"x  y"] {
                let directory = scratch_dir("custom-line");
                let expectations = [
                    ("printf '%s|' {{branch}}", format!("{hostile}|")),
                    ("printf '%s|' \"on {{branch}}\"", format!("on {hostile}|")),
                    ("printf '%s|' 'on {{branch}}'", format!("on {hostile}|")),
                    ("printf '%s|' \"{{branch}}\"x", format!("{hostile}x|")),
                    (
                        "printf '%s|' {{branch}}{{branch}}",
                        format!("{hostile}{hostile}|"),
                    ),
                    (
                        "printf '%s|' '\u{0301}on {{branch}}'",
                        format!("\u{0301}on {hostile}|"),
                    ),
                ];
                for (template, expected) in expectations {
                    let line =
                        ShellLine::substituting(template, &branch(hostile), shell_name(shell));
                    assert_eq!(
                        run(shell, &line, directory.path()),
                        expected,
                        "{shell}: {template}"
                    );
                }
                assert!(!directory.path().join("ran").exists(), "{shell}");
            }
        }
    }

    #[test]
    fn fish_reads_each_placeholder_as_text_with_its_own_escapes_in_single_quotes() {
        let Some(fish) = fish() else {
            eprintln!("skipped: no fish installed");
            return;
        };
        let directory = scratch_dir("custom-line-fish");
        let hostile = "feat$(date>ran) 'x\\";
        let task = [Substitution {
            token: "{{task}}",
            variable: "MULTISHELL_TASK",
            value: hostile,
        }];
        let expectations = [
            ("printf '%s|' {{task}}", format!("{hostile}|")),
            ("printf '%s|' \"on {{task}}\"", format!("on {hostile}|")),
            ("printf '%s|' 'on {{task}}'", format!("on {hostile}|")),
            ("printf '%s|' \"{{task}}\"x", format!("{hostile}x|")),
            (r"printf '%s|' 'it\'s {{task}}'", format!("it's {hostile}|")),
            (r"printf '%s|' 'a\\' {{task}}", format!("a\\|{hostile}|")),
        ];
        for (template, expected) in expectations {
            let line = ShellLine::substituting(template, &task, "fish");
            assert_eq!(run(fish, &line, directory.path()), expected, "{template}");
        }
        assert!(!directory.path().join("ran").exists());
    }
}
