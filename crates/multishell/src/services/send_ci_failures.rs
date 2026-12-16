//! The CI page's Send: the newest run's checked failures in one note for the
//! agent, from what the page read. See Docs/design/services/send-feedback.md.

#[cfg(test)]
mod tests;

use gpui::{App, Context, Task, Window};
use multishell_core::model::worktree::WorktreeId;

use super::ci_failures::NewestRun;
use super::ci_note::ci_handoff;
use super::of_worktree;
use crate::files_panel::PanelPage;
use crate::handoff::choices::SendableItem;
use crate::handoff::recipients::HandoffRecipient;
use crate::handoff::send_claim::claim_send;
use crate::handoff::send_items::send_items;
use crate::handoff::worktree_choices::choices_of;
use crate::handoff::{Handoff, HandoffFailure, alert_if_not_written};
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
        let sending = self.send_ci_failures(recipient, true, window, cx);
        alert_if_not_written(async move { sending.await.err() }, cx);
    }

    /// Answers how many items went: 0 with none checked, or while an earlier
    /// Send of the page is under way.
    fn send_ci_failures(
        &mut self,
        recipient: HandoffRecipient,
        takes_keyboard: bool,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Task<Result<usize, HandoffFailure>> {
        let Some(claim) = claim_send(PAGE, &recipient.worktree, cx) else {
            return Task::ready(Ok(0));
        };
        let Some((handoff, items)) = checked_failures(&recipient.worktree, cx) else {
            claim.end(cx);
            return Task::ready(Ok(0));
        };
        cx.spawn_in(window, async move |workspace, cx| {
            let sent = send_items(
                PAGE,
                handoff,
                &items,
                &recipient,
                takes_keyboard,
                &workspace,
                cx,
            )
            .await;
            let _app_gone = cx.update(|_, cx| claim.end(cx));
            sent
        })
    }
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
