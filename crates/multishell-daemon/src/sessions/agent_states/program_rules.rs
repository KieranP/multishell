//! A program's OSC 7501 report read into its pane's entry, and hook reports
//! read against the program holding it. See docs/design/agents/program-status.md.

use multishell_core::shared::continuous_instant::ContinuousInstant;

use super::AgentState;
use super::entry::Entry;
use super::note::{Message, Note};
use super::program_status::{ProgramState, ProgramStatus};
use super::reported_agent::ReportedAgent;
use crate::control::{ReportedState, SessionStateReport, WorkerPhase, WorkerReport};

impl AgentState {
    /// Returns what the pane moved to, `None` where the dot stands or the move
    /// warrants no banner: a report that only reworded the same state is no news.
    pub(in crate::sessions) fn apply_program_status(
        &mut self,
        status: &ProgramStatus,
        pid: Option<i32>,
        is_seen: bool,
        now: ContinuousInstant,
    ) -> Option<Note> {
        let records_before = self.entry.program_records.clone();
        if status.record_id.is_none() && status.state == ProgramState::Clear {
            // The program's own clear at its exit is the program gone; with no
            // hold, a full reset's clear moves nothing.
            if records_before.is_holding() {
                self.drop_process_claims();
            }
            return None;
        }
        let cleared_workers = self.record_program_status(status, pid, now);
        // A stray child's finish where no program holds moves nothing.
        if !self.is_held_by_program() {
            return None;
        }
        let entry = self.entry.clone();
        let records = &entry.program_records;
        let shown = records.shown_state();
        // A child past the record limit has no record, so its clear moves only the roster.
        if records_before.is_holding()
            && shown == records_before.shown_state()
            && cleared_workers.is_empty()
        {
            return None;
        }
        let state = entry.program_shown_state();
        if state == ReportedState::Running && entry.state == Some(ReportedState::Running) {
            return None;
        }
        match state {
            ReportedState::Idle => self.edit_entry(|stored| {
                stored.state = None;
                stored.pid = None;
            }),
            ReportedState::Done | ReportedState::Error => self.land_finished(state, is_seen),
            ReportedState::Running | ReportedState::Attention => {
                self.land_underway(state, records.pid().or(pid));
            }
        }
        self.edit_entry(|stored| {
            stored.program_finish_shown = state.is_finished().then_some(state)
        });
        // A command's finish is timed as the shell's is; an agent's turn, as
        // its hooks' never were, is not.
        let is_command = entry.program_agent().is_none();
        let note = Note {
            state,
            // A Done held over workers says its words when it lands, not before.
            message: (state == shown)
                .then(|| records.shown_message(status, !is_command))
                .flatten(),
            duration: (state.is_finished() && is_command)
                .then(|| records.duration(now))
                .flatten(),
        };
        self.note_if_standing(note.clone());
        // A clear the agent wakes after announces its own Done, and Ctrl+C was the user's.
        (cleared_workers.is_empty() || !entry.resumes_after_workers).then_some(note)
    }

    /// The report written into the pane's records and roster. Returns the workers its clear ended.
    fn record_program_status(
        &mut self,
        status: &ProgramStatus,
        pid: Option<i32>,
        now: ContinuousInstant,
    ) -> Vec<String> {
        let was_holding = self.is_held_by_program();
        let command_start = (self.entry.state == Some(ReportedState::Running)
            && self.entry.working_is_shell_command)
            .then_some(self.entry.since)
            .flatten();
        let mut cleared_workers = Vec::new();
        self.edit_entry(|stored| {
            let hooks = stored.agent_reported_by_hooks.clone();
            // The hooks' pid stands for a report naming none only where they name its agent.
            let report_agent_id = status
                .own_agent()
                .or_else(|| stored.program_records.agent())
                .map(|agent| agent.id);
            let hooks_pid = hooks
                .as_ref()
                .filter(|hooks| report_agent_id.is_none_or(|id| id == hooks.agent_id))
                .and_then(|hooks| hooks.pid);
            stored
                .program_records
                .record(status, pid.or(hooks_pid), now);
            if status.state == ProgramState::Clear
                && let Some(id) = &status.record_id
                && stored.program_records.is_at_rest()
            {
                cleared_workers = stored.roster.end_cleared(id);
                stored.forget_prompts(&cleared_workers);
            }
            // A new hold: what an earlier one announced is spent, the agent its
            // hooks named is the one it is, and its work began with the shell's command.
            if was_holding || !stored.program_records.is_holding() {
                return;
            }
            stored.forget_announced_finish();
            if let Some(hooks) = &hooks {
                stored
                    .program_records
                    .adopt_agent(&hooks.agent_id, hooks.pid);
            }
            if let Some(start) = command_start {
                stored.program_records.backdate_work(start);
            }
        });
        cleared_workers
    }

    /// The program has left the front with its records. A finish it announced
    /// is remembered for the command's end, and for the shell's report to come.
    pub(super) fn end_program_hold(&mut self) {
        self.edit_entry(|stored| {
            if stored.program_records.is_holding()
                && let Some(shown) = stored.program_finish_shown
            {
                stored.finish_announced_for_command_end = Some(shown);
                stored.finish_announced_for_shell_report = Some(shown);
            }
            stored.forget_program_hold();
        });
    }

