//! The CI page's Send: the newest run's checked failures in one note for the
//! agent, from what the page read. See docs/design/services/send-feedback.md.

#[cfg(test)]
pub(crate) mod tests;

use gpui::{App, Context, Task, Window};
use multishell_core::model::worktree::WorktreeId;

use super::ci_failures::NewestRun;
use super::ci_note::ci_handoff;
use super::ci_page::{CiPage, ci_page};
use super::of_worktree;
use crate::files_panel::PanelPage;
use crate::handoff::choices::SendableItem;
use crate::handoff::recipients::HandoffRecipient;
use crate::handoff::send_claim::claim_send;
use crate::handoff::send_items::send_items;
use crate::handoff::send_outcome::{NotSent, SendTarget, Sent, unless_stopped};
use crate::handoff::worktree_choices::choices_of;
use crate::handoff::{Handoff, alert_if_not_written};
use crate::workspace::Workspace;
use crate::workspace_state::saved_workspace;
use crate::worktrees::display_name;

const PAGE: PanelPage = PanelPage::CiRuns;

impl Workspace {
    pub(crate) fn send_ci_failures_from_page(
        &mut self,
        recipient: HandoffRecipient,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let worktree = recipient.worktree.clone();
        let target = SendTarget::Drawn(recipient);
        let never = std::future::pending();
        let sending = self.send_ci_failures(worktree, target, true, never, window, cx);
        let failure = async move { sending.await.err()?.hand_over_failure() };
        alert_if_not_written(failure, cx);
    }

    /// Reads nothing, so what the page has not read is not sent. `stopped_by`
    /// ending first pastes nothing.
    pub(crate) fn send_ci_failures(
        &mut self,
        worktree: WorktreeId,
        target: SendTarget,
        takes_keyboard: bool,
        stopped_by: impl Future<Output = ()> + 'static,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Task<Result<Sent, NotSent>> {
        if !shows_a_run(&worktree, cx) {
            return Task::ready(Err(NotSent::NoPage));
        }
        let Some(claim) = claim_send(PAGE, &worktree, cx) else {
            return Task::ready(Err(NotSent::AlreadySending));
        };
        let checked = checked_failures(&worktree, cx).ok_or(NotSent::NothingChecked);
        let outgoing = checked.and_then(|checked| {
            let recipient = self.recipient_of(&target, PAGE, &worktree, cx)?;
            Ok((checked, recipient))
        });
        let ((handoff, items), recipient) = match outgoing {
            Ok(outgoing) => outgoing,
            Err(not_sent) => {
                claim.end(cx);
                return Task::ready(Err(not_sent));
            }
        };
        cx.spawn_in(window, async move |workspace, cx| {
            let sending = send_items(
                PAGE,
                handoff,
                &items,
                recipient,
                takes_keyboard,
                &workspace,
                cx,
            );
            let sent = unless_stopped(sending, stopped_by).await;
            let _app_gone = cx.update(|_, cx| claim.end(cx));
            sent
        })
    }
}

fn shows_a_run(worktree: &WorktreeId, cx: &App) -> bool {
    let shown_in = saved_workspace(cx).and_then(|it| it.worktree(worktree));
    shown_in.is_some_and(|it| matches!(ci_page(it, cx), CiPage::Run(_)))
}

fn checked_failures(worktree: &WorktreeId, cx: &App) -> Option<(Handoff, Vec<SendableItem>)> {
    let workspace = saved_workspace(cx)?;
    let shown_in = workspace.worktree(worktree)?;
    let newest = NewestRun::shown_in(shown_in, cx)?;
    let choices = choices_of(worktree, cx);
    let mut failures = newest.failures();
    failures.retain(|it| choices.is_checked(&it.item));
    if failures.is_empty() {
        return None;
    }
    let local_tip = of_worktree(shown_in, cx).and_then(|it| it.local_tip.as_deref());
    let name = display_name(workspace, shown_in);
    let places = failures.iter().map(|it| it.place);
    let handoff = ci_handoff(&newest, places, local_tip, &name);
    Some((handoff, failures.into_iter().map(|it| it.item).collect()))
}
