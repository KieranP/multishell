//! The pull request page's Send: the checked items, their logs read first, in one
//! note for the agent. See Docs/design/services/send-feedback.md.

mod daemon_reads;
#[cfg(test)]
pub(crate) mod fake_daemon_reads;
mod feedback_reads;
#[cfg(test)]
pub(crate) mod tests;

use gpui::{App, AsyncWindowContext, Context, Task, WeakEntity, Window};
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::{
    CheckLog, PullRequest, PullRequestCheck, PullRequestPageParts, ServiceReadFailure,
};

#[cfg(not(test))]
use daemon_reads::read_check_logs;
#[cfg(test)]
use fake_daemon_reads::read_check_logs;
use feedback_reads::{note_nothing_to_send, read_feedback};

use super::of_worktree;
use super::pull_request_feedback::{checked_feedback, shown_pull_request};
use super::pull_request_note::{PullRequestFeedback, pull_request_handoff};
use crate::files_panel::{PanelPage, client_of};
use crate::handoff::choices::SendableItem;
use crate::handoff::handoff_state::{forget_miss, note_gone_while_reading, note_miss};
use crate::handoff::recipients::HandoffRecipient;
use crate::handoff::send_claim::{ItemHold, SendClaim, SendPhase, claim_send, hold_items, is_held};
use crate::handoff::send_outcome::{NotSent, SendTarget, Sent};
use crate::handoff::worktree_choices::{choices_of, mark_items_sent};
use crate::handoff::{Handoff, HandoffFailure, alert_if_not_written};
use crate::workspace::Workspace;
use crate::workspace_state::saved_workspace;
use crate::worktrees::display_name;

const PAGE: PanelPage = PanelPage::PullRequest;
const BOTH_PARTS: PullRequestPageParts = PullRequestPageParts {
    checks: true,
    threads: true,
};

pub(crate) struct PullRequestSend {
    pub(crate) worktree: WorktreeId,
    pub(crate) target: SendTarget,
    /// Only their checked items go.
    pub(crate) parts: PullRequestPageParts,
    pub(crate) takes_keyboard: bool,
}

/// What one Send carries, as it was when the Send began.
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
        let order = PullRequestSend {
            worktree: recipient.worktree.clone(),
            target: SendTarget::Drawn(recipient),
            parts: BOTH_PARTS,
            takes_keyboard: true,
        };
        let never = std::future::pending();
        let sending = self.send_pull_request_feedback(order, never, window, cx);
        let failure = async move { sending.await.err()?.hand_over_failure() };
        alert_if_not_written(failure, cx);
    }

    /// `stopped_by` ending first pastes nothing. One of threads alone goes while
    /// another reads the checks' logs, which then leaves what went out of its own.
    pub(crate) fn send_pull_request_feedback(
        &mut self,
        order: PullRequestSend,
        stopped_by: impl Future<Output = ()> + 'static,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Task<Result<Sent, NotSent>> {
        let Some((_, pull_request)) = shown_pull_request(&order.worktree, cx) else {
            return Task::ready(Err(NotSent::NoPage));
        };
        let pull_request = pull_request.clone();
        forget_miss(PAGE, &order.worktree, cx);
        let claim = match order.parts.checks {
            true => match claim_send(&order.worktree, cx) {
                None => return Task::ready(Err(NotSent::AlreadySending)),
                claim => claim,
            },
            false => None,
        };
        cx.spawn_in(window, async move |workspace, cx| {
            // Biased, so a mention that was pasted is always marked sent.
            let sent = tokio::select! {
                biased;
                sent = order.send(pull_request, claim.as_ref(), &workspace, cx) => sent,
                () = stopped_by => Err(NotSent::Stopped),
            };
            let _app_gone = cx.update(|_, cx| claim.map(|it| it.end(cx)));
            sent
        })
    }
}

impl PullRequestSend {
    async fn send(
        self,
        mut pull_request: PullRequest,
        claim: Option<&SendClaim>,
        workspace: &WeakEntity<Workspace>,
        cx: &mut AsyncWindowContext,
    ) -> Result<Sent, NotSent> {
        let worktree = &self.worktree;
        let reading = read_feedback(worktree, &pull_request, self.parts, cx).await;
        if let Some(checks) = &reading.checks {
            pull_request.head_commit.clone_from(&checks.head_commit);
        }
        let items = cx.update(|_, cx| {
            let items = checked_feedback(&pull_request, &reading, &choices_of(worktree, cx));
            match items.is_empty() {
                true => Err(note_nothing_to_send(&reading, worktree, cx)),
                false => Ok(items),
            }
        });
        let items = items.unwrap_or(Err(NotSent::NoRecipient))?;
        let recipient = workspace.update(cx, |workspace, cx| {
            workspace.recipient_of(&self.target, PAGE, worktree, cx)
        });
        let outgoing = Outgoing {
            number: pull_request.number,
            page: pull_request.url,
            recipient: recipient.unwrap_or(Err(NotSent::NoRecipient))?,
            items,
        };
        outgoing
            .send(workspace, claim, self.takes_keyboard, cx)
            .await
    }
}