    /// A report read against the program holding the pane before the hooks
    /// read it. Returns whether it is spent: a nested agent's, or a repeat.
    pub(super) fn spend_on_program_hold(
        &mut self,
        report: &SessionStateReport,
        pid: Option<i32>,
    ) -> bool {
        if report.is_from_shell_integration {
            let is_repeat = self.repeats_announced_finish(report);
            self.release_program_hold_at_shell_report(report);
            return is_repeat;
        }
        if self.is_nested_agent(report.agent_id.as_deref()) {
            return true;
        }
        self.note_agent_named_by_hook(report, pid);
        false
    }

    /// The agent a hook names in a pane: kept for a hold that begins, and
    /// taken by one under way that has none. No pid keeps the one it gave.
    fn note_agent_named_by_hook(&mut self, report: &SessionStateReport, pid: Option<i32>) {
        let Some(agent_id) = report.agent_id.as_deref().filter(|_| self.is_session) else {
            return;
        };
        self.edit_entry(|stored| {
            stored.agent_reported_by_hooks = Some(ReportedAgent::reported(
                agent_id,
                pid,
                report.working_directory.as_deref(),
                stored.agent_reported_by_hooks.as_ref(),
            ));
            if stored.program_records.is_holding() {
                stored.program_records.adopt_agent(agent_id, pid);
            }
        });
    }

    /// Whether the shell's report repeats the finish the program announced as
    /// its hold ended, or announces as the report ends it, which is no news.
    fn repeats_announced_finish(&self, report: &SessionStateReport) -> bool {
        let entry = &self.entry;
        let holding = entry
            .program_records
            .is_holding()
            .then_some(entry.program_finish_shown)
            .flatten();
        entry
            .finish_announced_for_shell_report
            .or(holding)
            .is_some_and(|announced| report.state.repeats_finish(announced))
    }

    /// The shell's own report: the program is no longer in front, and neither
    /// is the agent its hooks named. A command starting spends the last one's end.
    fn release_program_hold_at_shell_report(&mut self, report: &SessionStateReport) {
        self.end_program_hold();
        self.edit_entry(|stored| {
            stored.finish_announced_for_shell_report = None;
            if report.state == ReportedState::Running {
                stored.finish_announced_for_command_end = None;
            }
        });
    }

    /// Whether a hook says nothing new after the program left on a finish: its
    /// Idle, as Claude's session end after its clear, or a late Stop repeating it.
    pub(super) fn is_hook_repeating_announced_finish(&self, report: &SessionStateReport) -> bool {
        let entry = &self.entry;
        entry
            .finish_announced_for_command_end
            .or(entry.finish_announced_for_shell_report)
            .is_some_and(|announced| {
                report.state == ReportedState::Idle || report.state.repeats_finish(announced)
            })
    }

    /// The roster's turn as the agent's hooks tell it: a Stop vouches for the workers out, and an
    /// Idle or a failure ends all but what it keeps. A worker's report says nothing of it.
    pub(super) fn keep_turn_under_program_hold(
        &mut self,
        report: &SessionStateReport,
        worker: Option<&WorkerReport>,
    ) {
        if worker.is_some() {
            return;
        }
        match report.state {
            ReportedState::Done => self.edit_entry(|stored| stored.roster.mark_out_at_stop()),
            ReportedState::Idle if report.keeps_background_work => {
                self.edit_entry(Entry::settle_turn_keeping_background_work);
            }
            ReportedState::Idle | ReportedState::Error => self.edit_entry(Entry::settle_turn),
            ReportedState::Running | ReportedState::Attention => {}
        }
    }

    /// Under a program's hold a hook's worker moves the dot only over the
    /// program's Done; see agents/program-status.md.
    pub(super) fn apply_worker_to_program_hold(
        &mut self,
        worker: Option<&WorkerReport>,
        is_seen: bool,
    ) -> Option<Note> {
        if let Some(worker) = worker {
            self.edit_entry(|stored| {
                stored.record(worker);
            });
        }
        if self.entry.program_records.shown_state() != ReportedState::Done {
            return None;
        }
        let entry = self.entry.clone();
        if entry.roster.has_work_out() {
            if entry.program_finish_shown != Some(ReportedState::Done) {
                return None;
            }
            self.edit_entry(|stored| {
                stored.state = Some(ReportedState::Running);
                stored.program_finish_shown = None;
            });
            return Some(Note::bare(ReportedState::Running));
        }
        let wakes_program =
            worker.is_some_and(|worker| worker.phase == WorkerPhase::Ended && worker.wakes_agent);
        if entry.state != Some(ReportedState::Running)
            || (wakes_program && entry.resumes_after_workers)
        {
            return None;
        }
        self.land_finished(ReportedState::Done, is_seen);
        self.edit_entry(|stored| stored.program_finish_shown = Some(ReportedState::Done));
        let note = Note {
            state: ReportedState::Done,
            message: entry
                .program_records
                .finish_message()
                .map(|words| Message::Words(words.to_owned())),
            duration: None,
        };
        self.note_if_standing(note.clone());
        Some(note)
    }
}
