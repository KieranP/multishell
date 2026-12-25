//! `pr send` and `ci send`: a services' page's Send, answered with what went to
//! whom or why nothing did. See docs/design/services/send-feedback.md.

use gpui::{App, AsyncApp, Context, Task, Window};
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::files_panel::ServicePage;
use multishell_core::shared::id::PaneId;
use multishell_daemon::control::{ControlRefusal, ControlReply, WorktreeControlId, control_id};
use multishell_services::PullRequestPageParts;
use serde_json::json;
use uuid::Uuid;

use super::json_reply;
use super::pending_answer::PendingAnswer;
use super::worktree_requests::named_or_in_view;
use crate::handoff::HandoffFailure;
use crate::handoff::send_outcome::{NotSent, SendTarget, Sent};
use crate::services::send_pull_request::PullRequestSend;
use crate::workspace::{Workspace, workspace_window};

/// Replied once the agent's prompt has the mention. The helper's exit, Ctrl-C
/// included, stops it.
pub(super) fn send_pull_request_feedback(
    worktree: Option<WorktreeControlId>,
    to: Option<Uuid>,
    parts: PullRequestPageParts,
    withdrawn: impl Future<Output = ()> + 'static,
    pending: PendingAnswer,
    cx: &App,
) {
    cx.spawn(async move |cx| {
        let sent = send_pull_request(worktree.as_ref(), to, parts, withdrawn, cx).await;
        pending.answer(sent.into());
    })
    .detach();
}

/// As `send_pull_request_feedback`, of the failures the CI page has read.
pub(super) fn send_ci_failures(
    worktree: Option<WorktreeControlId>,
    to: Option<Uuid>,
    withdrawn: impl Future<Output = ()> + 'static,
    pending: PendingAnswer,
    cx: &App,
) {
    cx.spawn(async move |cx| {
        let sent = send_ci_run(worktree.as_ref(), to, withdrawn, cx).await;
        pending.answer(sent.into());
    })
    .detach();
}

async fn send_pull_request(
    worktree: Option<&WorktreeControlId>,
    to: Option<Uuid>,
    parts: PullRequestPageParts,
    withdrawn: impl Future<Output = ()> + 'static,
    cx: &mut AsyncApp,
) -> Result<ControlReply, ControlRefusal> {
    let page = ServicePage::PullRequest;
    let send = send_from(page, worktree, cx, |workspace, worktree, window, cx| {
        let order = PullRequestSend {
            worktree,
            target: SendTarget::Named(to.map(PaneId::from_uuid)),
            parts,
            takes_keyboard: false,
        };
        workspace.send_pull_request_feedback(order, withdrawn, window, cx)
    });
    send.await
}

async fn send_ci_run(
    worktree: Option<&WorktreeControlId>,
    to: Option<Uuid>,
    withdrawn: impl Future<Output = ()> + 'static,
    cx: &mut AsyncApp,
) -> Result<ControlReply, ControlRefusal> {
    let page = ServicePage::CiRuns;
    let send = send_from(page, worktree, cx, |workspace, worktree, window, cx| {
        let target = SendTarget::Named(to.map(PaneId::from_uuid));
        workspace.send_ci_failures(worktree, target, false, withdrawn, window, cx)
    });
    send.await
}

async fn send_from(
    page: ServicePage,
    worktree: Option<&WorktreeControlId>,
    cx: &mut AsyncApp,
    send: impl FnOnce(
        &mut Workspace,
        WorktreeId,
        &mut Window,
        &mut Context<Workspace>,
    ) -> Task<Result<Sent, NotSent>>,
) -> Result<ControlReply, ControlRefusal> {
    let worktree = cx.update(|cx| named_or_in_view(worktree, cx))?;
    let sending = cx.update(|cx| {
        let handle = workspace_window(cx)?;
        let sending = handle.update(cx, |workspace, window, cx| {
            send(workspace, worktree.clone(), window, cx)
        });
        sending.ok()
    });
    let outcome = sending.ok_or(ControlRefusal::NoWindow {})?.await;
    Ok(send_reply(outcome, page, &worktree))
}

fn send_reply(
    outcome: Result<Sent, NotSent>,
    page: ServicePage,
    worktree: &WorktreeId,
) -> ControlReply {
    let id = control_id::worktree(worktree);
    let refusal = match outcome {
        Ok(sent) => {
            return json_reply(&json!({
                "worktree": id,
                "pane": sent.recipient.pane.to_string(),
                "agent": sent.recipient.agent_name,
                "itemCount": sent.item_count,
            }));
        }
        // The helper hung up, so nobody reads this.
        Err(NotSent::Stopped) => return ControlReply::done(),
        Err(NotSent::AlreadySending) => match page {
            ServicePage::PullRequest => ControlRefusal::HandoffUnderWay { id },
            // That refusal's words name the pull request page, and what is on its
            // way is not to be sent again.
            ServicePage::CiRuns => ControlRefusal::NothingToHandoff { page, id },
        },
        Err(NotSent::ChecksNotRead(reason)) => ControlRefusal::ChecksNotRead { id, reason },
        Err(NotSent::ThreadsNotRead(reason)) => ControlRefusal::ThreadsNotRead { id, reason },
        Err(NotSent::NoPage) => ControlRefusal::NoServicePage { page, id },
        Err(NotSent::NoRecipient) => ControlRefusal::NoRecipient { id },
        Err(NotSent::NothingChecked) => ControlRefusal::NothingToHandoff { page, id },
        Err(NotSent::NotHandedOver(pane, failure)) => hand_over_refusal(failure, pane),
    };
    ControlReply::refused(refusal)
}

/// An unwritten file's alert is the answer, and no window shows it.
pub(super) fn hand_over_refusal(failure: HandoffFailure, pane: PaneId) -> ControlRefusal {
    match failure {
        HandoffFailure::NotPasted => ControlRefusal::PaneNotLive { id: pane.uuid() },
        HandoffFailure::NotWritten(words) => words.into(),
    }
}

#[cfg(test)]
mod tests;
