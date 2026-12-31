//! Where a Send of a page's items is to go and what became of it, for the page
//! and the helper alike. See docs/design/services/send-feedback.md.

use gpui::Context;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::id::PaneId;

use super::HandoffFailure;
use super::handoff_state::{note_miss, note_pane_gone, picked_recipient};
use super::recipients::{HandoffRecipient, handoff_recipients};
use crate::files_panel::PanelPage;
use crate::workspace::Workspace;
use crate::workspace_state::saved_workspace;

#[derive(Clone, Debug)]
pub(crate) enum SendTarget {
    /// As the page's picker drew it when Send was pressed.
    Drawn(HandoffRecipient),
    /// The pane a script named, else the one the picker shows.
    Named(Option<PaneId>),
}

impl SendTarget {
    /// A script's Send leaves the keyboard where it is.
    pub(crate) fn takes_keyboard(&self) -> bool {
        matches!(self, SendTarget::Drawn(_))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Sent {
    pub(crate) item_count: usize,
    pub(crate) recipient: HandoffRecipient,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NotSent {
    /// An earlier Send has the items, or is still reading what they say.
    AlreadySending,
    /// Why, in the tool's words.
    ChecksNotRead(String),
    ThreadsNotRead(String),
    /// The worktree has nothing for the page to show.
    NoPage,
    /// No pane with an agent, or not the one named, or gone while the logs were read.
    NoRecipient,
    NothingChecked,
    NotHandedOver(PaneId, HandoffFailure),
    /// Whoever asked for it called it off.
    Stopped,
}

impl NotSent {
    pub(crate) fn hand_over_failure(self) -> Option<HandoffFailure> {
        match self {
            NotSent::NotHandedOver(_, failure) => Some(failure),
            _ => None,
        }
    }
}

/// `stopped_by` ending first pastes nothing. The Send is polled before it, so a
/// mention that was pasted is always marked sent.
pub(crate) async fn unless_stopped(
    sending: impl Future<Output = Result<Sent, NotSent>>,
    stopped_by: impl Future<Output = ()>,
) -> Result<Sent, NotSent> {
    tokio::select! {
        biased;
        sent = sending => sent,
        () = stopped_by => Err(NotSent::Stopped),
    }
}

impl Workspace {
    /// Who a Send goes to, why there is nobody said over `page`'s foot. A script's
    /// never goes to another in the named one's place.
    pub(crate) fn recipient_of(
        &self,
        target: &SendTarget,
        page: PanelPage,
        worktree: &WorktreeId,
        cx: &mut Context<Workspace>,
    ) -> Result<HandoffRecipient, NotSent> {
        let recipients = handoff_recipients(worktree, self.panes().read(cx), cx);
        let listed = match target {
            SendTarget::Drawn(drawn) => recipients.iter().find(|it| it.recipient == *drawn),
            SendTarget::Named(Some(pane)) => {
                recipients.iter().find(|it| it.recipient.pane == *pane)
            }
            SendTarget::Named(None) => picked_recipient(&recipients, worktree, cx),
        };
        if let Some(listed) = listed {
            return Ok(listed.recipient.clone());
        }
        match target {
            SendTarget::Drawn(drawn) => {
                note_miss(&HandoffFailure::NotPasted, drawn, page, cx);
            }
            SendTarget::Named(Some(pane)) => {
                let is_open = saved_workspace(cx).is_none_or(|it| it.session(*pane).is_some());
                if !is_open {
                    note_pane_gone(page, worktree, cx);
                }
            }
            SendTarget::Named(None) => {}
        }
        Err(NotSent::NoRecipient)
    }
}
