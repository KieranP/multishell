//! The OSC 7501 records a pane's program keeps about itself: its own and its
//! child records, such as background tasks. See docs/design/agents/program-status.md.

use std::collections::HashMap;
use std::time::Duration;

use multishell_core::integrations::agents::{self, Agent};
use multishell_core::shared::continuous_instant::ContinuousInstant;

use super::StateKinds;
use super::note::Message;
use super::program_status::{BlockedReason, ProgramState, ProgramStatus};
use crate::control::{ROSTER_CAPACITY, ReportedState};

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct ProgramStatusRecords {
    /// From the first report that kept a record until the program's own clear:
    /// a child's clear leaving nothing is not the program leaving.
    is_holding: bool,
    /// States alone, so a program rewording its work changes nothing stored.
    own_state: Option<ProgramState>,
    /// The agent the hold is, decided once: a report naming no `app` mid-hold,
    /// or a hook of an agent the program ran, leaves it.
    agent_id: Option<String>,
    /// The words of the program's own finish, for whichever report lands it.
    finish_message: Option<String>,
    /// Working and asking children only, the two that move the dot.
    child_states: HashMap<String, ProgramState>,
    /// When the work the next finish ends began. Handed in.
    work_started_at: Option<ContinuousInstant>,
    /// Kept past its Working so the poll can end a hold that rests on a
    /// finish or on idle.
    pid: Option<i32>,
}

impl ProgramStatusRecords {
    pub(super) fn is_holding(&self) -> bool {
        self.is_holding
    }

    pub(super) fn pid(&self) -> Option<i32> {
        self.pid
    }

    pub(super) fn finish_message(&self) -> Option<&str> {
        self.finish_message.as_deref()
    }

    /// A child the program clears while its own record rests has ended:
    /// Claude's Ctrl+C at its prompt stops background work with no hook.
    pub(super) fn is_at_rest(&self) -> bool {
        matches!(
            self.own_state,
            Some(ProgramState::Done | ProgramState::Idle | ProgramState::Failed)
        )
    }

    pub(super) fn agent(&self) -> Option<&'static Agent> {
        self.agent_id.as_deref().and_then(agents::agent)
    }

    fn has_child(&self, state: ProgramState) -> bool {
        self.child_states.values().any(|child| *child == state)
    }

    /// A child asking or working outranks the program's own finish, as a
    /// worker out holds a Stop's Done.
    pub(super) fn shown_state(&self) -> ReportedState {
        if self.own_state == Some(ProgramState::Blocked) || self.has_child(ProgramState::Blocked) {
            return ReportedState::Attention;
        }
        if self.own_state == Some(ProgramState::Working) || self.has_child(ProgramState::Working) {
            return ReportedState::Running;
        }
        match self.own_state {
            Some(ProgramState::Done) => ReportedState::Done,
            Some(ProgramState::Failed) => ReportedState::Error,
            Some(
                ProgramState::Idle
                | ProgramState::Working
                | ProgramState::Blocked
                | ProgramState::Clear,
            ) => ReportedState::Idle,
            // Known only by its children, it is at work for as long as it holds.
            None if self.is_holding => ReportedState::Running,
            None => ReportedState::Idle,
        }
    }

    /// A finish's words are the program's own, whichever record let it land;
    /// otherwise only a report of the state shown speaks.
    pub(super) fn shown_message(&self, status: &ProgramStatus, is_agent: bool) -> Option<Message> {
        match self.shown_state() {
            ReportedState::Done | ReportedState::Error => {
                self.finish_message.clone().map(Message::Words)
            }
            ReportedState::Attention if status.state == ProgramState::Blocked => {
                words(status, is_agent)
            }
            ReportedState::Running if status.state == ProgramState::Working => {
                status.message.clone().map(Message::Words)
            }
            ReportedState::Attention | ReportedState::Running | ReportedState::Idle => None,
        }
    }

    /// How long a finish took, from the start of the work it ends.
    pub(super) fn duration(&self, now: ContinuousInstant) -> Option<Duration> {
        self.work_started_at
            .map(|started| now.saturating_duration_since(started))
    }

    /// The agent a hook names for a hold whose program's `app` named none,
    /// and its process where the program's reports gave none.
    pub(super) fn adopt_agent(&mut self, agent_id: &str, pid: Option<i32>) {
        if self
            .agent_id
            .as_deref()
            .is_some_and(|known| known != agent_id)
        {
            return;
        }
        self.agent_id = Some(agent_id.to_owned());
        if self.pid.is_none() {
            self.pid = pid;
        }
    }

    /// The work began before the program first reported, as the shell's own
    /// report of the command said.
    pub(super) fn backdate_work(&mut self, start: ContinuousInstant) {
        self.work_started_at = Some(start);
    }

    /// A report replaces its record whole, and a child's clear takes the record and every one under
    /// it. The program's own clear ends the hold, its caller's.
    pub(super) fn record(
        &mut self,
        status: &ProgramStatus,
        pid: Option<i32>,
        now: ContinuousInstant,
    ) {
        let before = self.shown_state();
        if let Some(id) = &status.record_id {
            self.record_child(status.state, id);
        } else {
            self.own_state = Some(status.state);
            if let Some(named) = status
                .app
                .as_deref()
                .and_then(agents::agent_reporting_status_as)
            {
                self.agent_id = Some(named.id.to_owned());
            }
            self.finish_message = matches!(status.state, ProgramState::Done | ProgramState::Failed)
                .then(|| status.message.clone())
                .flatten();
        }
        if self.own_state.is_none() && self.child_states.is_empty() && !self.is_holding {
            return;
        }
        self.is_holding = true;
        // The hold's own process: a later report can land while a child of it
        // is in front, whose exit is not the program's.
        if self.pid.is_none() {
            self.pid = pid;
        }
        // Work starting, or a finish with no work before it, which took no time.
        let after = self.shown_state();
        if !before.is_underway() && after != before {
            self.work_started_at = Some(now);
        }
    }

    fn record_child(&mut self, state: ProgramState, id: &str) {
        match state {
            ProgramState::Clear => {
                let beneath = format!("{id}/");
                self.child_states
                    .retain(|key, _| key != id && !key.starts_with(&beneath));
            }
            ProgramState::Working | ProgramState::Blocked => {
                if self.child_states.contains_key(id) || self.child_states.len() < ROSTER_CAPACITY {
                    self.child_states.insert(id.to_owned(), state);
                }
            }
            ProgramState::Idle | ProgramState::Done | ProgramState::Failed => {
                self.child_states.remove(id);
            }
        }
    }
}

/// A question the program left unworded is worded from the app's catalogue,
/// as a hook's is, but only for an agent: a command asks in its own words.
fn words(status: &ProgramStatus, is_agent: bool) -> Option<Message> {
    if status.message.is_none()
        && status.blocked_reason == Some(BlockedReason::Question)
        && is_agent
    {
        return Some(Message::AgentQuestion);
    }
    status.message.clone().map(Message::Words)
}
