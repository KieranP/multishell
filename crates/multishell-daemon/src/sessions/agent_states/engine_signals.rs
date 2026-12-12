//! What the terminal itself saw: a bell, a title, the shell's marks.

use super::{AgentState, StateKinds};
use crate::control::{ReportedState, SessionStateReport};

impl AgentState {
    /// A bell or a title: something happened, not what. It never covers a
    /// state the occupant reported, and a program's own report outranks it.
    pub(in crate::sessions) fn note_activity(&mut self, is_seen: bool) {
        if self.entry.state.is_some() || self.is_held_by_program() || is_seen {
            return;
        }
        self.update(|stored| stored.state = Some(ReportedState::Done));
    }

    /// The shell's foreground command returned: the one engine signal that
    /// outranks a report. A non-zero exit is Failed, and covers a Done.
    pub(in crate::sessions) fn note_command_finished(
        &mut self,
        exit_code: Option<i32>,
        is_seen: bool,
    ) {
        let finished = ReportedState::finished(exit_code);
        self.end_program_hold();
        self.own_conversation = None;
        // A finish the program announced is not announced again, and a later
        // command's end spends it; see agents/program-status.md.
        let announced = self.entry.finish_announced_for_command_end;
        self.update(|stored| {
            // An agent killed with a worker out sends no SubagentStop; the
            // command it was has returned, so nothing is out and nothing is owed.
            stored.settle_turn();
            stored.finish_announced_for_command_end = None;
            if announced.is_none() {
                stored.finish_announced_for_shell_report = None;
            }
        });
        if announced.is_some_and(|announced| finished.repeats_finish(announced)) {
            return;
        }
        match self.entry.state {
            None | Some(ReportedState::Running | ReportedState::Attention) => {
                self.land_finished(finished, is_seen);
            }
            Some(ReportedState::Done) if finished == ReportedState::Error => {
                self.update(|stored| stored.state = Some(ReportedState::Error));
            }
            Some(ReportedState::Done | ReportedState::Error | ReportedState::Idle) => {}
        }
    }

    /// The shell's mark that a command's output began, for a shell whose own
    /// report cannot reach the socket: Working, as that report would say.
    pub(in crate::sessions) fn note_command_started(&mut self) {
        if self.is_held_by_program() || self.entry.state.is_some_and(StateKinds::is_underway) {
            return;
        }
        let mut started = SessionStateReport::new(ReportedState::Running);
        started.is_from_shell_integration = Some(true);
        self.apply_report(&started, None, false);
    }

    /// A prompt over a shell command that never ended, as after `exec zsh`:
    /// nothing runs, and whether it finished well is unknown.
    pub(in crate::sessions) fn note_prompt_started(&mut self) {
        if !self.is_held_by_program()
            && self.entry.state == Some(ReportedState::Running)
            && self.entry.working_is_shell_command
        {
            self.clear_key();
        }
    }
}
