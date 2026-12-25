//! One pane's or worktree's dot, worked out from what is reported of it, the
//! time handed in. See docs/design/agents/.

mod clearing;
mod engine_signals;
mod entry;
mod note;
mod program_records;
mod program_rules;
mod program_status;
mod report_rules;
mod reported_agent;
mod roster;
mod roster_rules;
mod worker;

#[cfg(test)]
pub(super) mod tests;

use std::time::Duration;

use multishell_core::integrations::agents::Agent;
use multishell_core::shared::continuous_instant::ContinuousInstant;

use crate::control::{ReportedState, WorkerPhase, WorkerReport};
use crate::protocol::{SessionState, WorkerSummary};
use entry::Entry;
pub(super) use note::{Message, Note};
pub(super) use program_status::{BlockedReason, ProgramState, ProgramStatus};
pub(super) use reported_agent::ReportedAgent;

/// How long a failed worker stays listed: Claude Code 2.1.292's own linger.
pub(super) const FAILED_WORKER_LINGERING: Duration = Duration::from_secs(30);

/// One key's state. The report's state doubles as what an entry stores, but
/// an entry never stores `Idle`.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct AgentState {
    entry: Entry,
    /// The id of the pane's own conversation, from an agent that runs a
    /// worker as one of its own. Apart from `entry`, which goes on a clear.
    own_conversation: Option<String>,
    /// A pane's, not a worktree's: only a pane's hooks name its agent.
    is_session: bool,
}

/// What a key looked like before a change, for `stamp_changes`.
struct StampBasis {
    state: Option<ReportedState>,
    since: Option<ContinuousInstant>,
}

impl AgentState {
    pub(super) fn of_session() -> AgentState {
        AgentState {
            entry: Entry::default(),
            own_conversation: None,
            is_session: true,
        }
    }

    pub(super) fn of_worktree() -> AgentState {
        AgentState {
            is_session: false,
            ..AgentState::of_session()
        }
    }

    /// Makes `change` and stamps what it moved: the one place a clock reaches
    /// the state.
    pub(super) fn mutate<R>(
        &mut self,
        now: ContinuousInstant,
        change: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let basis = StampBasis {
            state: self.entry.state,
            since: self.entry.since,
        };
        let result = change(self);
        self.stamp_changes(&basis, now);
        result
    }

    /// An entry with nothing left in it starts afresh, so a cleared one
    /// equals a new one.
    fn update(&mut self, change: impl FnOnce(&mut Entry)) {
        change(&mut self.entry);
        if self.entry.is_empty() {
            self.entry = Entry::default();
        }
    }

    /// A state put back keeps its own stamp; a key the change emptied stays out.
    fn stamp_changes(&mut self, basis: &StampBasis, now: ContinuousInstant) {
        let entry = &self.entry;
        if !entry.is_empty()
            && entry.state != basis.state
            && (entry.since.is_none() || entry.since == basis.since)
        {
            self.update(|stored| {
                stored.since = Some(now);
                if stored.state.is_none() {
                    stored.note = None;
                }
            });
        }
        if self.entry.roster.has_unstamped_times() {
            self.update(|stored| stored.roster.stamp_times(now));
        }
    }

    pub(super) fn shown_state(&self) -> Option<SessionState> {
        self.entry.state.and_then(shown)
    }

    pub(super) fn since(&self) -> Option<ContinuousInstant> {
        self.entry.since
    }

    /// The last report's words, while the state they came with stands.
    pub(super) fn standing_note(&self) -> Option<&Note> {
        self.entry
            .note
            .as_ref()
            .filter(|note| Some(note.state) == self.entry.state)
    }

    /// The workers out, oldest first, aged at `now`.
    pub(super) fn worker_summaries(&self, now: ContinuousInstant) -> Vec<WorkerSummary> {
        self.entry
            .roster
            .workers
            .iter()
            .map(|worker| worker.summary(now))
            .collect()
    }

    /// The agents' own pids, their background shells' and the program's
    /// holding the dot.
    pub(super) fn tracked_pids(&self) -> Vec<i32> {
        let mut pids: Vec<i32> = [self.entry.pid, self.entry.program_records.pid()]
            .into_iter()
            .chain(self.entry.roster.workers.iter().map(|worker| worker.pid))
            .flatten()
            .collect();
        pids.sort_unstable();
        pids.dedup();
        pids
    }

    /// The ends a background shell's exit stands for.
    fn endings_of_shell(&self, pid: i32) -> Vec<WorkerReport> {
        self.entry
            .roster
            .workers
            .iter()
            .filter(|worker| worker.pid == Some(pid))
            .map(|worker| WorkerReport::new(&worker.id, WorkerPhase::Ended))
            .collect()
    }

