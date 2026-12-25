//! Who clears what: being seen, the user's own clear, and a process going.

use multishell_core::shared::continuous_instant::ContinuousInstant;

use super::entry::Entry;
use super::note::Note;
use super::{AgentState, StateKinds};
use crate::control::{ReportedState, SessionStateReport};

impl AgentState {
    /// The state and what it claimed go; the stamp and the note are left for
    /// `stamp_changes`, which reads the transition.
    pub(in crate::sessions) fn clear_key(&mut self) {
        self.update(|stored| {
            stored.state = None;
            stored.pid = None;
            stored.settle_turn();
        });
    }

    /// The user's own clear, for a Working dot whose agent is long gone. A
    /// hold goes too; see agents/program-status.md.
    pub(in crate::sessions) fn clear_by_user(&mut self) {
        self.clear_key();
        self.update(Entry::forget_program_hold);
    }

    /// Done goes; the rest stay until something other than a look deals with them.
    pub(in crate::sessions) fn mark_seen(&mut self) {
        if self.entry.state.is_some_and(StateKinds::clears_when_seen) {
            self.update(|stored| stored.state = None);
        }
    }

    pub(in crate::sessions) fn note_process_gone(&mut self, pid: i32) {
        let entry = &self.entry;
        if entry.pid == Some(pid) || entry.program_records.pid() == Some(pid) {
            self.drop_process_claims();
        } else if entry
            .agent_reported_by_hooks
            .as_ref()
            .is_some_and(|agent| agent.pid == Some(pid))
        {
            // Its hooks' agent gone with no hold on its pid: only the name goes.
            self.update(|stored| stored.agent_reported_by_hooks = None);
        }
    }

    /// What the poll found gone: every dead agent's claims first, then each dead shell's end, so a
    /// shell swept before its dead agent announces no Done. Returns what each end meant.
    pub(in crate::sessions) fn note_processes_gone(
        &mut self,
        gone: &[i32],
        is_seen: bool,
        now: ContinuousInstant,
    ) -> Vec<Note> {
        for &pid in gone {
            self.mutate(now, |state| state.note_process_gone(pid));
        }
        let mut notes = Vec::new();
        for &pid in gone {
            for ending in self.endings_of_shell(pid) {
                let mut ended = SessionStateReport::new(ReportedState::Running);
                ended.worker = Some(ending);
                notes.extend(self.mutate(now, |state| state.apply_report(&ended, None, is_seen)));
            }
        }
        notes
    }

    /// Working and Waiting were claims about a process now gone, and go with
    /// its workers and its program's hold; Done and Failed stay.
    pub(super) fn drop_process_claims(&mut self) {
        self.end_program_hold();
        self.update(|stored| {
            if !stored.state.is_some_and(StateKinds::is_finished) {
                stored.state = None;
            }
            stored.pid = None;
            stored.settle_turn();
        });
        self.own_conversation = None;
    }
}
