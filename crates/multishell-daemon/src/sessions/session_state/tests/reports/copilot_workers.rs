use super::*;
use crate::agent_hooks::{self, AgentHookPayload, HookContext};

const PARENT: &str = "17954dff-e162-4e7a-925e-a59ca530c5fb";
const CHILD: &str = "37880ecf-c5f3-42ce-afe0-82b221d75839";

fn transcript() -> String {
    format!("/Users/dev/.copilot/session-state/{PARENT}/events.jsonl")
}

fn session_start(conversation: &str) -> String {
    format!(
        r#"{{"hook_event_name":"SessionStart","session_id":"{conversation}","cwd":"/w","source":"new"}}"#
    )
}

fn prompt() -> String {
    format!(
        r#"{{"hook_event_name":"UserPromptSubmit","session_id":"{PARENT}","cwd":"/w","prompt":"go"}}"#
    )
}

fn task_call() -> String {
    format!(
        r#"{{"hook_event_name":"PreToolUse","session_id":"{PARENT}","cwd":"/w","tool_name":"Agent"}}"#
    )
}

fn subagent_start() -> String {
    let transcript = transcript();
    format!(
        r#"{{"sessionId":"{PARENT}","cwd":"/w","transcriptPath":"{transcript}","agentName":"general-purpose"}}"#
    )
}

fn child_prompt() -> String {
    format!(
        r#"{{"hook_event_name":"UserPromptSubmit","session_id":"{CHILD}","cwd":"/w","prompt":"sub"}}"#
    )
}

fn child_tool() -> String {
    format!(
        r#"{{"hook_event_name":"PreToolUse","session_id":"{CHILD}","cwd":"/w","tool_name":"Bash"}}"#
    )
}

fn stop_of(conversation: &str, transcript: &str) -> String {
    format!(
        r#"{{"hook_event_name":"Stop","session_id":"{conversation}","cwd":"/w","transcript_path":"{transcript}","stop_reason":"end_turn"}}"#
    )
}

fn child_stop() -> String {
    stop_of(CHILD, &transcript())
}

fn stop() -> String {
    stop_of(PARENT, &transcript())
}

fn subagent_stop() -> String {
    let transcript = transcript();
    format!(
        r#"{{"hook_event_name":"SubagentStop","session_id":"{PARENT}","cwd":"/w","transcript_path":"{transcript}","agent_id":"{CHILD}","agent_type":"general-purpose","agent_name":"general-purpose","stop_reason":"end_turn"}}"#
    )
}

fn task_done() -> String {
    format!(
        r#"{{"hook_event_name":"PostToolUse","session_id":"{PARENT}","cwd":"/w","tool_name":"Agent"}}"#
    )
}

struct CopilotPane {
    keeper: StateKeeper,
}

impl CopilotPane {
    fn new() -> CopilotPane {
        CopilotPane {
            keeper: StateKeeper::new(None),
        }
    }

    fn hook(&mut self, json: &str) -> Option<SessionStateReport> {
        let payload = AgentHookPayload::parse(json.as_bytes())?;
        let copilot = agent_hooks::integration("copilot").unwrap();
        let report = copilot.report(&payload, &HookContext::default())?;
        self.keeper.take(report.clone());
        Some(report)
    }

    fn state(&self) -> Option<SessionState> {
        self.keeper.state()
    }

    fn workers(&self) -> Vec<String> {
        self.keeper.worker_ids()
    }
}

#[test]
fn a_session_start_after_the_prompt_leaves_the_pane_working() {
    let mut pane = CopilotPane::new();
    pane.hook(&prompt());
    pane.hook(&session_start(PARENT));
    assert_eq!(pane.state(), Some(SessionState::Running));
    pane.hook(&stop());
    assert_eq!(pane.state(), Some(SessionState::Done));
}

#[test]
fn a_dropped_session_start_of_another_conversation_leaves_the_panes_own() {
    let mut pane = CopilotPane::new();
    pane.hook(&session_start(PARENT));
    pane.hook(&prompt());
    pane.hook(&session_start(CHILD));
    pane.hook(&task_call());
    assert!(pane.workers().is_empty());
    pane.hook(&stop());
    assert_eq!(pane.state(), Some(SessionState::Done));
}

#[test]
fn a_session_start_over_a_finished_turn_still_clears_it() {
    let mut pane = CopilotPane::new();
    pane.hook(&prompt());
    pane.hook(&stop());
    pane.hook(&session_start(PARENT));
    assert_eq!(pane.state(), None);
}

#[test]
fn a_subagents_own_stop_is_not_the_panes_done() {
    let mut pane = CopilotPane::new();
    for json in [
        session_start(PARENT),
        prompt(),
        task_call(),
        subagent_start(),
    ] {
        pane.hook(&json);
    }
    pane.hook(&child_prompt());
    pane.hook(&child_tool());
    assert_eq!(pane.state(), Some(SessionState::Running));
    assert_eq!(pane.workers(), [CHILD]);

    assert_eq!(pane.hook(&child_stop()), None);
    assert_eq!(pane.state(), Some(SessionState::Running));
    pane.hook(&subagent_stop());
    assert!(pane.workers().is_empty());
    pane.hook(&task_done());
    assert_eq!(pane.state(), Some(SessionState::Running));

    pane.hook(&stop());
    assert_eq!(pane.state(), Some(SessionState::Done));
}

#[test]
fn a_pane_first_hearing_a_subagent_counts_the_parent_once_its_end_names_it() {
    let mut pane = CopilotPane::new();
    for json in [child_tool(), child_stop(), subagent_stop(), task_done()] {
        pane.hook(&json);
    }
    assert!(pane.workers().is_empty());
    pane.hook(&stop());
    assert_eq!(pane.state(), Some(SessionState::Done));
}

#[test]
fn a_subagent_outliving_the_turn_holds_the_done_until_the_turn_its_end_wakes() {
    let mut pane = CopilotPane::new();
    for json in [session_start(PARENT), prompt(), task_call(), child_prompt()] {
        pane.hook(&json);
    }
    pane.hook(&stop());
    assert_eq!(pane.state(), Some(SessionState::Running));
    pane.hook(&child_tool());
    pane.hook(&child_stop());
    assert_eq!(pane.state(), Some(SessionState::Running));
    pane.hook(&subagent_stop());
    assert_eq!(pane.state(), Some(SessionState::Running));
    pane.hook(&stop());
    assert_eq!(pane.state(), Some(SessionState::Done));
}

#[test]
fn a_new_conversation_with_no_session_start_is_the_panes_own_by_its_stop() {
    let mut pane = CopilotPane::new();
    pane.hook(&prompt());
    pane.hook(&stop());
    assert_eq!(pane.state(), Some(SessionState::Done));

    let next = "8a5fd23a-a0c8-44a1-9425-4344e24a7d81";
    let next_transcript = format!("/Users/dev/.copilot/session-state/{next}/events.jsonl");
    pane.hook(&format!(
        r#"{{"hook_event_name":"UserPromptSubmit","session_id":"{next}","cwd":"/w","prompt":"again"}}"#
    ));
    assert_eq!(pane.state(), Some(SessionState::Running));
    pane.hook(&stop_of(next, &next_transcript));
    assert!(pane.workers().is_empty());
    assert_eq!(pane.state(), Some(SessionState::Done));
}
