//! Every open pane as a card, read from the saved workspace, its shell's
//! summary and its worktree's git state.

use std::collections::HashSet;

use gpui::App;
use multishell_core::integrations::shells::program_name;
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::SessionSummary;

use super::activity::runtime;
use super::board::BoardCard;
use crate::agent_launch::shell_name;
use crate::git_state;
use crate::tabs::{OpenPanes, listed_panes};
use crate::words::t;
use crate::workspace_state::saved_workspace;

/// The words a pane's dot comes with: its agent's own question, else its report's.
fn report_message(summary: &SessionSummary) -> Option<String> {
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
        let worktree_name = workspace.display_name_of(worktree);
        let has_custom_name = workspace.custom_name_of(worktree.id()).is_some();
        let status = git_state::status_of(worktree.id(), cx).cloned();
        for tab in workspace.tabs_in(worktree.id()) {
            for pane in listed_panes(tab, workspace, panes, cx) {
                if panes.pane(pane.id).is_none() {
                    continue;
                }
                cards.push(BoardCard {
                    pane: pane.id,
                    tab: tab.id,
                    worktree: worktree.id().clone(),
                    agent: pane.agent.map(str::to_owned),
                    is_action: pane.is_action,
                    project_name: project_name.clone(),
                    worktree_name: worktree_name.clone(),
                    has_custom_name,
                    state: pane.state,
                    since: pane.since,
                    message: pane.summary.and_then(report_message),
                    runtime: runtime(pane.id, pane.state, cx),
                    workers: pane.workers(),
                    number: pane.number,
                    pane_count: pane.pane_count,
                    status: status.clone(),
                    title: pane.title,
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
    Some(match chosen {
        Some(shell) => program_name(&shell).to_owned(),
        None => shell_name(project.host.as_deref(), cx),
    })
}

#[cfg(test)]
mod tests {
    use multishell_core::model::project::ProjectId;

    use super::*;

    fn summary_of(agent: Option<&str>) -> SessionSummary {
        SessionSummary {
            agent: agent.map(str::to_owned),
            ..SessionSummary::default()
        }
    }

    #[test]
    fn a_saved_pane_whose_shell_has_not_started_has_no_card() {
        let (_folder, mut store) = crate::workspace_state::empty_store_for_test();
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
    fn an_agents_question_is_shown_over_its_reports_words() {
        let mut summary = summary_of(Some("claude"));
        summary.detail.message = Some("Needs Bash".to_owned());
        assert_eq!(report_message(&summary).as_deref(), Some("Needs Bash"));
        summary.detail.asks_question = true;
        assert_eq!(
            report_message(&summary).as_deref(),
            Some("An agent needs your input")
        );
    }
}
