//! One event an agent's hooks are asked for, and what it says the session is
//! doing.

use super::payload::AgentHookPayload;
use crate::control::{ReportedState, WorkerPhase, WorkerReport};

/// Whether the agent's background work outlives an Idle event, by the
/// `reason` its payload gives where that decides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BackgroundWorkSurvival {
    Never,
    Always,
    WhenReason(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AgentHookEvent {
    /// What the settings file calls the event.
    pub(crate) name: &'static str,
    /// What the payload calls it, usually the same word. Copilot takes
    /// `notification` in its file and reports `Notification`.
    pub(crate) reported_name: &'static str,
    pub(crate) state: ReportedState,
    /// Which occurrences of the event to ask for, where the agent can filter
    /// them and only some of them mean what we are after.
    pub(crate) matcher: Option<&'static str>,
    /// Whether the event means waiting only in a mode that stops for the user;
    /// see Docs/design/agents/reports-and-hooks.md.
    pub(crate) means_waiting_only_when_prompting: bool,
    /// Which notification types this event does not stand for, where all
    /// arrive on one. A deny list; see Docs/design/agents/reports-and-hooks.md.
    pub(crate) ignored_notification_types: &'static [&'static str],
    /// Whether the event moves the dot and says nothing else, for the second
    /// of two events standing for one thing.
    pub(crate) is_silent: bool,
    /// Whether the event names no worker though it may announce a worker's
    /// prompt, which a silent request already raised.
    pub(crate) announces_raised_prompt: bool,
    /// What the event says about the subagent its payload names: its start or
    /// its end. Any other event naming one is a tool call inside it.
    pub(crate) subagent_phase: Option<WorkerPhase>,
    /// Whether the event is a prompt starting a turn, after which nothing of
    /// the last turn is still out.
    pub(crate) is_prompt: bool,
    /// Where the agent caps this event's hooks below the usual timeout.
    pub(crate) timeout_seconds: Option<u32>,
    /// Whether this is the agent's session starting, which moves nothing from
    /// a turn already under way.
    pub(crate) starts_session: bool,
    /// Claude's interrupt stops only the turn, and its `/clear` ends a session
    /// that its background agents carry on into.
    pub(crate) background_work_survival: BackgroundWorkSurvival,
}

impl AgentHookEvent {
    pub(crate) const fn new(name: &'static str, state: ReportedState) -> AgentHookEvent {
        AgentHookEvent {
            name,
            reported_name: name,
            state,
            matcher: None,
            means_waiting_only_when_prompting: false,
            ignored_notification_types: &[],
            is_silent: false,
            announces_raised_prompt: false,
            subagent_phase: None,
            is_prompt: false,
            timeout_seconds: None,
            starts_session: false,
            background_work_survival: BackgroundWorkSurvival::Never,
        }
    }

    pub(crate) const fn reported_as(mut self, name: &'static str) -> AgentHookEvent {
        self.reported_name = name;
        self
    }

    pub(crate) const fn matching(mut self, matcher: &'static str) -> AgentHookEvent {
        self.matcher = Some(matcher);
        self
    }

    pub(crate) const fn waiting_only_when_prompting(mut self) -> AgentHookEvent {
        self.means_waiting_only_when_prompting = true;
        self
    }

