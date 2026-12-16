//! A worktree's Send under way, claimed before its first read so a second one
//! cannot carry the same items. See Docs/design/services/send-feedback.md.

use std::cell::Cell;
use std::rc::Rc;

use gpui::App;
use multishell_core::model::worktree::WorktreeId;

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

/// Taking the global to write tells every foot that observes it.
fn redraw_feet(cx: &mut App) {
    cx.default_global::<HandoffState>();
}
