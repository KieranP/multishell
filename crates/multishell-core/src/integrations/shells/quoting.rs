//! One word as any shell reads it back.

/// Read back whole by sh, bash, zsh, fish and csh: fish escapes a backslash
/// inside single quotes and csh expands a `!`, so each steps outside them.
pub fn any_shell_quoted(word: &str) -> String {
    let is_bare = |character: char| character.is_alphanumeric() || "-_./".contains(character);
    if !word.is_empty() && word.chars().all(is_bare) {
        return word.to_owned();
    }
    let mut quoted = String::from("'");
    for character in word.chars() {
        match character {
            '\'' => quoted.push_str(r"'\''"),
            '\\' => quoted.push_str(r"'\\'"),
            '!' => quoted.push_str(r"'\!'"),
            other => quoted.push(other),
        }
    }
    quoted.push('\'');
    quoted
}

/// Each word as `any_shell_quoted` writes it, a space between.
pub fn any_shell_quoted_line(words: impl IntoIterator<Item: AsRef<str>>) -> String {
    let words = words.into_iter();
    let quoted: Vec<String> = words.map(|it| any_shell_quoted(it.as_ref())).collect();
    quoted.join(" ")
}

#[cfg(test)]
mod tests {
    use multishell_test_support::detached::{Stderr, detached_output};
    use multishell_test_support::scratch::scratch_dir;
    use multishell_test_support::shells::{bare_shell_environment, every_installed, is_installed};

    use super::*;

    #[test]
    fn a_plain_path_is_left_bare_and_anything_else_is_quoted() {
        assert_eq!(any_shell_quoted("/tmp/a-b_c.d"), "/tmp/a-b_c.d");
        assert_eq!(any_shell_quoted(""), "''");
        assert_eq!(any_shell_quoted("a b"), "'a b'");
    }

    #[test]
    fn a_line_quotes_each_word_apart_and_keeps_an_empty_one() {
        assert_eq!(
            any_shell_quoted_line(["exec", "a b", "", "c"]),
            "exec 'a b' '' c"
        );
        assert_eq!(any_shell_quoted_line([""; 0]), "");
    }

    #[test]
    fn a_quote_a_backslash_and_a_bang_each_step_outside_the_quotes() {
        assert_eq!(any_shell_quoted("it's"), r"'it'\''s'");
        assert_eq!(any_shell_quoted(r"a\b"), r"'a'\\'b'");
        assert_eq!(any_shell_quoted("hi!"), r"'hi'\!''");
    }

    #[test]
    fn a_quoted_word_reads_back_whole_in_every_installed_shell() {
        let word = "it's a \\ path! with $HOME";
        let home = scratch_dir("quoting");
        let environment = bare_shell_environment(home.path());
        for shell in every_installed() {
            let output = std::process::Command::new(shell)
                .arg("-c")
                .arg(format!("printf '%s' {}", any_shell_quoted(word)))
                .env_clear()
                .envs(environment.iter().map(|(key, value)| (key, value)))
                .output()
                .unwrap();
            assert_eq!(String::from_utf8_lossy(&output.stdout), word, "{shell}");
        }
    }

    #[test]
    fn a_bang_typed_at_a_prompt_recalls_no_history() {
        let home = scratch_dir("quoting");
        let environment = bare_shell_environment(home.path());
        let typed = format!(
            "/usr/bin/printf '[%s]\\n' {}\nexit\n",
            any_shell_quoted("a!b.txt")
        );
        for (shell, arguments) in [
            ("/bin/bash", &["--norc", "--noprofile", "-i"][..]),
            ("/bin/zsh", &["-f", "-i"]),
            ("/bin/tcsh", &["-f", "-i"]),
        ] {
            if !is_installed(shell) {
                continue;
            }

            let printed =
                detached_output(shell, arguments, &environment, &typed, Stderr::WithOutput);

            let printed = printed.unwrap();
            assert!(printed.contains("[a!b.txt]"), "{shell}: {printed}");
        }
    }
}