    /// Whether an agent reported Working here. The shell's own Working is its
    /// command's, an agent's only where `command_is_agent`: one typed with no hooks.
    pub(super) fn is_agent_working(&self, command_is_agent: bool) -> bool {
        if self.entry.state != Some(ReportedState::Running) {
            return false;
        }
        if self.is_held_by_program() {
            return self.program_agent().is_some() || command_is_agent;
        }
        !self.entry.working_is_shell_command || command_is_agent
    }

    /// Whether a hook comes from another agent than the hold's, one the program
    /// ran from its own tool shell. A pid cannot say: a wrapper's is not the agent's.
    pub(super) fn is_nested_agent(&self, agent_id: Option<&str>) -> bool {
        match (self.program_agent(), agent_id) {
            (Some(agent), Some(agent_id)) => agent.id != agent_id,
            _ => false,
        }
    }

    pub(super) fn is_held_by_program(&self) -> bool {
        self.entry.program_records.is_holding()
    }

    pub(super) fn program_agent(&self) -> Option<&'static Agent> {
        self.entry.program_agent()
    }

    /// The agent of the hold `pid` stood for, so its going takes it off the prompt.
    pub(super) fn program_agent_held_by(&self, pid: i32) -> Option<&'static str> {
        if !self.is_session || self.entry.program_records.pid() != Some(pid) {
            return None;
        }
        self.program_agent().map(|agent| agent.id)
    }

    pub(super) fn own_conversation(&self) -> Option<&str> {
        self.own_conversation.as_deref()
    }

    /// When the longest-failed worker is due to go, `None` with none.
    pub(super) fn next_failed_worker_sweep(
        &self,
        lingering: Duration,
    ) -> Option<ContinuousInstant> {
        self.entry
            .roster
            .earliest_failure()
            .map(|failed| failed + lingering)
    }

    pub(super) fn remove_failed_workers(&mut self, failed_before: ContinuousInstant) {
        if self
            .entry
            .roster
            .earliest_failure()
            .is_some_and(|failed| failed < failed_before)
        {
            self.update(|stored| {
                let gone = stored.roster.remove_failed(failed_before);
                stored.forget_prompts(&gone);
            });
        }
    }

    /// A finished state lands unless the user is looking and looking clears
    /// it; the process it was about is dropped either way.
    fn land_finished(&mut self, state: ReportedState, is_seen: bool) {
        self.update(|stored| {
            stored.state = (!(is_seen && state.clears_when_seen())).then_some(state);
            stored.pid = None;
        });
    }

    /// Working or Waiting is about a process: a report naming none leaves the
    /// one an earlier report named.
    fn land_underway(&mut self, state: ReportedState, pid: Option<i32>) {
        self.update(|stored| {
            stored.state = Some(state);
            if pid.is_some() {
                stored.pid = pid;
            }
        });
    }

    /// Only where a state survived: a Done about a pane the user is looking
    /// at leaves nothing to say something about.
    fn note_if_standing(&mut self, note: Note) {
        if self.entry.state.is_some() {
            self.update(|stored| stored.note = Some(note));
        }
    }
}

/// What the rules ask of a report's state.
trait StateKinds: Copy {
    fn is_underway(self) -> bool;
    fn is_finished(self) -> bool;
    fn clears_when_seen(self) -> bool;
    /// Whether this finish says nothing past the one a program announced as
    /// its hold ended: any Done, or a Failed after a Failed.
    fn repeats_finish(self, announced: Self) -> bool;
}

impl StateKinds for ReportedState {
    fn is_underway(self) -> bool {
        matches!(self, ReportedState::Running | ReportedState::Attention)
    }

    fn is_finished(self) -> bool {
        matches!(self, ReportedState::Done | ReportedState::Error)
    }

    fn clears_when_seen(self) -> bool {
        self == ReportedState::Done
    }

    fn repeats_finish(self, announced: ReportedState) -> bool {
        self == ReportedState::Done || self == announced
    }
}

/// The dot a state draws; `Idle` draws none.
pub(super) fn shown(state: ReportedState) -> Option<SessionState> {
    match state {
        ReportedState::Idle => None,
        ReportedState::Running => Some(SessionState::Running),
        ReportedState::Attention => Some(SessionState::Waiting),
        ReportedState::Done => Some(SessionState::Done),
        ReportedState::Error => Some(SessionState::Failed),
    }
}
