//! What the shell or pane that launched the daemon kept about its own session,
//! given to no program here; Docs/design/terminals/sessions.md says why.

use std::sync::OnceLock;

const MISE_PREFIX: &str = "__MISE_";
/// What direnv loaded, not its settings such as its log format.
const DIRENV_RECORD: [&str; 4] = ["DIRENV_DIFF", "DIRENV_DIR", "DIRENV_FILE", "DIRENV_WATCHES"];
/// What a pane of another Multishell was given. Left in, a hook would report
/// to that app's pane.
const PANE_RECORD: [&str; 13] = [
    "MULTISHELL_APP_PID",
    "MULTISHELL_BRANCH",
    "MULTISHELL_LEADING_PATH",
    "MULTISHELL_PANE_ID",
    "MULTISHELL_PORT",
    "MULTISHELL_PROJECT_NAME",
    "MULTISHELL_PROJECT_PATH",
    "MULTISHELL_SOCKET",
    "MULTISHELL_TAB_ID",
    "MULTISHELL_TASK",
    "MULTISHELL_WORKTREE_ID",
    "MULTISHELL_WORKTREE_NAME",
    "MULTISHELL_WORKTREE_PATH",
];

/// The names the daemon's own environment holds of it. Read once, as a running
/// process's environment does not change.
pub(crate) fn inherited_shell_state() -> &'static [String] {
    static NAMES: OnceLock<Vec<String>> = OnceLock::new();
    NAMES.get_or_init(|| {
        std::env::vars_os()
            .filter_map(|(name, _)| name.into_string().ok())
            .filter(|name| is_shell_state(name))
            .collect()
    })
}

fn is_shell_state(name: &str) -> bool {
    name.starts_with(MISE_PREFIX) || DIRENV_RECORD.contains(&name) || PANE_RECORD.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_mise_and_direnv_recorded_is_shell_state_and_their_settings_are_not() {
        for name in [
            "__MISE_ORIG_PATH",
            "__MISE_DIFF",
            "__MISE_SESSION",
            "DIRENV_DIFF",
            "DIRENV_DIR",
            "DIRENV_FILE",
            "DIRENV_WATCHES",
        ] {
            assert!(is_shell_state(name), "{name}");
        }
        for name in [
            "DIRENV_LOG_FORMAT",
            "MISE_DATA_DIR",
            "__CF_USER_TEXT_ENCODING",
            "PATH",
        ] {
            assert!(!is_shell_state(name), "{name}");
        }
    }

    #[test]
    fn what_a_launching_pane_was_given_is_shell_state_and_a_tests_socket_is_not() {
        for name in PANE_RECORD {
            assert!(is_shell_state(name), "{name}");
        }
        assert!(!is_shell_state("MULTISHELL_CONTROL_SOCKET"));
    }
}
