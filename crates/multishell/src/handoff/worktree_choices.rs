//! Each worktree's choices and what its pages' last Sends did, kept while the app
//! runs. See docs/design/services/send-feedback.md.

use gpui::App;
use multishell_core::model::worktree::WorktreeId;

use super::choices::{ItemChoices, ItemKey, SendableItem};
use super::handoff_state::{handoffs_of, handoffs_of_mut};
use super::send_foot::SendOffer;
use crate::files_panel::PanelPage;
use crate::words::t;
use crate::workspace_state::is_worktree_listed;

pub(crate) fn choices_of(worktree: &WorktreeId, cx: &App) -> ItemChoices {
    handoffs_of(worktree, cx)
        .map(|it| it.choices.clone())
        .unwrap_or_default()
}

/// Nothing for a worktree no longer listed: one made again at its path would
/// start with the other's.
pub(crate) fn change_choices(
    worktree: &WorktreeId,
    cx: &mut App,
    change: impl FnOnce(&mut ItemChoices),
) {
    let mut choices = choices_of(worktree, cx);
    let before = choices.clone();
    change(&mut choices);
    if choices == before || !is_worktree_listed(worktree, cx) {
        return;
    }
    handoffs_of_mut(worktree, cx).choices = choices;
}

/// Only once the agent's pane took the paste.
pub(super) fn mark_items_sent(
    page: PanelPage,
    worktree: &WorktreeId,
    items: &[SendableItem],
    agent_name: &str,
    cx: &mut App,
) {
    if !is_worktree_listed(worktree, cx) {
        return;
    }
    change_choices(worktree, cx, |it| it.mark_sent(items, agent_name));
    let receipt = t!(
        "handoff-sent-summary",
        items = count_text(items),
        agent = agent_name
    );
    handoffs_of_mut(worktree, cx).receipts.insert(page, receipt);
}

/// `2 jobs`, or `2 failures` where one of them is a run's output.
fn count_text(items: &[SendableItem]) -> String {
    let count = items.len();
    if items
        .iter()
        .all(|it| matches!(it.key, ItemKey::CiJob { .. }))
    {
        return t!("handoff-job-count", count = count);
    }
    let is_of_run = |it: &SendableItem| matches!(it.key, ItemKey::CiRunOutput { .. });
    match items.iter().any(is_of_run) {
        true => t!("handoff-failure-count", count = count),
        false => t!("handoff-item-count", count = count),
    }
}

/// What the foot of a page listing `items` offers. A receipt speaks of items
/// still listed, so a push or a newer run ends it.
pub(crate) fn items_offer(
    page: PanelPage,
    worktree: &WorktreeId,
    items: &[SendableItem],
    cx: &App,
) -> SendOffer {
    if items.is_empty() {
        return SendOffer::Nothing;
    }
    let choices = choices_of(worktree, cx);
    let to_send = to_send_text(&choices, items);
    let receipt = handoffs_of(worktree, cx)
        .and_then(|it| it.receipts.get(&page))
        .filter(|_| to_send.is_none() && choices.has_sent_any(items));
    match receipt {
        Some(receipt) => SendOffer::Sent(receipt.clone()),
        None => SendOffer::ToSend(to_send),
    }
}

/// `2 to send`, `None` with none checked.
pub(crate) fn to_send_text(choices: &ItemChoices, items: &[SendableItem]) -> Option<String> {
    match choices.checked_count(items) {
        0 => None,
        count => Some(t!("handoff-to-send-count", count = count)),
    }
}
