//! A session's dot, workers and agent at the prompt, kept from its reports,
//! program status, terminal signals and pid poll as the Swift app kept them.

#[cfg(test)]
mod tests;

use std::path::Path;
use std::time::Instant;

use multishell_core::shared::agents;

use super::agent_states::{
    AgentState, FAILED_WORKER_LINGERING, Message, Note, ProgramStatus, ReportedAgent, shown,
};
use crate::control::{ReportedState, SessionStateReport};
use crate::protocol::{SessionSummary, StateDetail, StateNews};

pub(super) struct StateKeeper {
    states: AgentState,
    /// The agent whose hooks last reported here, while its process is up.
    reported_agent: Option<ReportedAgent>,
    /// The agent the shell says it started, while it runs.
    typed_agent: Option<&'static str>,
    /// The agent the pane was opened as.
    launch_agent: Option<String>,
    /// The conversation the pane's own agent last reported.
    conversation: Option<String>,
    /// A client shows the pane with the keyboard in a window looked at.
    is_seen: bool,
}

impl StateKeeper {
    pub(super) fn new(launch_agent: Option<String>) -> StateKeeper {
        StateKeeper {
            states: AgentState::of_session(),
            reported_agent: None,
            typed_agent: None,
            launch_agent,
            conversation: None,
            is_seen: false,
        }
    }

    /// Being seen clears a Done, now and as later ones land.
    pub(super) fn set_seen(&mut self, is_seen: bool, now: Instant) {
        self.is_seen = is_seen;
        if is_seen {
            self.states.mutate(now, AgentState::mark_seen);
        }
    }

    /// The user's own clear, for a dot they have dealt with.
    pub(super) fn clear(&mut self, now: Instant) {
        self.states.mutate(now, AgentState::clear_by_user);
    }

    /// A report naming this pane. `is_gone` says whether a process has ended.
    pub(super) fn take_report(
        &mut self,
        report: &SessionStateReport,
        now: Instant,
        is_gone: impl Fn(i32) -> bool,
    ) -> Vec<StateNews> {
        let pid = reported_pid(report);
        let mut news = Vec::new();
        // A shell's exit can wake the agent before the poll sees it go, where
        // no list of what is out says so; see Docs/design/agents/background-work.md.
        if report.state == ReportedState::Done
            && report.resumes_after_workers == Some(true)
            && report.workers_out.is_none()
        {
            news = self.sweep_gone_pids(now, is_gone);
        }
        // An agent a holding program ran from its tool shell is not at the prompt.
        if let Some(agent_id) = &report.agent_id
            && !self.states.is_nested_agent(Some(agent_id))
        {
            self.reported_agent = Some(ReportedAgent::reported(
                agent_id,
                pid,
                report.working_directory.as_deref(),
                self.reported_agent.as_ref(),
            ));
        }
        self.note_command_agent(report);
        let is_seen = self.is_seen;
        let note = self
            .states
            .mutate(now, |states| states.apply_report(report, pid, is_seen));
        self.note_agent_conversation(report);
        news.extend(note.and_then(|note| news_of(note, report.is_silent == Some(true))));
        news
    }

    /// A program's own OSC 7501 report, `pid` the pane's foreground process
    /// as it landed. The agent it is stays with the hold.
    pub(super) fn take_program_status(
        &mut self,
        status: &ProgramStatus,
        pid: Option<i32>,
        now: Instant,
    ) -> Option<StateNews> {
        let agent_before = self.states.program_agent();
        let is_seen = self.is_seen;
        let note = self.states.mutate(now, |states| {
            states.apply_program_status(status, pid, is_seen, now)
        });
        if let Some(agent) = agent_before
            && !self.states.is_held_by_program()
        {
            self.forget_reported_agent_if(agent.id);
        }
        note.and_then(|note| news_of(note, false))
    }

    /// An agent typed at the prompt was the foreground command, so the pane is
    /// a plain shell again.
    pub(super) fn note_command_finished(&mut self, exit_code: Option<i32>, now: Instant) {
        self.reported_agent = None;
        let is_seen = self.is_seen;
        self.states.mutate(now, |states| {
            states.note_command_finished(exit_code, is_seen)
        });
    }

    pub(super) fn note_activity(&mut self, now: Instant) {
        let is_seen = self.is_seen;
        self.states
            .mutate(now, |states| states.note_activity(is_seen));
    }

    pub(super) fn note_command_started(&mut self, now: Instant) {
        self.states.mutate(now, AgentState::note_command_started);
    }

    pub(super) fn note_prompt_started(&mut self, now: Instant) {
        self.states.mutate(now, AgentState::note_prompt_started);
    }

    /// The processes worth a poll: those a state is about, and the agent's
    /// that reported here, whose going takes it off the prompt.
    pub(super) fn watched_pids(&self) -> Vec<i32> {
        let mut pids = self.states.tracked_pids();
        pids.extend(self.reported_agent.as_ref().and_then(|agent| agent.pid));
        pids.sort_unstable();
        pids.dedup();
        pids
    }

