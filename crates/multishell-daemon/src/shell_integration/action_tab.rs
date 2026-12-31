//! What an action's tab runs: its script as a hook runs, its end told as a
//! shell's command is, then the tab's shell. See docs/design/actions.md.

use std::path::Path;

use multishell_core::integrations::shells::any_shell_quoted;
use multishell_core::model::worktree_placeholder::WorktreePlaceholder;
use multishell_subprocess::login_shell::no_history_file;

use super::launch::{ShellStart, hand_over, through_login_shell};
use super::sh_script::{DirectoryInSh, EVAL_SCRIPT_COMMAND, SCRIPT_VARIABLE};

/// Beside the wrapper in `SCRIPT_VARIABLE`, so neither is written into the other.
const ACTION_SCRIPT_VARIABLE: &str = "MULTISHELL_ACTION_SCRIPT";

pub(crate) struct ActionTab<'a> {
    pub(crate) script: &'a str,
    pub(crate) directory: &'a Path,
    /// Tells the app of the run; `None` leaves its marks alone to say it ended.
    pub(crate) helper: Option<&'a str>,
    pub(crate) has_port: bool,
}

pub(crate) fn action_then_shell(
    action: &ActionTab<'_>,
    login_shell: &Path,
    start: &ShellStart,
) -> ShellStart {
    let mut tab = through_login_shell(EVAL_SCRIPT_COMMAND, login_shell);
    tab.environment = [
        no_history_file(),
        (
            SCRIPT_VARIABLE.to_owned(),
            wrapper(action, &hand_over(start)),
        ),
        (ACTION_SCRIPT_VARIABLE.to_owned(), action.script.to_owned()),
    ]
    .map(|(name, value)| (name, value.into()))
    .to_vec();
    tab
}

/// It traps Ctrl+C so the end is still told after the script is interrupted,
/// the subshell taking the signal as usual.
fn wrapper(action: &ActionTab<'_>, hand_over: &str) -> String {
    let report = |arguments: &str| match action.helper {
        Some(helper) => format!("{} {arguments} >/dev/null 2>&1\n", any_shell_quoted(helper)),
        None => String::new(),
    };
    let started = report("command-started --pid $$");
    let finished = report(
        "command-finished --exit \"$_multishell_status\" --duration \"$_multishell_seconds\"",
    );
    let unset_port = match action.has_port {
        true => String::new(),
        false => format!("unset {}\n", WorktreePlaceholder::Port.variable()),
    };
    let DirectoryInSh { setup, word } = DirectoryInSh::of(action.directory);
    let values = values_no_shell_keeps();
    format!(
        r#"_multishell_action=${ACTION_SCRIPT_VARIABLE}
unset {ACTION_SCRIPT_VARIABLE} HISTFILE
{started}printf '\033]133;C\007'
_multishell_started=$(date +%s)
{setup}if cd {word} >/dev/null; then
{unset_port}trap : INT
( set -e; eval "$_multishell_action" )
_multishell_status=$?
trap - INT
else
_multishell_status=1
fi
printf '\033]133;D;%s\007' "$_multishell_status"
_multishell_seconds=$(( $(date +%s) - _multishell_started ))
{finished}unset _multishell_action _multishell_status _multishell_started _multishell_seconds
unset _multishell_directory _multishell_script {values}
{hand_over}
"#
    )
}

/// The script's values frozen at launch, which a plain tab's shell has none of.
fn values_no_shell_keeps() -> String {
    WorktreePlaceholder::ALL
        .iter()
        .copied()
        .filter(|it| {
            !matches!(
                it,
                WorktreePlaceholder::Port | WorktreePlaceholder::WorktreePath
            )
        })
        .map(WorktreePlaceholder::variable)
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests;
