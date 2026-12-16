//! The pull request page's Send: the checked items, their logs read first, in one
//! note for the agent. See Docs/design/services/send-feedback.md.

#[cfg(test)]
pub(crate) mod fake_log_reads;
#[cfg(not(test))]
mod log_reads;
#[cfg(test)]
mod tests;

use gpui::{AsyncWindowContext, Context, Task, WeakEntity, Window};
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::{CheckLog, PullRequestCheck, ServiceReadFailure};

#[cfg(test)]
use fake_log_reads::read_check_logs;
#[cfg(not(test))]
use log_reads::read_check_logs;

use super::of_worktree;
use super::pull_request_feedback::{checked_feedback, shown_pull_request};
use super::pull_request_note::{PullRequestFeedback, pull_request_handoff};
use crate::files_panel::{PanelPage, client_of};
use crate::handoff::choices::SendableItem;
use crate::handoff::handoff_state::{forget_miss, note_gone_while_reading, note_miss};
use crate::handoff::recipients::HandoffRecipient;
use crate::handoff::send_claim::{SendClaim, SendPhase, claim_send};
use crate::handoff::worktree_choices::{choices_of, mark_items_sent};
use crate::handoff::{Handoff, HandoffFailure, alert_if_not_written};
use crate::workspace::Workspace;
use crate::workspace_state::saved_workspace;
use crate::worktrees::display_name;

const PAGE: PanelPage = PanelPage::PullRequest;

/// What one Send carries, as the page showed it when Send was pressed.
struct Outgoing {
    number: u64,
    page: String,
    recipient: HandoffRecipient,
    items: Vec<(SendableItem, PullRequestFeedback)>,
}

impl Workspace {
    pub(crate) fn send_pull_request_feedback_from_page(
        &mut self,
        recipient: HandoffRecipient,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let sending = self.send_pull_request_feedback(recipient, true, window, cx);
        alert_if_not_written(sending, cx);
    }

    /// Answers how many items went: 0 with none checked, or while an earlier
    /// Send is under way. Dropping the task stops it.
    pub(crate) fn send_pull_request_feedback(
        &mut self,
        recipient: HandoffRecipient,
        takes_keyboard: bool,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Task<Result<usize, HandoffFailure>> {
        forget_miss(PAGE, &recipient.worktree, cx);
        let Some(claim) = claim_send(&recipient.worktree, cx) else {
            return Task::ready(Ok(0));
        };
        let outgoing =
            shown_pull_request(&recipient.worktree, cx).map(|(worktree, shown)| Outgoing {
                number: shown.number,
                page: shown.url.clone(),
                items: checked_feedback(shown, worktree, cx),
                recipient,
            });
        let Some(outgoing) = outgoing.filter(|it| !it.items.is_empty()) else {
            claim.end(cx);
            return Task::ready(Ok(0));
        };
        cx.spawn_in(window, async move |workspace, cx| {
            let sent = outgoing.send(&workspace, &claim, takes_keyboard, cx).await;
            let _app_gone = cx.update(|_, cx| claim.end(cx));
            sent
        })
    }
}

impl Outgoing {
    async fn send(
        mut self,
        workspace: &WeakEntity<Workspace>,
        claim: &SendClaim,
        takes_keyboard: bool,
        cx: &mut AsyncWindowContext,
    ) -> Result<usize, HandoffFailure> {
        if !self.can_reach_agent(workspace, cx) {
            return Err(self.missed(HandoffFailure::NotPasted, cx));
        }
        self.read_logs(claim, cx).await;
        if !self.can_reach_agent(workspace, cx) {
            let recipient = &self.recipient;
            let _app_gone = cx.update(|_, cx| note_gone_while_reading(PAGE, recipient, cx));
            return Err(HandoffFailure::NotPasted);
        }
        let Ok(Some(handoff)) = cx.update(|_, cx| self.note(cx)) else {
            return Ok(0);
        };
        let recipient = self.recipient.clone();
        let handing_over = workspace.update_in(cx, |workspace, window, cx| {
            workspace.hand_over(handoff, recipient, takes_keyboard, window, cx)
        });
        let handed_over = match handing_over {
            Ok(handing_over) => handing_over.await,
            Err(_window_closed) => Err(HandoffFailure::NotPasted),
        };
        if let Err(failure) = handed_over {
            return Err(self.missed(failure, cx));
        }
        let items: Vec<SendableItem> = self.items.into_iter().map(|(item, _)| item).collect();
        let HandoffRecipient {
            worktree,
            agent_name,
            ..
        } = &self.recipient;
        let _app_gone = cx.update(|_, cx| mark_items_sent(PAGE, worktree, &items, agent_name, cx));
        Ok(items.len())
    }

    fn can_reach_agent(
        &self,
        workspace: &WeakEntity<Workspace>,
        cx: &mut AsyncWindowContext,
    ) -> bool {
        let reached = workspace.update(cx, |it, cx| it.can_hand_to(&self.recipient, cx));
        reached.unwrap_or(false)
    }

    fn missed(&self, failure: HandoffFailure, cx: &mut AsyncWindowContext) -> HandoffFailure {
        let _app_gone = cx.update(|_, cx| note_miss(&failure, &self.recipient, PAGE, cx));
        failure
    }

    /// A log that cannot be read is sent as its failure: one should not hold
    /// back the rest.
    async fn read_logs(&mut self, claim: &SendClaim, cx: &mut AsyncWindowContext) {
        let checks: Vec<PullRequestCheck> = with_logs(&mut self.items)
            .map(|(check, _)| check.clone())
            .collect();
        let asked = checks.len();
        if asked == 0 {
            return;
        }
        let worktree: WorktreeId = self.recipient.worktree.clone();
        let client = cx.update(|_, cx| {
            claim.enter(SendPhase::ReadingLogs(asked), cx);
            client_of(&worktree, cx)
        });
        let client = client.ok().flatten();
        let read = read_check_logs(client, worktree, self.page.clone(), checks, cx).await;
        let logs = read.unwrap_or_else(|error| {
            let failure = ServiceReadFailure::Said(error.to_string());
            vec![CheckLog::Failed(failure); asked]
        });
        for ((_, log), read) in with_logs(&mut self.items).zip(logs) {
            *log = read;
        }
        let _app_gone = cx.update(|_, cx| claim.enter(SendPhase::Preparing, cx));
    }

    /// Only what is checked still: a box unchecked, or an item sent, while the
    /// logs were read is the user's last word.
    fn note(&mut self, cx: &gpui::App) -> Option<Handoff> {
        let choices = choices_of(&self.recipient.worktree, cx);
        self.items.retain(|(item, _)| choices.is_checked(item));
        let workspace = saved_workspace(cx)?;
        let worktree = workspace.worktree(&self.recipient.worktree)?;
        let local_tip = of_worktree(worktree, cx).and_then(|it| it.local_tip.as_deref());
        let name = display_name(workspace, worktree);
        let feedback = self.items.iter().map(|(_, feedback)| feedback);
        (!self.items.is_empty())
            .then(|| pull_request_handoff(self.number, feedback, local_tip, &name))
    }
}

/// The checks whose logs the host has, each with the place for its log.
fn with_logs(
    items: &mut [(SendableItem, PullRequestFeedback)],
) -> impl Iterator<Item = (&PullRequestCheck, &mut CheckLog)> {
    items.iter_mut().filter_map(|(_, feedback)| match feedback {
        PullRequestFeedback::Check { check, log, .. } if check.has_log => Some((&*check, log)),
        _ => None,
    })
}