    /// One pass over them. A state whose process has gone loses the claim it
    /// was making; a pane whose agent has gone is a plain shell again.
    pub(super) fn sweep_gone_pids(
        &mut self,
        now: Instant,
        is_gone: impl Fn(i32) -> bool,
    ) -> Vec<StateNews> {
        let gone: Vec<i32> = self
            .watched_pids()
            .into_iter()
            .filter(|pid| is_gone(*pid))
            .collect();
        for &pid in &gone {
            // A wrapper's pid stood for the hold, so the agent's own entry names another.
            if let Some(held) = self.states.program_agent_held_by(pid) {
                self.forget_reported_agent_if(held);
            }
            if self
                .reported_agent
                .as_ref()
                .is_some_and(|agent| agent.pid == Some(pid))
            {
                self.reported_agent = None;
            }
        }
        self.states
            .note_processes_gone(&gone, self.is_seen, now)
            .into_iter()
            .filter_map(|note| news_of(note, false))
            .collect()
    }

    pub(super) fn next_failed_worker_sweep(&self) -> Option<Instant> {
        self.states
            .next_failed_worker_sweep(FAILED_WORKER_LINGERING)
    }

    pub(super) fn remove_failed_workers(&mut self, now: Instant) {
        if let Some(cutoff) = now.checked_sub(FAILED_WORKER_LINGERING) {
            self.states
                .mutate(now, |states| states.remove_failed_workers(cutoff));
        }
    }

    /// The summary's state, its detail aged at `now`, and the agent's facts.
    pub(super) fn fill(&self, summary: &mut SessionSummary, now: Instant) {
        summary.state = self.states.shown_state();
        summary.detail = detail(&self.states, now);
        summary.agent = self.agent_at_the_prompt();
        summary.is_agent_working = self.states.is_agent_working(self.typed_agent.is_some());
        summary.conversation.clone_from(&self.conversation);
    }

    /// A program holding the pane, else an agent that reported while its
    /// process is up, else the one typed at the prompt, else the tab's own.
    fn agent_at_the_prompt(&self) -> Option<String> {
        if let Some(agent) = self.states.program_agent() {
            return Some(agent.id.to_owned());
        }
        if let Some(reported) = &self.reported_agent {
            return Some(reported.agent_id.clone());
        }
        self.typed_agent
            .map(str::to_owned)
            .or_else(|| self.launch_agent.clone())
    }

    /// Where the agent at the prompt last said it runs, not one its hooks
    /// named there before it.
    pub(super) fn agent_directory(&self) -> Option<&Path> {
        let reported = self.reported_agent.as_ref()?;
        let is_at_the_prompt = self.agent_at_the_prompt().as_ref() == Some(&reported.agent_id);
        reported.directory.as_deref().filter(|_| is_at_the_prompt)
    }

    /// What the shell says it started, while it runs. An agent naming itself
    /// is left alone; see Docs/design/agents/board-and-pane-rows.md.
    fn note_command_agent(&mut self, report: &SessionStateReport) {
        if report.is_from_shell_integration == Some(true) && report.agent_id.is_none() {
            self.typed_agent = report
                .command
                .as_deref()
                .and_then(agents::agent_running)
                .map(|agent| agent.id);
        }
    }

    /// The conversation the tab's own agent is in; another agent run at its
    /// prompt is not what the tab resumes. Read after the report is applied.
    fn note_agent_conversation(&mut self, report: &SessionStateReport) {
        let (Some(conversation), Some(agent_id)) =
            (&report.resumable_conversation_id, &report.agent_id)
        else {
            return;
        };
        if self.launch_agent.as_ref() != Some(agent_id) {
            return;
        }
        // An agent whose subagents are conversations of their own names the
        // child's id on its events; only the one the pane took as its own is kept.
        if report.conversation_id.is_some()
            && self.states.own_conversation() != Some(conversation.as_str())
        {
            return;
        }
        self.conversation = Some(conversation.clone());
    }

    /// A hold's agent leaving takes the agent its hooks named with it, where
    /// they named that one.
    fn forget_reported_agent_if(&mut self, agent_id: &str) {
        if self
            .reported_agent
            .as_ref()
            .is_some_and(|agent| agent.agent_id == agent_id)
        {
            self.reported_agent = None;
        }
    }
}

/// A report naming this daemon's own pid names none: an older helper's walk
/// ends at the app, this process when local. See agents/reports-and-hooks.md.
pub(super) fn reported_pid(report: &SessionStateReport) -> Option<i32> {
    let own = i32::try_from(std::process::id()).ok();
    report.pid.filter(|pid| Some(*pid) != own)
}

/// What a key's dot says beyond its state, aged at `now`.
pub(super) fn detail(states: &AgentState, now: Instant) -> StateDetail {
    let (message, asks_question) =
        words_or_question(states.standing_note().and_then(|note| note.message.clone()));
    StateDetail {
        age: states
            .since()
            .map(|since| now.saturating_duration_since(since)),
        message,
        asks_question,
        workers: states.worker_summaries(now),
    }
}

/// A move worth telling the user of; nothing for one to no dot.
pub(super) fn news_of(note: Note, is_silent: bool) -> Option<StateNews> {
    let state = shown(note.state)?;
    let (message, asks_question) = words_or_question(note.message);
    Some(StateNews {
        state,
        message,
        duration: note.duration,
        is_silent,
        asks_question,
    })
}

/// A question is the app's to word, so it travels as a flag.
fn words_or_question(message: Option<Message>) -> (Option<String>, bool) {
    match message {
        Some(Message::Words(words)) => (Some(words), false),
        Some(Message::AgentQuestion) => (None, true),
        None => (None, false),
    }
}
