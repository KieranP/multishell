//! Which agent a pane has at its prompt, and whether one is still working.

use gpui::App;
use multishell_core::model::session::TerminalSession;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::id::PaneId;
use multishell_daemon::SessionSummary;

use crate::agent_launch::agent_display_name;
use crate::words::t;
use crate::workspace::open_workspace;
use crate::workspace_state::saved_workspace;

/// The agent the shell says holds the prompt, else the one the pane opened as.
pub(crate) fn agent_at_prompt<'a>(
    summary: Option<&'a SessionSummary>,
    session: Option<&'a TerminalSession>,
) -> Option<&'a str> {
    summary
        .and_then(|summary| summary.agent.as_deref())
        .or_else(|| session?.agent_id.as_deref())
}

/// Whether an agent in any of the sessions reported it is still working.
pub(crate) fn is_agent_working_in(sessions: &[PaneId], cx: &App) -> bool {
    let Some(workspace) = open_workspace(cx) else {
        return false;
    };
    workspace.panes().read(cx).is_agent_working_in(sessions)
}

/// The first agent still working in the worktree, by name.
pub(crate) fn working_agent_in(worktree: &WorktreeId, cx: &App) -> Option<String> {
    saved_workspace(cx)?
        .sessions_in(worktree)
        .find_map(|session| {
            let summary = working_summary(session.id, cx)?;
            let agent = agent_at_prompt(Some(summary), Some(session));
            Some(agent.map_or_else(|| t!("base-update-an-agent"), agent_display_name))
        })
}

/// `None` inside an update of the main window, which is then not there to read.
fn working_summary(session: PaneId, cx: &App) -> Option<&SessionSummary> {
    let workspace = open_workspace(cx)?;
    let summary = workspace.panes().read(cx).summary(session)?;
    summary.is_agent_working.then_some(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reporting(agent: Option<&str>) -> SessionSummary {
        SessionSummary {
            agent: agent.map(str::to_owned),
            ..SessionSummary::default()
        }
    }

    fn opened_as(agent: &str) -> TerminalSession {
        TerminalSession {
            agent_id: Some(agent.to_owned()),
            ..TerminalSession::new(
                WorktreeId::new("/tmp/repo"),
                "/tmp/repo".into(),
                "shell".to_owned(),
            )
        }
    }

    #[test]
    fn the_agent_the_shell_reports_wins_over_the_one_the_pane_opened_as() {
        let session = opened_as("codex");
        assert_eq!(
            agent_at_prompt(Some(&reporting(Some("claude"))), Some(&session)),
            Some("claude")
        );
        assert_eq!(
            agent_at_prompt(Some(&reporting(None)), Some(&session)),
            Some("codex")
        );
        assert_eq!(agent_at_prompt(None, None), None);
    }
}
