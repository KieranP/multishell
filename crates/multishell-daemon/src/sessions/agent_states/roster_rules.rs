//! What a report means once the roster of workers is kept, and the Done a
//! Stop owes while workers are out; see docs/design/agents/subagents.md.

use std::collections::HashSet;

use super::AgentState;
use super::entry::{Displaced, Entry, PromptRaiser};
use super::roster::Place;
use crate::control::{ReportedState, SessionStateReport, WorkerPhase, WorkerReport};

impl AgentState {
    /// `None` for a report that moves nothing. `worker` is the change it carries, less one of
    /// another conversation's.
    pub(super) fn apply_roster(
        &mut self,
        report: &SessionStateReport,
        worker: Option<&WorkerReport>,
    ) -> Option<ReportedState> {
        let state = report.state;
        let turn_follows = worker.is_none() && report.turn_follows;
        // A Stop, a failure or an end naming a worker, which no agent
        // documents, is the agent's own and puts no phantom on the roster.
        let Some(worker) = worker.filter(|_| !state.is_finished() && state != ReportedState::Idle)
        else {
            if state == ReportedState::Idle && report.keeps_background_work {
                return Some(self.apply_idle_keeping_background_work());
            }
            return self.apply_own_report(report, turn_follows);
        };
        let mut place = Place::named(&worker.id);
        self.edit_entry(|stored| {
            let before = stored.roster.worker_count();
            place = stored.record(worker);
            // An idle agent takes a turn over this end, and that turn's Stop
            // pays; an end that took nobody off woke nothing.
            if worker.phase == WorkerPhase::Ended
                && worker.wakes_agent
                && stored.displaced == Some(Displaced::OwedDone)
                && stored.roster.worker_count() < before
            {
                stored.is_turn_underway = true;
            }
        });
        let entry = self.entry.clone();
        let raiser = PromptRaiser::Worker(place.id.clone());
        match state {
            ReportedState::Attention => {
                self.edit_entry(|stored| {
                    stored.remember_displaced(true);
                    stored.prompt_raisers.insert(raiser);
                });
                Some(state)
            }
            // A worker's own stop that leaves nothing out arrived after its end.
            ReportedState::Running if worker.is_paused && !entry.roster.has_work_out() => {
                self.apply_tick(worker, &place, &entry)
            }
            ReportedState::Running if worker.phase == WorkerPhase::Working => {
                // A failure stands to mere work, and so does another thread's
                // prompt: only the thread that asked, moving on, says it was answered.
                if entry.state == Some(ReportedState::Error) {
                    return None;
                }
                if entry.state == Some(ReportedState::Attention)
                    && !self.answer(&raiser, place.is_shared)
                {
                    return None;
                }
                self.edit_entry(|stored| stored.remember_displaced(false));
                Some(state)
            }
            ReportedState::Running => self.apply_tick(worker, &place, &entry),
            ReportedState::Done | ReportedState::Error | ReportedState::Idle => None,
        }
    }

    /// A start or an end carries Working for want of anything to say: a tick,
    /// not news, except over a Done or nothing, and at the last one out.
    fn apply_tick(
        &mut self,
        worker: &WorkerReport,
        place: &Place,
        entry: &Entry,
    ) -> Option<ReportedState> {
        let raiser = PromptRaiser::Worker(place.id.clone());
        let is_outstanding = entry.roster.has_work_out();
        // A worker ending with its prompt still up, the user having denied
        // it, takes the prompt with it.
        if worker.phase == WorkerPhase::Ended
            && entry.state == Some(ReportedState::Attention)
            && entry.prompt_raisers.contains(&raiser)
        {
            if !self.answer(&raiser, place.is_shared) {
                return None;
            }
            if !is_outstanding && let Some(displaced) = &entry.displaced {
                return self.settle_last_worker_out(displaced.clone(), entry);
            }
            return Some(ReportedState::Running);
        }
        if !is_outstanding && let Some(displaced) = &entry.displaced {
            return self.settle_last_worker_out(displaced.clone(), entry);
        }
        if is_outstanding && matches!(entry.state, None | Some(ReportedState::Done)) {
            self.edit_entry(|stored| stored.remember_displaced(false));
            return Some(ReportedState::Running);
        }
        (entry.state == Some(ReportedState::Running)).then_some(ReportedState::Running)
    }

