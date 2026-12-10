//! A report over the helper's socket read into a key's entry and roster.

use super::entry::Entry;
use super::note::{Message, Note};
use super::{AgentState, StateKinds};
use crate::control::{ReportedState, SessionStateReport, WorkerPhase, WorkerReport};

impl AgentState {
    /// `is_seen` is the user looking at it. Returns what the report meant once
    /// the roster is kept, `None` for a bookkeeping tick.
    pub(in crate::sessions) fn apply_report(
        &mut self,
        report: &SessionStateReport,
        pid: Option<i32>,
        is_seen: bool,
    ) -> Option<Note> {
        if self.spend_on_program_hold(report, pid) || self.drops_start_on_working_pane(report) {
            return None;
        }
        let (worker, is_another_conversation) = self.worker_after_reading(
            report.conversation_id.as_deref(),
            report.worker_change(),
            report.state,
        );
        let is_own_stop = report.state == ReportedState::Done && worker.is_none();
        self.record_roster_changes(report, worker.as_ref(), is_another_conversation);
        if self.is_held_by_program() {
            self.keep_turn_under_program_hold(report, worker.as_ref());
            return self
                .apply_worker_to_program_hold(worker.as_ref(), is_seen)
                .map(|moved| Note {
                    state: moved.state,
                    message: moved.message.or_else(|| Message::shown_by(report)),
                    duration: report.duration,
                });
        }
        if self.is_hook_repeating_announced_finish(report) {
            return None;
        }
        if report.state.is_underway() {
            self.update(Entry::forget_announced_finish);
        }
        let state = self.apply_roster(
            report.state,
            worker.as_ref(),
            is_own_stop && report.turn_follows == Some(true),
            report.announces_raised_prompt == Some(true),
            report.keeps_background_work == Some(true),
        )?;
        match state {
            ReportedState::Idle => self.clear_key(),
            ReportedState::Done | ReportedState::Error => {
                self.land_finished(state, is_seen);
                // Written again, a Stop with nothing out having landed on an empty entry.
                if is_own_stop {
                    let resumes = report.resumes_after_workers == Some(true);
                    self.update(|stored| stored.resumes_after_workers = resumes);
                }
            }
            ReportedState::Running | ReportedState::Attention => self.land_underway(state, pid),
        }
        let is_from_shell = report.is_from_shell_integration == Some(true);
        self.update(|stored| {
            stored.working_is_shell_command =
                is_from_shell && stored.state == Some(ReportedState::Running);
        });
        let note = Note {
            state,
            message: Message::shown_by(report),
            duration: report.duration,
        };
        self.note_if_standing(note.clone());
        Some(note)
    }

    /// Copilot's prompt mode starts its session after the first prompt, so a
    /// start on a pane already working is dropped before it can re-point the
    /// conversation.
    fn drops_start_on_working_pane(&mut self, report: &SessionStateReport) -> bool {
        let entry = &self.entry;
        if report.starts_session != Some(true)
            || report.worker_change().is_some()
            || entry.working_is_shell_command
            || !entry.state.is_some_and(StateKinds::is_underway)
        {
            return false;
        }
        // No turn under way: Claude's `/clear` left background work out, and this is the pane's.
        if !entry.is_turn_underway
            && let Some(conversation) = &report.conversation_id
        {
            self.adopt_conversation(conversation);
        }
        true
    }

    /// What the report says of the roster, held or not: a new turn, a Stop's
    /// list, a launch or a kill.
    fn record_roster_changes(
        &mut self,
        report: &SessionStateReport,
        worker: Option<&WorkerReport>,
        is_another_conversation: bool,
    ) {
        // A prompt starts a turn, so a worker no Stop saw out is gone: most
        // agents fire no hook at an interrupt, and the workers it killed send no stop.
        if report.starts_turn == Some(true) && !is_another_conversation {
            self.update(Entry::settle_turn_keeping_background_work);
        }
        if report.state == ReportedState::Done && worker.is_none() {
            self.sync_roster_to_stop(report);
        }
        if let Some(worker) = worker {
            self.sync_roster_to_workers_stop(report, &worker.id);
        }
        if let Some(launched) = &report.launched {
            self.update(|stored| stored.roster.record_launch(launched));
        }
        if let Some(killed) = &report.killed_task_id {
            self.update(|stored| {
                let marked = stored.roster.record_kill(killed);
                stored.forget_prompts(&marked);
            });
        }
    }

    /// The workers an agent's own Stop lists are all that is out; with no
    /// list, or one cut at the cap, its background shells are only added.
    fn sync_roster_to_stop(&mut self, report: &SessionStateReport) {
        let shells = report.background_shells.as_deref().unwrap_or_default();
        let resumes = report.resumes_after_workers == Some(true);
        self.update(|stored| {
            if let Some(workers_out) = report.complete_workers_out() {
                let gone = stored.roster.keep_only(workers_out, shells);
                stored.forget_prompts(&gone);
            } else {
                stored.roster.record_shells(shells);
            }
            stored.resumes_after_workers = resumes;
        });
    }

    /// A worker's stop lists the agent's background work, which ends what an
    /// earlier list named and this one leaves out.
    fn sync_roster_to_workers_stop(&mut self, report: &SessionStateReport, stopping: &str) {
        let Some(workers_out) = report.complete_workers_out() else {
            return;
        };
        self.update(|stored| {
            let gone = stored
                .roster
                .keep_only_listed_out(workers_out, Some(stopping));
            stored.forget_prompts(&gone);
        });
    }

    /// A report's worker once its conversation is read: a worker's end can
    /// hand back the pane's own id, and another conversation is a worker.
    fn worker_after_reading(
        &mut self,
        conversation: Option<&str>,
        worker: Option<WorkerReport>,
        state: ReportedState,
    ) -> (Option<WorkerReport>, bool) {
        let Some(conversation) = conversation else {
            return (worker, false);
        };
        // A worker's end names the conversation it ran under: the pane's own,
        // where a pane that heard the worker first took the worker for its own.
        if let Some(ending) = &worker
            && ending.phase == WorkerPhase::Ended
            && self.own_conversation.as_deref() == Some(ending.id.as_str())
        {
            self.own_conversation = Some(conversation.to_owned());
            self.update(|stored| stored.roster.forget(conversation));
        }
        if worker.is_some() {
            return (worker, false);
        }
        match self.worker_in_conversation(conversation, state) {
            Some(worker) => (Some(worker), true),
            None => (None, false),
        }
    }

    /// The worker a report of another conversation's is, or `None` for the
    /// pane's own. Only the pane's own sends a start, an end or a Stop.
    fn worker_in_conversation(
        &mut self,
        conversation: &str,
        state: ReportedState,
    ) -> Option<WorkerReport> {
        if let Some(own) = &self.own_conversation
            && state != ReportedState::Idle
            && !state.is_finished()
        {
            return (own != conversation)
                .then(|| WorkerReport::new(conversation, WorkerPhase::Working));
        }
        self.adopt_conversation(conversation);
        None
    }

    /// A new conversation of the pane's, cleared or started without a
    /// SessionStart, was read as a worker until now.
    fn adopt_conversation(&mut self, conversation: &str) {
        if self
            .own_conversation
            .as_deref()
            .is_some_and(|own| own != conversation)
        {
            self.update(|stored| stored.roster.forget(conversation));
        }
        self.own_conversation = Some(conversation.to_owned());
    }
}
