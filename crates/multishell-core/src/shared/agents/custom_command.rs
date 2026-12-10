use super::{TASK_TOKEN, TASK_VARIABLE};
use crate::integrations::shells::{ShellLine, Substitution};
use crate::shared::text::one_line;
use crate::shared::worktree_placeholder::PlaceholderValues;

/// The custom agent command, run as written: each placeholder reads a
/// variable, so no value is ever shell text. See agents/launch-arguments.md.
/// `{{task}}` reads an empty task where none was typed, never the token.
pub fn custom_command_line(
    line: &str,
    values: &PlaceholderValues,
    shell_name: &str,
    task: &str,
) -> ShellLine {
    let entries: Vec<(String, &str, String)> = values
        .entries()
        .map(|(placeholder, value)| (placeholder.token(), placeholder.variable(), value))
        .chain(std::iter::once((
            TASK_TOKEN.to_owned(),
            TASK_VARIABLE,
            one_line(task),
        )))
        .collect();
    let substitutions: Vec<Substitution<'_>> = entries
        .iter()
        .map(|(token, variable, value)| Substitution {
            token,
            variable,
            value,
        })
        .collect();
    ShellLine::substituting(line, &substitutions, shell_name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::worktree_placeholder::sample;

    fn environment(line: &ShellLine) -> Vec<(String, String)> {
        line.environment()
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect()
    }

    fn pair(key: &str, value: &str) -> (String, String) {
        (key.to_owned(), value.to_owned())
    }

    #[test]
    fn the_custom_line_reads_each_placeholder_from_the_environment_where_its_quote_leaves_it() {
        let line = custom_command_line(
            r#"my-agent --name={{worktree}} "in {{project_path}}" 'at {{worktree_path}}' {{nonsense}}"#,
            &sample::values(),
            "zsh",
            "",
        );
        assert_eq!(
            line.text(),
            r#"my-agent --name="$MULTISHELL_WORKTREE_NAME" "in ""$MULTISHELL_PROJECT_PATH""" 'at '"$MULTISHELL_WORKTREE_PATH"'' {{nonsense}}"#
        );
        assert_eq!(
            environment(&line),
            [
                pair("MULTISHELL_PROJECT_PATH", "/Users/dev/Work/multishell"),
                pair("MULTISHELL_WORKTREE_NAME", "The fix"),
                pair(
                    "MULTISHELL_WORKTREE_PATH",
                    "/Users/dev/Work/multishell-worktrees/fix"
                ),
            ]
        );
        let escaped = custom_command_line(r"my-agent \{{branch}}", &sample::values(), "zsh", "");
        assert_eq!(escaped.text(), r"my-agent \{{branch}}");
    }

    #[test]
    fn the_custom_line_reads_the_task_from_the_environment_as_it_does_a_placeholder() {
        let line = custom_command_line(
            "my-agent --ask {{task}}",
            &sample::values(),
            "zsh",
            "Fix it\nnow $(touch /tmp/pwned)",
        );
        assert_eq!(line.text(), r#"my-agent --ask "$MULTISHELL_TASK""#);
        assert_eq!(
            environment(&line),
            [pair("MULTISHELL_TASK", "Fix it now $(touch /tmp/pwned)")]
        );
        let untasked = custom_command_line("my-agent {{task}}", &sample::values(), "zsh", "");
        assert_eq!(environment(&untasked), [pair("MULTISHELL_TASK", "")]);
    }

    #[test]
    fn a_value_holding_a_placeholder_is_not_expanded_again() {
        let values = PlaceholderValues {
            branch: "feat/{{project}}".to_owned(),
            ..sample::values()
        };
        let line = custom_command_line("run --name={{branch}}", &values, "zsh", "");
        assert_eq!(
            environment(&line),
            [pair("MULTISHELL_BRANCH", "feat/{{project}}")]
        );
    }

    #[test]
    fn a_branch_name_cannot_run_a_command() {
        for hostile in [
            "$(touch /tmp/pwned)",
            "`touch /tmp/pwned`",
            "a;touch /tmp/pwned",
        ] {
            let line = custom_command_line(
                "my-agent --name={{branch}}",
                &sample::values_on_branch(hostile),
                "zsh",
                "",
            );
            assert_eq!(line.text(), "my-agent --name=\"$MULTISHELL_BRANCH\"");
            assert_eq!(environment(&line), [pair("MULTISHELL_BRANCH", hostile)]);
        }
    }
}
