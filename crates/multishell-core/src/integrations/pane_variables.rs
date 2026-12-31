//! The variables a pane's programs find their pane and app by. The helper reads what the daemon
//! and the app set.

use super::agents::TASK_VARIABLE;
use crate::model::worktree_placeholder::WorktreePlaceholder;

/// The pane a hook inside it names when it reports.
pub const PANE_ID: &str = "MULTISHELL_PANE_ID";
pub const TAB_ID: &str = "MULTISHELL_TAB_ID";
pub const WORKTREE_ID: &str = "MULTISHELL_WORKTREE_ID";
/// Where a hook inside the pane reports.
pub const SOCKET: &str = "MULTISHELL_SOCKET";
/// The process the pane's shell is a child of, where the helper's walk up
/// from a prompt stops: the app, or a host's daemon.
pub const APP_PID: &str = "MULTISHELL_APP_PID";
/// What the shell puts back in front of PATH once a login profile has moved
/// it; docs/design/terminals/sessions.md.
pub const LEADING_PATH: &str = "MULTISHELL_LEADING_PATH";

/// The user's own ZDOTDIR, where they have one: zsh is given ours, whose startup
/// files read theirs from here.
pub const USER_ZDOTDIR: &str = "MULTISHELL_USER_ZDOTDIR";

/// Each one a pane, its custom command or its action can be given.
pub fn all() -> impl Iterator<Item = &'static str> {
    [
        PANE_ID,
        TAB_ID,
        WORKTREE_ID,
        SOCKET,
        APP_PID,
        LEADING_PATH,
        USER_ZDOTDIR,
        TASK_VARIABLE,
    ]
    .into_iter()
    .chain(
        WorktreePlaceholder::ALL
            .iter()
            .copied()
            .map(WorktreePlaceholder::variable),
    )
}
