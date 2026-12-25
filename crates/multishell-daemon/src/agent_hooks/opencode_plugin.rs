//! The plugin OpenCode is given, as it runs no hook command. See
//! docs/design/agents/opencode-plugin.md.

use multishell_core::integrations::agents::{OPENCODE_ID, TASK_VARIABLE};
use multishell_core::integrations::pane_variables;
use multishell_core::model::worktree_placeholder::WorktreePlaceholder;

/// OpenCode 2 loads only a default export with an id and a `setup`, so the
/// template is that module whole; one written for 1.x would not run.
const TEMPLATE: &str = include_str!("../../resources/opencode/multishell.js");

/// The placement records kept for each place, the service running for days.
const PLACEMENT_LIMIT: usize = 1024;
/// The sessions reported here that the tracker remembers.
const REPORTED_SESSION_LIMIT: usize = 512;
/// The ended children the tracker remembers, so a late event of one is not
/// read as its parent's.
const ENDED_CHILD_LIMIT: usize = 64;
/// How long a hook waits, so nothing slow holds OpenCode, and how long an
/// event waits for a hook's lookup.
const WAIT_BOUND_MILLISECONDS: u64 = 1000;

/// Every variable naming a tab. The service runs every tab's sessions in the
/// environment of the tab that started it, so the plugin deletes these there.
const PANE_VARIABLES: [&str; 6] = [
    pane_variables::PANE_ID,
    pane_variables::TAB_ID,
    pane_variables::WORKTREE_ID,
    pane_variables::SOCKET,
    pane_variables::APP_PID,
    TASK_VARIABLE,
];

/// The plugin calling `helper`. The helper goes in last, so a path that
/// happens to spell a placeholder stays as written.
pub(super) fn source(helper: &str) -> String {
    let pane_variables = PANE_VARIABLES
        .iter()
        .copied()
        .chain(WorktreePlaceholder::ALL.iter().map(|it| it.variable()))
        .map(|name| format!("\"{name}\""))
        .collect::<Vec<_>>()
        .join(", ");
    TEMPLATE
        .replace("{{pane_variables}}", &pane_variables)
        .replace("{{agent}}", OPENCODE_ID)
        .replace("{{placement_limit}}", &PLACEMENT_LIMIT.to_string())
        .replace(
            "{{reported_session_limit}}",
            &REPORTED_SESSION_LIMIT.to_string(),
        )
        .replace("{{ended_child_limit}}", &ENDED_CHILD_LIMIT.to_string())
        .replace(
            "{{wait_bound_milliseconds}}",
            &WAIT_BOUND_MILLISECONDS.to_string(),
        )
        .replace("{{helper}}", &helper_expression(helper))
}

/// `$HOME` is the shell's, not JavaScript's, so the plugin asks the runtime
/// for the home directory and keeps the rest of the path.
fn helper_expression(helper: &str) -> String {
    match helper.strip_prefix("$HOME") {
        Some(rest) => format!("homedir() + {}", quoted(rest)),
        None => quoted(helper),
    }
}

fn quoted(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len() + 2);
    escaped.push('"');
    for character in value.chars() {
        match character {
            '\\' | '"' => {
                escaped.push('\\');
                escaped.push(character);
            }
            '\n' => escaped.push_str("\\n"),
            _ => escaped.push(character),
        }
    }
    escaped.push('"');
    escaped
}

#[cfg(test)]
mod behaviour_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_written_plugin_holds_no_nul_byte_so_git_reads_it_as_text() {
        assert!(!source("/x").contains('\0'));
    }

    #[test]
    fn every_placeholder_is_filled() {
        let written = source("$HOME/bin/multishell");
        assert!(!written.contains("{{"), "{written}");
        assert!(written.contains("\"--agent\", \"opencode\""));
        assert!(written.contains("latestMap(1024)"));
        assert!(written.contains("latestMap(512)"));
        assert!(written.contains("latestMap(64,"));
        assert!(written.contains("resolve(null), 1000)"));
        assert!(
            written.contains("\"MULTISHELL_APP_PID\", \"MULTISHELL_TASK\", \"MULTISHELL_BRANCH\"")
        );
        assert!(written.ends_with("export default { id: \"multishell\", setup }\n"));
    }

    #[test]
    fn a_helper_under_home_asks_node_for_the_home_directory() {
        assert!(
            source("$HOME/bin/multishell")
                .contains("\nconst helper = homedir() + \"/bin/multishell\"\n")
        );
    }

    #[test]
    fn a_helper_elsewhere_is_quoted_whole() {
        assert!(
            source("/x/\"we\\ird\npath{{agent}}")
                .contains("\nconst helper = \"/x/\\\"we\\\\ird\\npath{{agent}}\"\n")
        );
    }
}
