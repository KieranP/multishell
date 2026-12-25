//! What the pages' feet share and keep between draws: each worktree's pick, its
//! panes by when they were focused, and what became of each page's items.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Weak;

use gpui::{App, Global};
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::id::PaneId;

use super::HandoffFailure;
use super::choices::{ItemChoices, ItemKey};
use super::recipients::{HandoffRecipient, ListedRecipient, recipient_shown};
use super::send_claim::SendPhase;
use crate::files_panel::PanelPage;
use crate::words::t;
use crate::workspace_state::{is_worktree_listed, saved_workspace};

/// The picker needs only the newest agent among them.
const FOCUS_HISTORY_LENGTH: usize = 16;

#[derive(Default)]
pub(crate) struct HandoffState {
    by_worktree: HashMap<WorktreeId, WorktreeHandoffs>,
}

impl Global for HandoffState {}

#[derive(Default)]
pub(super) struct WorktreeHandoffs {
    picked_pane: Option<PaneId>,
    /// Newest first.
    focused_panes: Vec<PaneId>,
    misses: HashMap<PanelPage, String>,
    pub(super) choices: ItemChoices,
    /// What each page's last Send did.
    pub(super) receipts: HashMap<PanelPage, String>,
    /// Each alive while that page's Send is under way.
    pub(super) sends: HashMap<PanelPage, Weak<Cell<SendPhase>>>,
    /// Alive while the items are written and pasted.
    pub(super) held: Vec<Weak<Vec<ItemKey>>>,
}

pub(super) fn handoffs_of<'a>(worktree: &WorktreeId, cx: &'a App) -> Option<&'a WorktreeHandoffs> {
    cx.try_global::<HandoffState>()?.by_worktree.get(worktree)
}

/// Redraws every foot, as taking the global to write does.
pub(super) fn handoffs_of_mut<'a>(
    worktree: &WorktreeId,
    cx: &'a mut App,
) -> &'a mut WorktreeHandoffs {
    let state = cx.default_global::<HandoffState>();
    state.by_worktree.entry(worktree.clone()).or_default()
}

pub(crate) fn note_pane_focused(pane: PaneId, cx: &mut App) {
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
    handoffs_of_mut(&worktree, cx).focused_panes = history;
}

fn focused_panes<'a>(worktree: &WorktreeId, cx: &'a App) -> &'a [PaneId] {
    handoffs_of(worktree, cx).map_or(&[], |it| &it.focused_panes)
}

/// Which of the worktree's recipients its pickers show.
pub(super) fn picked_recipient<'a>(
    recipients: &'a [ListedRecipient],
    worktree: &WorktreeId,
    cx: &App,
) -> Option<&'a ListedRecipient> {
    let pick = handoffs_of(worktree, cx).and_then(|it| it.picked_pane);
    recipient_shown(recipients, pick, focused_panes(worktree, cx))
}

pub(super) fn pick_recipient(worktree: &WorktreeId, pane: PaneId, cx: &mut App) {
    let handoffs = handoffs_of_mut(worktree, cx);
    handoffs.picked_pane = Some(pane);
    handoffs.misses.clear();
}

pub(crate) fn miss_on<'a>(page: PanelPage, worktree: &WorktreeId, cx: &'a App) -> Option<&'a str> {
    let misses = &handoffs_of(worktree, cx)?.misses;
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
    let miss = super::not_pasted_words(&recipient.agent_name);
    say_over_foot(page, &recipient.worktree, miss, cx);
}

/// The agent left, or its pane closed, while the logs to send it were read.
pub(crate) fn note_gone_while_reading(page: PanelPage, recipient: &HandoffRecipient, cx: &mut App) {
    let agent = recipient.agent_name.as_str();
    let miss = t!("handoff-gone-while-reading", agent = agent);
    say_over_foot(page, &recipient.worktree, miss, cx);
}

/// The pane a Send was to go to has closed.
pub(super) fn note_pane_gone(page: PanelPage, worktree: &WorktreeId, cx: &mut App) {
    say_over_foot(page, worktree, t!("handoff-pane-gone"), cx);
}

/// Nothing for a worktree removed meanwhile: one made again at its path would
/// show the miss of the other.
pub(crate) fn say_over_foot(page: PanelPage, worktree: &WorktreeId, miss: String, cx: &mut App) {
    if !is_worktree_listed(worktree, cx) {
        return;
    }
    handoffs_of_mut(worktree, cx).misses.insert(page, miss);
}

pub(crate) fn forget_miss(page: PanelPage, worktree: &WorktreeId, cx: &mut App) {
    if miss_on(page, worktree, cx).is_some() {
        handoffs_of_mut(worktree, cx).misses.remove(&page);
    }
}

/// Keeps only what is of worktrees still listed.
pub(crate) fn forget_handoffs_but(is_listed: impl Fn(&WorktreeId) -> bool, cx: &mut App) {
    let Some(state) = cx.try_global::<HandoffState>() else {
        return;
    };
    // Taking the global to write redraws every foot.
    if state.by_worktree.keys().all(&is_listed) {
        return;
    }
    let state = cx.global_mut::<HandoffState>();
    state.by_worktree.retain(|it, _| is_listed(it));
}
