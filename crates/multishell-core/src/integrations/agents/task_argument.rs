use crate::shared::text::one_line;

/// How an agent is handed the task it starts on, after its flags. Each way
/// keeps a task opening with a dash from being read as a flag.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum TaskArgument {
    /// The prompt operand, behind `--`.
    Operand,
    /// An option taking the task as its value, joined by `=`.
    Option(&'static str),
}

impl TaskArgument {
    /// For a line a shell reads, so its line breaks become spaces.
    pub(super) fn arguments_for_task(self, task: &str) -> Vec<String> {
        self.arguments_for_prompt(&one_line(task))
    }

    /// Line breaks kept, for a CLI run directly rather than through a shell.
    pub(super) fn arguments_for_prompt(self, prompt: &str) -> Vec<String> {
        match self {
            Self::Operand => vec!["--".to_owned(), unlike_any_subcommand(prompt)],
            Self::Option(name) => vec![format!("{name}={prompt}")],
        }
    }
}

/// Claude's CLI reads a lone word behind `--` as a subcommand, so
/// `claude -- doctor` runs doctor; no subcommand name ends in a space.
fn unlike_any_subcommand(line: &str) -> String {
    if line.contains(char::is_whitespace) {
        line.to_owned()
    } else {
        format!("{line} ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_operand_task_follows_a_double_dash_so_one_starting_with_a_dash_is_still_the_prompt() {
        assert_eq!(
            TaskArgument::Operand.arguments_for_task("-v is broken"),
            ["--", "-v is broken"]
        );
    }

    #[test]
    fn a_one_word_operand_task_cannot_spell_a_subcommand() {
        let arguments = TaskArgument::Operand.arguments_for_task("doctor");
        assert_eq!(arguments.len(), 2);
        assert_eq!(arguments[0], "--");
        assert_ne!(arguments[1], "doctor");
        assert_eq!(arguments[1].trim(), "doctor");
    }

    #[test]
    fn an_option_takes_the_task_after_an_equals_sign_so_the_value_is_never_read_as_a_flag() {
        assert_eq!(
            TaskArgument::Option("--prompt").arguments_for_task("--help is wrong"),
            ["--prompt=--help is wrong"]
        );
    }

    #[test]
    fn a_tasks_line_breaks_become_spaces_and_blank_lines_go() {
        assert_eq!(
            TaskArgument::Operand.arguments_for_task("Fix the redirect.\n\nThen\r\nthe tests."),
            ["--", "Fix the redirect. Then the tests."]
        );
    }
}
