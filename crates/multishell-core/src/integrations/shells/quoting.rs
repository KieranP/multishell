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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_path_is_left_bare_and_anything_else_is_quoted() {
        assert_eq!(any_shell_quoted("/tmp/a-b_c.d"), "/tmp/a-b_c.d");
        assert_eq!(any_shell_quoted(""), "''");
        assert_eq!(any_shell_quoted("a b"), "'a b'");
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
        let home = multishell_test_support::scratch::scratch_dir("quoting");
        let environment = multishell_test_support::shells::bare_shell_environment(home.path());
        for shell in ["/bin/sh", "/bin/bash", "/bin/zsh"]
            .into_iter()
            .chain(multishell_test_support::shells::fish())
        {
            if !multishell_test_support::shells::is_installed(shell) {
                continue;
            }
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
}
