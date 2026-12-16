//! What keeps two Sends of a worktree's items from carrying one item twice: a claim
//! before the first read, and a hold on the items from the last look at them to
//! their marks. See Docs/design/services/send-feedback.md.

use std::cell::Cell;
use std::rc::Rc;

use gpui::App;
use multishell_core::model::worktree::WorktreeId;

use super::choices::{ItemKey, SendableItem};
use super::handoff_state::HandoffState;
use crate::words::t;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SendPhase {
    Preparing,
    ReadingLogs(usize),
}

impl SendPhase {
    pub(crate) fn words(self) -> String {
        match self {
            SendPhase::Preparing => t!("handoff-preparing"),
            SendPhase::ReadingLogs(count) => t!("handoff-reading-logs", count = count),
        }
    }
}

/// Lets go of the worktree when dropped, as by a Send that was stopped.
pub(crate) struct SendClaim(Rc<Cell<SendPhase>>);

/// `None` while an earlier Send of the worktree's is under way.
pub(crate) fn claim_send(worktree: &WorktreeId, cx: &mut App) -> Option<SendClaim> {
    if send_phase(worktree, cx).is_some() {
        return None;
    }
    let phase = Rc::new(Cell::new(SendPhase::Preparing));
    let state = cx.default_global::<HandoffState>();
    state.sends.insert(worktree.clone(), Rc::downgrade(&phase));
    Some(SendClaim(phase))
}

pub(crate) fn send_phase(worktree: &WorktreeId, cx: &App) -> Option<SendPhase> {
    let state = cx.try_global::<HandoffState>()?;
    Some(state.sends.get(worktree)?.upgrade()?.get())
}

impl SendClaim {
    pub(crate) fn enter(&self, phase: SendPhase, cx: &mut App) {
        self.0.set(phase);
        redraw_feet(cx);
    }

    pub(crate) fn end(self, cx: &mut App) {
        drop(self);
        redraw_feet(cx);
    }
}

/// Lets go of the items when dropped, as by a Send that was stopped.
pub(crate) struct ItemHold(#[expect(dead_code)] Rc<Vec<ItemKey>>);

pub(crate) fn hold_items<'a>(
    worktree: &WorktreeId,
    items: impl IntoIterator<Item = &'a SendableItem>,
    cx: &mut App,
) -> ItemHold {
    let keys: Vec<ItemKey> = items.into_iter().map(|it| it.key.clone()).collect();
    let keys = Rc::new(keys);
    let state = cx.default_global::<HandoffState>();
    let holds = state.held.entry(worktree.clone()).or_default();
    holds.retain(|it| it.strong_count() > 0);
    holds.push(Rc::downgrade(&keys));
    ItemHold(keys)
}

pub(crate) fn is_held(worktree: &WorktreeId, item: &SendableItem, cx: &App) -> bool {
    let state = cx.try_global::<HandoffState>();
    let holds = state.and_then(|it| it.held.get(worktree));
    let mut held = holds.into_iter().flatten().filter_map(|it| it.upgrade());
    held.any(|keys| keys.contains(&item.key))
}

/// Taking the global to write tells every foot that observes it.
fn redraw_feet(cx: &mut App) {
    cx.default_global::<HandoffState>();
}
