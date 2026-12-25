//! The agent panes a Send can go to, and the one it goes to unless told.

use gpui::App;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::continuous_instant::ContinuousInstant;
use multishell_core::shared::id::PaneId;

use crate::agent_launch::agent_display_name;
use crate::agents::{AgentBoard, BoardLane, board_cards, short_elapsed_since};
use crate::tabs::OpenPanes;
use crate::words::t;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HandoffRecipient {
    pub(crate) pane: PaneId,
    pub(crate) worktree: WorktreeId,
    pub(crate) agent_id: String,
    pub(crate) agent_name: String,
}

/// A recipient as the picker lists it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ListedRecipient {
    pub(crate) recipient: HandoffRecipient,
    pub(crate) tab_title: String,
    pub(crate) lane: BoardLane,
    pub(crate) since: Option<ContinuousInstant>,
}

impl ListedRecipient {
    /// "working for 6m", "at its prompt".
    fn state_text(&self, now: ContinuousInstant) -> String {
        match self.lane {
            BoardLane::Working => match short_elapsed_since(self.since, now) {
                Some(elapsed) => t!("handoff-recipient-working-for", elapsed = elapsed),
                None => t!("lane-working-in-sentence"),
            },
            BoardLane::Waiting => t!("lane-waiting-in-sentence"),
            BoardLane::Done | BoardLane::Idle => t!("handoff-recipient-at-prompt"),
        }
    }

    pub(super) fn menu_text(&self, now: ContinuousInstant) -> String {
        t!(
            "handoff-recipient-item",
            agent = self.recipient.agent_name.as_str(),
            tab = self.tab_title.as_str(),
            state = self.state_text(now)
        )
    }
}

/// The worktree's panes with an agent running in them, working or not, in the
/// board's order.
pub(crate) fn handoff_recipients(
    worktree: &WorktreeId,
    panes: &OpenPanes,
    cx: &App,
) -> Vec<ListedRecipient> {
    let board = AgentBoard::new(board_cards(panes, cx), false);
    let cards = board.columns.into_iter().flat_map(|column| column.cards);
    cards
        .filter(|card| card.worktree == *worktree && panes.has_shell(card.pane))
        .filter_map(|card| {
            let lane = card.lane();
            let agent_id = card.agent?;
            Some(ListedRecipient {
                recipient: HandoffRecipient {
                    pane: card.pane,
                    worktree: card.worktree,
                    agent_name: agent_display_name(&agent_id),
                    agent_id,
                },
                tab_title: card.title,
                lane,
                since: card.since,
            })
        })
        .collect()
}

/// The one picked, else the agent focused last, else the first.
pub(super) fn recipient_shown<'a>(
    recipients: &'a [ListedRecipient],
    picked: Option<PaneId>,
    focused_newest_first: &[PaneId],
) -> Option<&'a ListedRecipient> {
    let preferred = picked.iter().chain(focused_newest_first);
    preferred
        .filter_map(|pane| recipients.iter().find(|it| it.recipient.pane == *pane))
        .next()
        .or(recipients.first())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn listed(lane: BoardLane, since: Option<ContinuousInstant>) -> ListedRecipient {
        ListedRecipient {
            recipient: HandoffRecipient {
                pane: PaneId::new(),
                worktree: WorktreeId::new("/repos/demo"),
                agent_id: "codex".to_owned(),
                agent_name: "Codex".to_owned(),
            },
            tab_title: "Fix the parser".to_owned(),
            lane,
            since,
        }
    }

    #[test]
    fn the_picker_lists_each_agent_with_its_tab_and_state() {
        let now = ContinuousInstant::now();
        let working_since = now.checked_sub(Duration::from_secs(360));
        let said = |lane, since| listed(lane, since).menu_text(now);

        assert_eq!(
            said(BoardLane::Working, working_since),
            "Codex · Fix the parser · working for 6m"
        );
        assert_eq!(
            said(BoardLane::Working, None),
            "Codex · Fix the parser · working"
        );
        assert_eq!(
            said(BoardLane::Waiting, working_since),
            "Codex · Fix the parser · waiting on you"
        );
        for lane in [BoardLane::Done, BoardLane::Idle] {
            assert_eq!(
                said(lane, working_since),
                "Codex · Fix the parser · at its prompt"
            );
        }
    }

    #[test]
    fn the_pick_comes_before_the_agent_focused_last_and_that_before_the_first() {
        let recipients = [(); 3].map(|()| listed(BoardLane::Idle, None));
        let [first, second, third] = recipients.each_ref().map(|it| it.recipient.pane);
        let shell = PaneId::new();
        let shown = |picked, focused: &[PaneId]| {
            recipient_shown(&recipients, picked, focused).map(|it| it.recipient.pane)
        };

        assert_eq!(shown(None, &[]), Some(first));
        assert_eq!(shown(None, &[shell, third, second]), Some(third));
        assert_eq!(shown(Some(second), &[third]), Some(second));
        assert_eq!(shown(Some(shell), &[third]), Some(third));
        assert_eq!(recipient_shown(&[], Some(second), &[third]), None);
    }
}