impl Outgoing {
    async fn send(
        mut self,
        workspace: &WeakEntity<Workspace>,
        claim: Option<&SendClaim>,
        takes_keyboard: bool,
        cx: &mut AsyncWindowContext,
    ) -> Result<Sent, NotSent> {
        self.read_logs(claim, cx).await;
        if !self.can_reach_agent(workspace, cx) {
            let recipient = &self.recipient;
            let _app_gone = cx.update(|_, cx| note_gone_while_reading(PAGE, recipient, cx));
            return Err(NotSent::NoRecipient);
        }
        let held = cx.update(|_, cx| self.hold_still_checked(cx));
        let (handoff, _held) = held.unwrap_or(Err(NotSent::NoRecipient))?;
        let recipient = self.recipient.clone();
        let handing_over = workspace.update_in(cx, |workspace, window, cx| {
            workspace.hand_over(handoff, recipient, takes_keyboard, window, cx)
        });
        let handed_over = match handing_over {
            Ok(handing_over) => handing_over.await,
            Err(_window_closed) => Err(HandoffFailure::NotPasted),
        };
        let Outgoing {
            recipient, items, ..
        } = self;
        if let Err(failure) = handed_over {
            let _app_gone = cx.update(|_, cx| note_miss(&failure, &recipient, PAGE, cx));
            return Err(NotSent::NotHandedOver(recipient.pane, failure));
        }
        let items: Vec<SendableItem> = items.into_iter().map(|(item, _)| item).collect();
        let (worktree, agent_name) = (&recipient.worktree, &recipient.agent_name);
        let _app_gone = cx.update(|_, cx| mark_items_sent(PAGE, worktree, &items, agent_name, cx));
        Ok(Sent {
            item_count: items.len(),
            recipient,
        })
    }

    fn can_reach_agent(
        &self,
        workspace: &WeakEntity<Workspace>,
        cx: &mut AsyncWindowContext,
    ) -> bool {
        let reached = workspace.update(cx, |it, cx| it.can_hand_to(&self.recipient, cx));
        reached.unwrap_or(false)
    }

    /// A log that cannot be read is sent as its failure: one should not hold
    /// back the rest.
    async fn read_logs(&mut self, claim: Option<&SendClaim>, cx: &mut AsyncWindowContext) {
        let checks: Vec<PullRequestCheck> = with_logs(&mut self.items)
            .map(|(check, _)| check.clone())
            .collect();
        let asked = checks.len();
        if asked == 0 {
            return;
        }
        let worktree: WorktreeId = self.recipient.worktree.clone();
        let client = cx.update(|_, cx| {
            enter(claim, SendPhase::ReadingLogs(asked), cx);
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
        let _app_gone = cx.update(|_, cx| enter(claim, SendPhase::Preparing, cx));
    }

    /// Only what is checked still and on its way in no other Send: a box unchecked,
    /// or an item sent, while the logs were read is the user's last word.
    fn hold_still_checked(&mut self, cx: &mut App) -> Result<(Handoff, ItemHold), NotSent> {
        let worktree = &self.recipient.worktree;
        let choices = choices_of(worktree, cx);
        self.items.retain(|(item, _)| choices.is_checked(item));
        let is_any_checked = !self.items.is_empty();
        self.items.retain(|(item, _)| !is_held(worktree, item, cx));
        if self.items.is_empty() {
            return Err(match is_any_checked {
                true => NotSent::AlreadySending,
                false => NotSent::NothingChecked,
            });
        }
        let handoff = self.note(cx).ok_or(NotSent::NoRecipient)?;
        let hold = hold_items(worktree, self.items.iter().map(|(item, _)| item), cx);
        Ok((handoff, hold))
    }

    /// `None` for a worktree removed meanwhile.
    fn note(&self, cx: &App) -> Option<Handoff> {
        let workspace = saved_workspace(cx)?;
        let worktree = workspace.worktree(&self.recipient.worktree)?;
        let local_tip = of_worktree(worktree, cx).and_then(|it| it.local_tip.as_deref());
        let name = display_name(workspace, worktree);
        let feedback = self.items.iter().map(|(_, feedback)| feedback);
        Some(pull_request_handoff(
            self.number,
            feedback,
            local_tip,
            &name,
        ))
    }
}

fn enter(claim: Option<&SendClaim>, phase: SendPhase, cx: &mut App) {
    if let Some(claim) = claim {
        claim.enter(phase, cx);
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