    /// The agent's own report. Its Working answers its own prompt and takes
    /// the dot back from a worker; its Stop is held while workers are out.
    fn apply_own_report(
        &mut self,
        report: &SessionStateReport,
        turn_follows: bool,
    ) -> Option<ReportedState> {
        let state = report.state;
        let entry = self.entry.clone();
        // Its Working is a turn running and its Stop the end of one; its
        // prompt says neither, and may be a worker's filed as its own.
        if state != ReportedState::Attention {
            self.edit_entry(|stored| stored.is_turn_underway = state == ReportedState::Running);
        }
        match state {
            ReportedState::Running => {
                // The claim goes whether or not another thread's prompt still
                // holds the dot, or the last worker out puts back what the turn began over.
                self.edit_entry(|stored| {
                    if stored.displaced != Some(Displaced::OwedDone) {
                        stored.displaced = None;
                    }
                });
                if entry.state == Some(ReportedState::Attention)
                    && !self.answer(&PromptRaiser::Agent, false)
                {
                    return None;
                }
                Some(state)
            }
            ReportedState::Attention => {
                // The agent asking claims a Working a worker put over nothing;
                // a Done it owed is still owed.
                self.edit_entry(|stored| {
                    if stored.displaced == Some(Displaced::Nothing) {
                        stored.displaced = None;
                    }
                    // Claude's notification of a worker's prompt names no worker.
                    if !report.announces_raised_prompt || stored.prompt_raisers.is_empty() {
                        stored.prompt_raisers.insert(PromptRaiser::Agent);
                    }
                });
                Some(state)
            }
            // A turn starting straight after the Stop is work out as a worker is.
            ReportedState::Done if entry.roster.has_work_out() || turn_follows => {
                self.edit_entry(|stored| stored.roster.mark_out_at_stop());
                // A failure is left alone whether a worker's prompt covered it
                // or it is still standing, or the Done would be paid over it.
                if entry.state == Some(ReportedState::Error) {
                    return None;
                }
                // The main loop stopping is not the turn finishing: the Done is
                // owed to the last worker out, and a worker's prompt still up stays.
                self.edit_entry(|stored| {
                    if !stored.displaces_failure() {
                        stored.displaced = Some(Displaced::OwedDone);
                    }
                    if turn_follows {
                        stored.is_turn_underway = true;
                    }
                });
                if entry.state == Some(ReportedState::Attention)
                    && entry
                        .prompt_raisers
                        .iter()
                        .any(|raiser| *raiser != PromptRaiser::Agent)
                {
                    self.edit_entry(|stored| {
                        stored.answer(&PromptRaiser::Agent, false);
                    });
                    return None;
                }
                self.edit_entry(|stored| stored.prompt_raisers.clear());
                Some(ReportedState::Running)
            }
            ReportedState::Done => {
                self.edit_entry(Entry::clear_displaced);
                Some(state)
            }
            ReportedState::Idle | ReportedState::Error => {
                self.edit_entry(Entry::settle_turn);
                Some(state)
            }
        }
    }

    /// The turn is over but its background work runs on, Working as a worker
    /// over nothing is, until the last one out clears it or a Stop lands Done.
    fn apply_idle_keeping_background_work(&mut self) -> ReportedState {
        self.edit_entry(Entry::settle_turn_keeping_background_work);
        if !self.entry.roster.has_work_out() {
            return ReportedState::Idle;
        }
        self.edit_entry(|stored| stored.displaced = Some(Displaced::Nothing));
        ReportedState::Running
    }

    /// `true` once no other raiser's prompt still holds the dot.
    fn answer(&mut self, raiser: &PromptRaiser, is_shared_place: bool) -> bool {
        let mut is_answered = false;
        self.edit_entry(|stored| is_answered = stored.answer(raiser, is_shared_place));
        is_answered
    }

    /// The last worker out pays what its agent's Stop owed, unless an end woke
    /// that agent for a turn: that turn's Stop pays it instead.
    fn settle_last_worker_out(
        &mut self,
        displaced: Displaced,
        entry: &Entry,
    ) -> Option<ReportedState> {
        if displaced != Displaced::OwedDone
            || !entry.resumes_after_workers
            || !entry.is_turn_underway
        {
            return self.restore(displaced);
        }
        // The woken turn's own prompt is still on screen, and its Stop pays.
        if entry.state == Some(ReportedState::Attention)
            && entry.prompt_raisers.contains(&PromptRaiser::Agent)
        {
            self.edit_entry(|stored| {
                stored.displaced = None;
                stored.prompt_raisers = HashSet::from([PromptRaiser::Agent]);
            });
            return None;
        }
        self.edit_entry(Entry::clear_displaced);
        (entry.state != Some(ReportedState::Running)).then_some(ReportedState::Running)
    }

    /// The last worker out puts back what the first displaced: a Done is paid
    /// and announced, nothing is cleared, a failure was announced when it happened.
    fn restore(&mut self, displaced: Displaced) -> Option<ReportedState> {
        self.edit_entry(Entry::clear_displaced);
        match displaced {
            Displaced::Nothing => Some(ReportedState::Idle),
            Displaced::Done | Displaced::OwedDone => Some(ReportedState::Done),
            Displaced::Failed { note, since } => {
                self.edit_entry(|stored| {
                    stored.state = Some(ReportedState::Error);
                    stored.pid = None;
                    stored.note = note;
                    stored.since = since;
                });
                None
            }
        }
    }
}
