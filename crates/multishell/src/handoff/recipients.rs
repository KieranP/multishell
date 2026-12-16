//! The agent panes a Send can go to.

use gpui::App;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::id::SessionId;

use crate::agent_launch::agent_display_name;
use crate::workspace::Workspace;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HandoffRecipient {
    pub(crate) pane: SessionId,
    pub(crate) worktree: WorktreeId,
    pub(crate) agent_id: String,
    pub(crate) agent_name: String,
}

impl Workspace {
    /// The worktree's panes with an agent running in them, working or not, in
    /// the board's order.
    pub(crate) fn handoff_recipients(
        &self,
        worktree: &WorktreeId,
        cx: &App,
    ) -> Vec<HandoffRecipient> {
        let panes = self.panes().read(cx);
        let columns = self.agent_board(cx).columns.into_iter();
        columns
            .flat_map(|column| column.cards)
            .filter(|card| card.worktree == *worktree && panes.has_shell(card.pane, cx))
            .filter_map(|card| {
                let agent_id = card.agent?;
                Some(HandoffRecipient {
                    pane: card.pane,
                    worktree: card.worktree,
                    agent_name: agent_display_name(&agent_id),
                    agent_id,
                })
            })
            .collect()
    }

    /// The pane, while it is the worktree's and has an agent.
    pub(crate) fn handoff_recipient(
        &self,
        pane: SessionId,
        worktree: &WorktreeId,
        cx: &App,
    ) -> Option<HandoffRecipient> {
        let recipients = self.handoff_recipients(worktree, cx);
        recipients.into_iter().find(|it| it.pane == pane)
    }
}
