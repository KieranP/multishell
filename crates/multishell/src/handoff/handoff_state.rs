//! What the pages' feet share and keep between draws: each worktree's pick, its
//! panes by when they were focused, and why a page's last Send sent nothing.

use std::collections::HashMap;
use std::path::Path;

use gpui::{App, Global};
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::id::SessionId;

use super::HandoffFailure;
use super::recipients::{HandoffRecipient, ListedRecipient, recipient_shown};
use crate::files_panel::PanelPage;
use crate::words::t;
use crate::workspace_state::saved_workspace;

/// The picker needs only the newest agent among them.
const FOCUS_HISTORY_LENGTH: usize = 16;

#[derive(Default)]
pub(crate) struct HandoffState {
    picks: HashMap<WorktreeId, SessionId>,
    /// Newest first.
    focused_panes: HashMap<WorktreeId, Vec<SessionId>>,
    misses: HashMap<WorktreeId, HashMap<PanelPage, String>>,
}

impl Global for HandoffState {}

pub(crate) fn note_pane_focused(pane: SessionId, cx: &mut App) {
    let session = saved_workspace(cx).and_then(|it| it.session(pane));
    let Some(worktree) = session.map(|it| it.worktree_id.clone()) else {
        return;
    };
    let focused = focused_panes(&worktree, cx);
    if focused.first() == Some(&pane) {
        return;
    }
    let older = focused.iter().copied().filter(|it| *it != pane);
    let history = std::iter::once(pane).chain(older);
    let history = history.take(FOCUS_HISTORY_LENGTH).collect();
    let state = cx.default_global::<HandoffState>();
    state.focused_panes.insert(worktree, history);
}

fn focused_panes<'a>(worktree: &WorktreeId, cx: &'a App) -> &'a [SessionId] {
    cx.try_global::<HandoffState>()
        .and_then(|state| state.focused_panes.get(worktree))
        .map_or(&[], Vec::as_slice)
}

/// Which of the worktree's recipients its pickers show.
pub(crate) fn picked_recipient<'a>(
    recipients: &'a [ListedRecipient],
    worktree: &WorktreeId,
    cx: &App,
) -> Option<&'a ListedRecipient> {
    let state = cx.try_global::<HandoffState>();
    let pick = state.and_then(|state| state.picks.get(worktree).copied());
    recipient_shown(recipients, pick, focused_panes(worktree, cx))
}

pub(super) fn pick_recipient(worktree: &WorktreeId, pane: SessionId, cx: &mut App) {
    let state = cx.default_global::<HandoffState>();
    state.picks.insert(worktree.clone(), pane);
    state.misses.remove(worktree);
}

pub(crate) fn miss_on<'a>(page: PanelPage, worktree: &WorktreeId, cx: &'a App) -> Option<&'a str> {
    let misses = cx.try_global::<HandoffState>()?.misses.get(worktree)?;
    misses.get(&page).map(String::as_str)
}

/// Said over the page's foot until the next pick or Send. A file that could
/// not be written is an alert's to say.
pub(crate) fn note_miss(
    failure: &HandoffFailure,
    recipient: &HandoffRecipient,
    page: PanelPage,
    cx: &mut App,
) {
    let Some(workspace) = saved_workspace(cx) else {
        return;
    };
    if matches!(failure, HandoffFailure::NotWritten(_)) {
        return;
    }
    if workspace.session(recipient.pane).is_none() {
        return note_pane_gone(page, &recipient.worktree, cx);
    }
    let miss = t!("handoff-not-pasted", agent = recipient.agent_name.as_str());
    say_over_foot(page, &recipient.worktree, miss, cx);
}

/// The pane a Send was to go to has closed.
pub(crate) fn note_pane_gone(page: PanelPage, worktree: &WorktreeId, cx: &mut App) {
    say_over_foot(page, worktree, t!("handoff-pane-gone"), cx);
}

/// Nothing for a worktree removed meanwhile: one made again at its path would
/// show the miss of the other.
fn say_over_foot(page: PanelPage, worktree: &WorktreeId, miss: String, cx: &mut App) {
    if saved_workspace(cx).is_none_or(|it| it.worktree(worktree).is_none()) {
        return;
    }
    let state = cx.default_global::<HandoffState>();
    let misses = state.misses.entry(worktree.clone()).or_default();
    misses.insert(page, miss);
}

pub(crate) fn forget_miss(page: PanelPage, worktree: &WorktreeId, cx: &mut App) {
    if miss_on(page, worktree, cx).is_some() {
        let state = cx.global_mut::<HandoffState>();
        if let Some(misses) = state.misses.get_mut(worktree) {
            misses.remove(&page);
        }
    }
}

/// Keeps only what worktrees still listed were picked, focused and refused.
pub(crate) fn forget_handoffs_but(is_listed: impl Fn(&Path) -> bool, cx: &mut App) {
    let Some(state) = cx.try_global::<HandoffState>() else {
        return;
    };
    let picks = state.picks.keys();
    let kept = picks.chain(state.focused_panes.keys());
    // Taking the global to write redraws every foot.
    if kept.chain(state.misses.keys()).all(|it| is_listed(it)) {
        return;
    }
    let state = cx.global_mut::<HandoffState>();
    state.picks.retain(|it, _| is_listed(it));
    state.focused_panes.retain(|it, _| is_listed(it));
    state.misses.retain(|it, _| is_listed(it));
}
