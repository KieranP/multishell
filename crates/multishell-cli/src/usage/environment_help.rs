//! `multishell help environment`: the variables a pane's shell is given.

use super::help_group::{HelpEntry, HelpGroup};
use super::text_style::TextStyle;

pub(super) const ENVIRONMENT_TOPIC: &str = "environment";

const GROUPS: [HelpGroup; 2] = [
    HelpGroup {
        title: "Every shell in a pane",
        entries: &[
            HelpEntry {
                name: "MULTISHELL_PANE_ID",
                summary: "The pane's PANE_ID",
            },
            HelpEntry {
                name: "MULTISHELL_TAB_ID",
                summary: "Its tab's TAB_ID",
            },
            HelpEntry {
                name: "MULTISHELL_WORKTREE_ID",
                summary: "Its worktree's WORKTREE_ID",
            },
            HelpEntry {
                name: "MULTISHELL_WORKTREE_PATH",
                summary: "That worktree's directory",
            },
            HelpEntry {
                name: "MULTISHELL_PORT",
                summary: "First port of the worktree's block, if any",
            },
            HelpEntry {
                name: "MULTISHELL_SOCKET",
                summary: "The socket reports go to",
            },
            HelpEntry {
                name: "MULTISHELL_APP_PID",
                summary: "The app's pid",
            },
            HelpEntry {
                name: "MULTISHELL_LEADING_PATH",
                summary: "PATH entries the shell puts back in front",
            },
            HelpEntry {
                name: "MULTISHELL_USER_ZDOTDIR",
                summary: "zsh only: your ZDOTDIR, which ours chains to",
            },
        ],
    },
    HelpGroup {
        title: "Also in a project action's script",
        entries: &[
            HelpEntry {
                name: "MULTISHELL_BRANCH",
                summary: "The branch, or a short SHA",
            },
            HelpEntry {
                name: "MULTISHELL_WORKTREE_NAME",
                summary: "The worktree's name in the sidebar",
            },
            HelpEntry {
                name: "MULTISHELL_PROJECT_NAME",
                summary: "The repository's name",
            },
            HelpEntry {
                name: "MULTISHELL_PROJECT_PATH",
                summary: "The repository root",
            },
        ],
    },
];

const NOTES: &str = "\
A custom agent command gets only the variables its placeholders read:
{{branch}} reads MULTISHELL_BRANCH, {{worktree}} MULTISHELL_WORKTREE_NAME,
and so on, with {{task}} in MULTISHELL_TASK. An agent's flags get no
variables: each placeholder's value goes into the argument it was typed in.

The worktree's id, path and port are what they were when the shell
started: a tab moved to another worktree keeps the old ones until its
shells are reopened. The pane and tab ids never change. An action unsets
its extra variables before its tab's shell takes over.";

pub(super) fn environment_help(style: TextStyle) -> String {
    let heading = style.bold(&format!("multishell help {ENVIRONMENT_TOPIC}"))
        + ": what a pane's shell is given";
    let mut sections = vec![heading];
    sections.extend(GROUPS.iter().map(|group| group.rendered(style)));
    sections.push(NOTES.to_owned());
    sections.join("\n\n") + "\n"
}

#[cfg(test)]
mod tests {
    use multishell_core::shared::agents::TASK_VARIABLE;
    use multishell_core::shared::worktree_placeholder::WorktreePlaceholder;

    use super::*;

    #[test]
    fn every_placeholders_variable_and_the_tasks_is_named() {
        let help = environment_help(TextStyle::plain());

        for variable in WorktreePlaceholder::ALL
            .iter()
            .map(|placeholder| placeholder.variable())
            .chain([TASK_VARIABLE])
        {
            assert!(help.contains(variable), "{variable}");
        }
    }
}
