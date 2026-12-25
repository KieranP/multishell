//! Every open pane as a card, read from the saved workspace, its shell's
//! summary and its worktree's git state.

use std::collections::HashSet;

use gpui::App;
use multishell_core::model::session::TerminalSession;
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::SessionSummary;

use super::activity::{began_for, runtime};
use super::board::BoardCard;
use crate::agent_launch::shell_name;
use crate::git_state;
use crate::tabs::{OpenPanes, numbered_panes, pane_title};
use crate::words::t;
use crate::workspace_state::saved_workspace;
use crate::worktrees::display_name;

/// The agent the shell says holds the prompt, else the one the pane opened as.
pub(crate) fn agent_at_prompt<'a>(
    summary: Option<&'a SessionSummary>,
    session: Option<&'a TerminalSession>,
) -> Option<&'a str> {
    summary
        .and_then(|summary| summary.agent.as_deref())
        .or_else(|| session?.agent_id.as_deref())
}

/// The words a pane's dot comes with: its agent's own question, else its report's.
pub(crate) fn shown_message(summary: &SessionSummary) -> Option<String> {
    if summary.detail.asks_question {
        return Some(t!("notification-agent-question"));
    }
    summary.detail.message.clone()
}

/// None for a saved pane whose worktree has not started its shells, as nothing runs in it. A pane
/// in a worktree two projects list has one card, the first project's.
pub(crate) fn board_cards(panes: &OpenPanes, cx: &App) -> Vec<BoardCard> {
    let Some(workspace) = saved_workspace(cx) else {
        return Vec::new();
    };
    let mut cards = Vec::new();
    let mut carded = HashSet::new();
    for worktree in &workspace.worktrees {
        if !carded.insert(worktree.id()) {
            continue;
        }
        let project_name = workspace
            .project(&worktree.project_id)
            .map(|project| project.name())
            .unwrap_or_default();
        let worktree_name = display_name(workspace, worktree);
        let has_custom_name = workspace.custom_worktree_names.contains_key(worktree.id());
        let status = git_state::status_of(worktree.id(), cx).cloned();
        for tab in workspace.tabs_in(worktree.id()) {
            let numbered = numbered_panes(tab);
            let pane_count = numbered.len();
            for (pane, number) in numbered {
                if panes.pane(pane).is_none() {
                    continue;
                }
                let session = workspace.session(pane);
                let summary = panes.summary(pane);
                let state = summary.and_then(|summary| summary.state);
                cards.push(BoardCard {
                    pane,
                    tab: tab.id,
                    worktree: worktree.id().clone(),
                    agent: agent_at_prompt(summary, session).map(str::to_owned),
                    is_action: session.is_some_and(|session| session.action_name.is_some()),
                    title: pane_title(tab, session, summary, cx),
                    project_name: project_name.clone(),
                    worktree_name: worktree_name.clone(),
                    has_custom_name,
                    state,
                    since: summary.and_then(|summary| began_for(pane, summary.detail.age, cx)),
                    message: summary.and_then(shown_message),
                    runtime: runtime(pane, state, cx),
                    workers: summary
                        .map(|summary| summary.detail.workers.clone())
                        .unwrap_or_default(),
                    number,
                    pane_count,
                    status: status.clone(),
                });
            }
        }
    }
    cards
}

/// The shell `worktree`'s panes run, by name, for a card with no agent.
pub(super) fn shell_name_in(worktree: &WorktreeId, cx: &App) -> Option<String> {
    let workspace = saved_workspace(cx)?;
    let project = workspace.project_of(worktree)?;
    let chosen = workspace.shell_path_for(project);
    let chosen = chosen.as_deref().and_then(|it| it.rsplit('/').next());
    Some(match chosen {
        Some(name) => name.to_owned(),
        None => shell_name(project.host.as_deref(), cx),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use multishell_core::model::project::ProjectId;

    fn summary_of(agent: Option<&str>) -> SessionSummary {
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
    fn a_saved_pane_whose_shell_has_not_started_has_no_card() {
        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) = multishell_core::store::WorkspaceStore::restored_from(
            multishell_core::store::StateFile::new(folder.path().join("state.json")),
        );
        let repository = std::path::Path::new("/repos/demo");
        store.add_project(repository, None);
        let worktree = multishell_core::model::worktree::Worktree::new(
            repository,
            ProjectId::new(repository),
            "main".to_owned(),
        );
        store.replace_worktrees(
            vec![worktree],
            &ProjectId::new(repository),
            &Default::default(),
        );
        store
            .open_tab(&WorktreeId::new(repository), None, None)
            .unwrap();
        let cx = gpui::TestAppContext::single();

        let cards = cx.update(|cx| {
            crate::workspace_state::set_store_for_test(store, cx);
            board_cards(&OpenPanes::default(), cx)
        });

        assert!(cards.is_empty());
    }

    #[test]
    fn the_agent_the_shell_reports_wins_over_the_one_the_pane_opened_as() {
        let session = opened_as("codex");
        assert_eq!(
            agent_at_prompt(Some(&summary_of(Some("claude"))), Some(&session)),
            Some("claude")
        );
        assert_eq!(
            agent_at_prompt(Some(&summary_of(None)), Some(&session)),
            Some("codex")
        );
        assert_eq!(agent_at_prompt(None, None), None);
    }

    #[test]
    fn an_agents_question_is_shown_over_its_reports_words() {
        let mut summary = summary_of(Some("claude"));
        summary.detail.message = Some("Needs Bash".to_owned());
        assert_eq!(shown_message(&summary).as_deref(), Some("Needs Bash"));
        summary.detail.asks_question = true;
        assert_eq!(
            shown_message(&summary).as_deref(),
            Some("An agent needs your input")
        );
    }
}
