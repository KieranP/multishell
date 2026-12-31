//! What keeps two Sends from carrying one item twice: a page's claim before its first read, then a
//! hold on the items. See docs/design/services/send-feedback.md.

use std::cell::Cell;
use std::rc::Rc;

use gpui::App;
use multishell_core::model::worktree::WorktreeId;

use super::choices::{ItemKey, SendableItem};
use super::handoff_state::{HandoffState, forget_miss, handoffs_of, handoffs_of_mut};
use crate::files_panel::PanelPage;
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

/// Lets go of the page when dropped, as by a Send that was stopped.
pub(crate) struct SendClaim(Rc<Cell<SendPhase>>);

/// `None` while an earlier Send of the worktree's page is under way. What the
/// page's last one missed is no longer said.
pub(crate) fn claim_send(
    page: PanelPage,
    worktree: &WorktreeId,
    cx: &mut App,
) -> Option<SendClaim> {
    forget_miss(page, worktree, cx);
    if send_phase(page, worktree, cx).is_some() {
        return None;
    }
    let phase = Rc::new(Cell::new(SendPhase::Preparing));
    let sends = &mut handoffs_of_mut(worktree, cx).sends;
    sends.insert(page, Rc::downgrade(&phase));
    Some(SendClaim(phase))
}

pub(crate) fn send_phase(page: PanelPage, worktree: &WorktreeId, cx: &App) -> Option<SendPhase> {
    let sends = &handoffs_of(worktree, cx)?.sends;
    Some(sends.get(&page)?.upgrade()?.get())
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
pub(crate) struct ItemHold(#[expect(dead_code, reason = "counted, never read")] Rc<Vec<ItemKey>>);

pub(crate) fn hold_items<'a>(
    worktree: &WorktreeId,
    items: impl IntoIterator<Item = &'a SendableItem>,
    cx: &mut App,
) -> ItemHold {
    let keys: Vec<ItemKey> = items.into_iter().map(|it| it.key.clone()).collect();
    let keys = Rc::new(keys);
    let holds = &mut handoffs_of_mut(worktree, cx).held;
    holds.retain(|it| it.strong_count() > 0);
    holds.push(Rc::downgrade(&keys));
    ItemHold(keys)
}

pub(crate) fn is_held(worktree: &WorktreeId, item: &SendableItem, cx: &App) -> bool {
    let holds = handoffs_of(worktree, cx).map(|it| &it.held);
    let mut held = holds.into_iter().flatten().filter_map(|it| it.upgrade());
    held.any(|keys| keys.contains(&item.key))
}

/// Taking the global to write tells every foot that observes it.
fn redraw_feet(cx: &mut App) {
    cx.default_global::<HandoffState>();
}
