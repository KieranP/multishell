//! Everything known about one session or worktree. `since` and `note` outlive a state that
//! went: `stamp_changes` owns them.

use std::collections::HashSet;

use multishell_core::integrations::agents::Agent;
use multishell_core::shared::continuous_instant::ContinuousInstant;

use super::note::Note;
use super::program_records::ProgramStatusRecords;
use super::reported_agent::ReportedAgent;
use super::roster::{Place, WorkerRoster};
use crate::control::{ReportedState, WorkerReport};

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Displaced {
    Nothing,
    Done,
    /// A Done the agent's own Stop owes, which its later reports do not take
    /// back: only the last worker out settles it.
    OwedDone,
    /// The failure's own note and age, put back with it: the prompt that
    /// covered it rewrote both, and a card reads a note only for its state.
    Failed {
        note: Option<Note>,
        since: Option<ContinuousInstant>,
    },
}

impl Displaced {
    fn is_failure(&self) -> bool {
        matches!(self, Displaced::Failed { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum PromptRaiser {
    Agent,
    Worker(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Entry {
    pub(super) state: Option<ReportedState>,
    /// The process behind a Working or Waiting state, when the report said.
    pub(super) pid: Option<i32>,
    /// The Working is the shell's report of a command started, not an agent's.
    pub(super) working_is_shell_command: bool,
    /// When the state last changed. Handed in, never read from a clock.
    pub(super) since: Option<ContinuousInstant>,
    pub(super) note: Option<Note>,
    pub(super) roster: WorkerRoster,
    /// What a worker's report put the dot over, remembered once, for the last
    /// worker out to put back; `None` while the agent's own state shows.
    pub(super) displaced: Option<Displaced>,
    /// Who raised the prompts on screen, since only that thread's next tool
    /// call, or its end, says its own was answered.
    pub(super) prompt_raisers: HashSet<PromptRaiser>,
    /// Whether the agent whose last Stop this turn heard takes a turn when its
    /// workers end.
    pub(super) resumes_after_workers: bool,
    /// A turn of the agent's is running, or an end has woken one, so a Stop is
    /// coming that pays whatever is owed.
    pub(super) is_turn_underway: bool,
    /// What the pane's program said of itself over OSC 7501. While it holds
    /// anything it decides the state, and hooks keep only the roster.
    pub(super) program_records: ProgramStatusRecords,
    /// The finish the hold put on the dot, seen or not: a Done held over
    /// workers is not one, and neither the command's end nor the shell repeats it.
    pub(super) program_finish_shown: Option<ReportedState>,
    /// The finish a program announced as its hold ended, which that command's
    /// end and the shell's report of it may each repeat once.
    pub(super) finish_announced_for_command_end: Option<ReportedState>,
    pub(super) finish_announced_for_shell_report: Option<ReportedState>,
    /// The agent the pane's hooks last named and its process, for a program
    /// whose `app` the catalogue does not know, as Antigravity's.
    pub(super) agent_reported_by_hooks: Option<ReportedAgent>,
}

impl Entry {
    pub(super) fn is_empty(&self) -> bool {
        self.state.is_none()
            && self.pid.is_none()
            && self.since.is_none()
            && self.note.is_none()
            && self.roster.is_empty()
            && self.displaced.is_none()
            && self.prompt_raisers.is_empty()
            && !self.is_turn_underway
            && !self.program_records.is_holding()
            && self.program_finish_shown.is_none()
            && self.finish_announced_for_command_end.is_none()
            && self.finish_announced_for_shell_report.is_none()
            && self.agent_reported_by_hooks.is_none()
    }

    /// The agent holding the pane through its own reports: named by its
    /// `app`, else by its hooks; `None` for any other program or no hold.
    pub(super) fn program_agent(&self) -> Option<&'static Agent> {
        self.program_records
            .is_holding()
            .then(|| self.program_records.agent())
            .flatten()
    }

    /// A hold's Done is Working while the hooks list work out: Claude says
    /// Done with a background shell still running.
    pub(super) fn program_shown_state(&self) -> ReportedState {
        let shown = self.program_records.shown_state();
        if shown == ReportedState::Done && self.roster.has_work_out() {
            ReportedState::Running
        } else {
            shown
        }
    }

    pub(super) fn forget_announced_finish(&mut self) {
        self.finish_announced_for_command_end = None;
        self.finish_announced_for_shell_report = None;
    }

    /// The hold and the hooks' agent it may have taken go together.
    pub(super) fn forget_program_hold(&mut self) {
        self.program_records = ProgramStatusRecords::default();
        self.program_finish_shown = None;
        self.agent_reported_by_hooks = None;
    }

    /// A report about a worker recorded on the roster, an unnamed end taking
    /// the last place with a prompt up. Returns the place touched.
    pub(super) fn record(&mut self, report: &WorkerReport) -> Place {
        let asking: HashSet<String> = self
            .prompt_raisers
            .iter()
            .filter_map(|raiser| match raiser {
                PromptRaiser::Worker(id) => Some(id.clone()),
                PromptRaiser::Agent => None,
            })
            .collect();
        self.roster.record(report, &asking)
    }

    /// Remembers what a worker's report is about to stand over, once. A
    /// failure is displaced only by a prompt, never by mere work.
    pub(super) fn remember_displaced(&mut self, is_by_prompt: bool) {
        if self.displaced.is_some() {
            return;
        }
        match self.state {
            None => self.displaced = Some(Displaced::Nothing),
            // A worker heard after a resuming agent's Stop was out at it, its
            // start landing late, so that Stop's Done is owed to the turn its end wakes.
            Some(ReportedState::Done) => {
                self.displaced = Some(if self.resumes_after_workers {
                    Displaced::OwedDone
                } else {
                    Displaced::Done
                });
            }
            Some(ReportedState::Error) if is_by_prompt => {
                self.displaced = Some(Displaced::Failed {
                    note: self.note.clone(),
                    since: self.since,
                });
            }
            Some(_) => {}
        }
    }

    pub(super) fn displaces_failure(&self) -> bool {
        self.displaced.as_ref().is_some_and(Displaced::is_failure)
    }

    /// The turn is over, however it ended: nothing out, displaced or asked.
    pub(super) fn settle_turn(&mut self) {
        self.roster = WorkerRoster::default();
        self.clear_displaced();
        self.resumes_after_workers = false;
        self.is_turn_underway = false;
    }

    /// Nothing displaced, and nothing asked that it was holding.
    pub(super) fn clear_displaced(&mut self) {
        self.displaced = None;
        self.prompt_raisers.clear();
    }

    /// A new prompt, an interrupt or Claude's `/clear`: what the turn owed or
    /// asked goes, and so does a worker no Stop saw out or list named.
    pub(super) fn settle_turn_keeping_background_work(&mut self) {
        let kept = self.roster.keeping_out_at_stop();
        self.settle_turn();
        self.roster = kept;
    }

    /// One prompt answered, `true` when no other is asking. A shared place
    /// answers nothing, being any of them; see docs/design/agents/subagents.md.
    pub(super) fn answer(&mut self, raiser: &PromptRaiser, is_shared_place: bool) -> bool {
        if is_shared_place {
            return false;
        }
        self.prompt_raisers.remove(raiser);
        self.prompt_raisers.is_empty()
    }

    /// Workers taken off the roster ask nothing any more.
    pub(super) fn forget_prompts(&mut self, ids: &[String]) {
        for id in ids {
            self.prompt_raisers
                .remove(&PromptRaiser::Worker(id.clone()));
        }
    }
}