    pub(crate) const fn ignoring(mut self, types: &'static [&'static str]) -> AgentHookEvent {
        self.ignored_notification_types = types;
        self
    }

    pub(crate) const fn silent(mut self) -> AgentHookEvent {
        self.is_silent = true;
        self
    }

    pub(crate) const fn announcing_raised_prompt(mut self) -> AgentHookEvent {
        self.announces_raised_prompt = true;
        self
    }

    pub(crate) const fn subagent(mut self, phase: WorkerPhase) -> AgentHookEvent {
        self.subagent_phase = Some(phase);
        self
    }

    pub(crate) const fn prompt(mut self) -> AgentHookEvent {
        self.is_prompt = true;
        self
    }

    pub(crate) const fn session_start(mut self) -> AgentHookEvent {
        self.starts_session = true;
        self
    }

    pub(crate) const fn keeping_background_work(
        mut self,
        survival: BackgroundWorkSurvival,
    ) -> AgentHookEvent {
        self.background_work_survival = survival;
        self
    }

    pub(crate) const fn timeout(mut self, seconds: u32) -> AgentHookEvent {
        self.timeout_seconds = Some(seconds);
        self
    }

    pub(crate) fn keeps_background_work(&self, payload: &AgentHookPayload) -> bool {
        match self.background_work_survival {
            BackgroundWorkSurvival::Never => false,
            BackgroundWorkSurvival::Always => true,
            BackgroundWorkSurvival::WhenReason(reason) => payload.reason.as_deref() == Some(reason),
        }
    }

    /// Whether this is the agent's own prompt starting a turn: one inside a
    /// worker, should an agent ever send one, starts nothing of the agent's.
    pub(crate) fn starts_turn(&self, payload: &AgentHookPayload) -> bool {
        self.is_prompt && self.worker_change(payload).is_none()
    }

    /// The roster change this event and payload amount to, or nothing for the
    /// main thread's.
    pub(crate) fn worker_change(&self, payload: &AgentHookPayload) -> Option<WorkerReport> {
        let (id, phase) = match self.subagent_phase {
            // Any other event is a tool call, which is a worker's only where
            // one is named: an agent's own carries no id.
            None => (payload.subagent_id.as_deref()?, WorkerPhase::Working),
            // A start or an end moved the roster by one, so one naming nobody
            // takes an unnamed place; read as the agent's own it leaves a worker over.
            Some(phase) => (
                payload
                    .subagent_id
                    .as_deref()
                    .unwrap_or(WorkerReport::ANONYMOUS_ID),
                phase,
            ),
        };
        let mut worker = WorkerReport::new(id, phase);
        worker.kind.clone_from(&payload.subagent_type);
        Some(worker)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_hooks::catalogue::{CLAUDE, CODEX, COPILOT};

    fn change(json: &str) -> Option<WorkerReport> {
        let payload = AgentHookPayload::parse(json.as_bytes()).unwrap();
        CLAUDE.event_for(&payload)?.worker_change(&payload)
    }

    fn worker(id: &str, phase: WorkerPhase, kind: Option<&str>) -> WorkerReport {
        let mut worker = WorkerReport::new(id, phase);
        worker.kind = kind.map(str::to_owned);
        worker
    }

    #[test]
    fn an_event_inside_a_subagent_names_it() {
        assert_eq!(
            change(r#"{"hook_event_name":"SubagentStart","agent_id":"a1","agent_type":"Explore"}"#),
            Some(worker("a1", WorkerPhase::Started, Some("Explore")))
        );
        assert_eq!(
            change(r#"{"hook_event_name":"SubagentStop","agent_id":"a1","agent_type":"Explore"}"#),
            Some(worker("a1", WorkerPhase::Ended, Some("Explore")))
        );
        assert_eq!(
            change(
                r#"{"hook_event_name":"PreToolUse","agent_id":"a1","agent_type":"Explore","tool_name":"Grep"}"#
            ),
            Some(worker("a1", WorkerPhase::Working, Some("Explore")))
        );
        assert_eq!(
            change(r#"{"hook_event_name":"UserPromptSubmit","agent_id":"a1"}"#),
            Some(worker("a1", WorkerPhase::Working, None))
        );
        assert_eq!(
            change(r#"{"hook_event_name":"PreToolUse","tool_name":"Grep"}"#),
            None
        );
        assert_eq!(
            change(r#"{"hook_event_name":"Stop","agent_type":"reviewer"}"#),
            None
        );
    }

    #[test]
    fn only_the_agents_own_prompt_starts_a_turn() {
        let inside_worker =
            AgentHookPayload::parse(br#"{"hook_event_name":"UserPromptSubmit","agent_id":"a1"}"#)
                .unwrap();
        let event = CLAUDE.event_for(&inside_worker).unwrap();
        assert!(!event.starts_turn(&inside_worker));
        let own_prompt =
            AgentHookPayload::parse(br#"{"hook_event_name":"UserPromptSubmit"}"#).unwrap();
        assert!(
            CLAUDE
                .event_for(&own_prompt)
                .unwrap()
                .starts_turn(&own_prompt)
        );
    }

    #[test]
    fn a_subagent_event_that_names_no_worker_takes_an_unnamed_place() {
        for integration in [&CLAUDE, &CODEX, &COPILOT] {
            let change = |event: &str| {
                let payload = AgentHookPayload::named(event);
                integration.event_for(&payload)?.worker_change(&payload)
            };
            if integration.id != COPILOT.id {
                assert_eq!(
                    change("SubagentStart"),
                    Some(WorkerReport::new("", WorkerPhase::Started)),
                    "{}",
                    integration.id
                );
            }
            assert_eq!(
                change("SubagentStop"),
                Some(WorkerReport::new("", WorkerPhase::Ended)),
                "{}",
                integration.id
            );
        }
        let call = AgentHookPayload::named("PreToolUse");
        assert_eq!(CLAUDE.event_for(&call).unwrap().worker_change(&call), None);
    }
}
