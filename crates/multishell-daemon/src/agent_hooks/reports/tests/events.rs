use super::*;
use crate::agent_hooks::catalogue::{GEMINI, integrations};
use crate::control::ReportedState::{Attention, Done, Error, Idle, Running};

const COPILOT_PARENT: &str = "17954dff-e162-4e7a-925e-a59ca530c5fb";
const COPILOT_CHILD: &str = "37880ecf-c5f3-42ce-afe0-82b221d75839";

fn copilot_transcript() -> String {
    format!("/Users/dev/.copilot/session-state/{COPILOT_PARENT}/events.jsonl")
}

fn with_mode(event: &str, mode: Option<&str>) -> AgentHookPayload {
    AgentHookPayload {
        permission_mode: mode.map(str::to_owned),
        ..AgentHookPayload::named(event)
    }
}

fn with_type(event: &str, kind: Option<&str>) -> AgentHookPayload {
    AgentHookPayload {
        notification_type: kind.map(str::to_owned),
        ..AgentHookPayload::named(event)
    }
}

fn state(integration: &AgentHookIntegration, event: &str) -> Option<ReportedState> {
    state_in_mode(integration, event, None)
}

fn state_in_mode(
    integration: &AgentHookIntegration,
    event: &str,
    mode: Option<&str>,
) -> Option<ReportedState> {
    integration
        .event_for(&with_mode(event, mode))
        .map(|it| it.state)
}

fn named<'a>(integration: &'a AgentHookIntegration, name: &str) -> &'a AgentHookEvent {
    integration
        .events
        .iter()
        .find(|event| event.name == name)
        .unwrap()
}

#[test]
fn claudes_subagent_start_and_stop_are_its_only_worker_events() {
    assert_eq!(
        named(&CLAUDE, "SubagentStart").subagent_phase,
        Some(WorkerPhase::Started)
    );
    assert_eq!(
        named(&CLAUDE, "SubagentStop").subagent_phase,
        Some(WorkerPhase::Ended)
    );
    assert_eq!(
        CLAUDE
            .events
            .iter()
            .filter(|it| it.subagent_phase.is_some())
            .count(),
        2
    );
}

#[test]
fn claudes_interrupt_and_clear_report_an_idle_that_keeps_background_work() {
    let report = |event: &str, reason: &str| {
        let payload = AgentHookPayload {
            reason: Some(reason.to_owned()),
            ..AgentHookPayload::named(event)
        };
        CLAUDE.report(&payload, &HookContext::default()).unwrap()
    };
    let interrupt = report("Interrupt", "stop");
    assert_eq!(interrupt.state, Idle);
    assert_eq!(interrupt.keeps_background_work, Some(true));
    let cleared = report("SessionEnd", "clear");
    assert_eq!(cleared.state, Idle);
    assert_eq!(cleared.keeps_background_work, Some(true));
    let quit = report("SessionEnd", "prompt_input_exit");
    assert_eq!(quit.state, Idle);
    assert_eq!(quit.keeps_background_work, None);
}

#[test]
fn each_agent_marks_the_one_event_that_is_a_new_prompt() {
    assert!(named(&CLAUDE, "UserPromptSubmit").is_prompt);
    assert_eq!(CLAUDE.events.iter().filter(|it| it.is_prompt).count(), 1);
    assert!(named(&CODEX, "UserPromptSubmit").is_prompt);
    assert!(named(&COPILOT, "UserPromptSubmit").is_prompt);
    assert!(named(&GEMINI, "BeforeAgent").is_prompt);
}

#[test]
fn each_agents_events_map_to_the_states_they_stand_for() {
    let expected: [(&AgentHookIntegration, &str, Option<ReportedState>); 31] = [
        (&CLAUDE, "UserPromptSubmit", Some(Running)),
        (&CLAUDE, "PreToolUse", Some(Running)),
        (&CLAUDE, "PostToolUse", Some(Running)),
        (&CLAUDE, "PermissionRequest", Some(Attention)),
        (&CLAUDE, "PermissionDenied", None),
        (&CLAUDE, "Notification", Some(Attention)),
        (&CLAUDE, "Stop", Some(Done)),
        (&CLAUDE, "StopFailure", Some(Error)),
        (&CLAUDE, "SessionEnd", Some(Idle)),
        (&CLAUDE, "SessionStart", Some(Idle)),
        (&CLAUDE, "SubagentStart", Some(Running)),
        (&CLAUDE, "SubagentStop", Some(Running)),
        (&CLAUDE, "PostToolUseFailure", Some(Running)),
        (&CLAUDE, "Elicitation", Some(Attention)),
        (&CLAUDE, "ElicitationResult", Some(Running)),
        (&CLAUDE, "PreCompact", None),
        (&CLAUDE, "PostCompact", None),
        (&CLAUDE, "SomethingNew", None),
        (&CODEX, "PermissionRequest", Some(Attention)),
        (&CODEX, "Stop", Some(Done)),
        (&CODEX, "Interrupt", Some(Idle)),
        (&CODEX, "Notification", None),
        (&CODEX, "PostToolUseFailure", None),
        (&COPILOT, "PostToolUse", Some(Running)),
        (&COPILOT, "PostToolUseFailure", Some(Running)),
        (&GEMINI, "BeforeAgent", Some(Running)),
        (&GEMINI, "BeforeTool", Some(Running)),
        (&GEMINI, "AfterAgent", Some(Done)),
        (&GEMINI, "Notification", Some(Attention)),
        (&GEMINI, "Stop", None),
        (&GEMINI, "SessionEnd", Some(Idle)),
    ];
    for (integration, event, state_wanted) in expected {
        assert_eq!(
            state(integration, event),
            state_wanted,
            "{} {event}",
            integration.id
        );
    }
    assert_eq!(
        state_in_mode(&CLAUDE, "Elicitation", Some("auto")),
        Some(Attention)
    );
}

#[test]
fn codex_only_waits_in_a_mode_that_stops_for_the_user() {
    let request = |mode| state_in_mode(&CODEX, "PermissionRequest", mode);
    assert_eq!(request(Some("default")), Some(Attention));
    assert_eq!(request(Some("acceptEdits")), Some(Attention));
    assert_eq!(request(Some("dontAsk")), None);
    assert_eq!(request(Some("bypassPermissions")), None);
    assert_eq!(request(None), Some(Attention));
    assert_eq!(request(Some("a-mode-from-a-later-codex")), Some(Attention));
    assert_eq!(state_in_mode(&CODEX, "Stop", Some("dontAsk")), Some(Done));
}

#[test]
fn claude_only_waits_on_a_request_in_a_mode_that_stops_for_the_user() {
    let request = |mode| state_in_mode(&CLAUDE, "PermissionRequest", Some(mode));
    assert_eq!(request("default"), Some(Attention));
    assert_eq!(request("plan"), Some(Attention));
    assert_eq!(request("bypassPermissions"), None);
    assert_eq!(request("dontAsk"), None);
    assert_eq!(
        state_in_mode(&CLAUDE, "Notification", Some("auto")),
        Some(Attention)
    );
}

#[test]
fn claudes_request_in_auto_mode_moves_the_dot_silently() {
    let report = CLAUDE
        .report(
            &with_mode("PermissionRequest", Some("auto")),
            &HookContext::default(),
        )
        .unwrap();
    assert_eq!(report.state, Attention);
    assert_eq!(report.is_silent, Some(true));
}

#[test]
fn claudes_notification_says_it_may_only_announce_a_prompt_its_request_raised() {
    let announces = |event: &str| {
        CLAUDE
            .report(
                &with_type(event, Some("permission_prompt")),
                &HookContext::default(),
            )
            .unwrap()
            .announces_raised_prompt
    };
    assert_eq!(announces("Notification"), Some(true));
    assert_eq!(announces("PermissionRequest"), None);
}

#[test]
fn claude_asks_twice_for_one_prompt_and_only_one_of_them_is_heard() {
    let request = CLAUDE
        .event_for(&AgentHookPayload::named("PermissionRequest"))
        .unwrap();
    let notification = CLAUDE
        .event_for(&AgentHookPayload::named("Notification"))
        .unwrap();
    assert_eq!(request.state, notification.state);
    assert!(request.is_silent);
    assert!(!notification.is_silent);
    let silent: Vec<&str> = CLAUDE
        .events
        .iter()
        .filter(|it| it.is_silent)
        .map(|it| it.name)
        .collect();
    assert_eq!(silent, ["PermissionRequest", "Elicitation"]);
    assert!(integrations().all(|integration| {
        integration
            .events
            .iter()
            .filter(|it| it.is_silent)
            .all(|it| it.state == Attention)
    }));
}

#[test]
fn codexs_request_is_its_only_word_of_a_prompt_so_it_raises_the_banner() {
    let request = CODEX
        .event_for(&with_mode("PermissionRequest", Some("default")))
        .unwrap();
    assert!(!request.is_silent);
    for integration in integrations().filter(|it| it.events.iter().any(|it| it.is_silent)) {
        assert!(
            integration
                .events
                .iter()
                .any(|it| !it.is_silent && it.state == Attention),
            "{} silences a prompt nothing else announces",
            integration.id
        );
    }
}

#[test]
fn claude_asks_twice_for_an_mcp_servers_question_and_hears_the_answer() {
    let elicitation = CLAUDE
        .event_for(&AgentHookPayload::named("Elicitation"))
        .unwrap();
    let notification = CLAUDE
        .event_for(&with_type("Notification", Some("elicitation_dialog")))
        .unwrap();
    assert!(elicitation.is_silent);
    assert!(!notification.is_silent);
    assert_eq!(elicitation.state, notification.state);
    assert_eq!(state(&CLAUDE, "ElicitationResult"), Some(Running));
}

#[test]
fn claude_only_waits_on_a_notification_that_asks_something() {
    let notified = |kind: Option<&str>| {
        CLAUDE
            .event_for(&with_type("Notification", kind))
            .map(|it| it.state)
    };
    for asking in [
        "permission_prompt",
        "worker_permission_prompt",
        "elicitation_dialog",
        "agent_needs_input",
        "quota_auto_resume_stale",
        "quota_auto_resume_disabled",
        "plan_approval_prompt",
    ] {
        assert_eq!(notified(Some(asking)), Some(Attention), "{asking}");
    }
    for announcement in [
        "idle_prompt",
        "agent_completed",
        "auth_success",
        "quota_auto_resume_fired",
        "computer_use_enter",
        "computer_use_exit",
        "elicitation_complete",
        "elicitation_response",
        "push_notification",
        "plugin_notification",
        "model_refusal_fallback",
    ] {
        assert_eq!(notified(Some(announcement)), None, "{announcement}");
    }
    assert_eq!(notified(None), Some(Attention));
    assert_eq!(
        CLAUDE
            .event_for(&with_type("Stop", Some("idle_prompt")))
            .map(|it| it.state),
        Some(Done)
    );
    assert!(
        CLAUDE
            .events
            .iter()
            .all(|it| it.state == Attention || it.ignored_notification_types.is_empty())
    );
    assert!(integrations().filter(|it| it.id != CLAUDE.id).all(|it| {
        it.events
            .iter()
            .all(|it| it.ignored_notification_types.is_empty())
    }));
}

#[test]
fn copilot_is_asked_by_one_name_and_reports_by_another() {
    let event = COPILOT
        .events
        .iter()
        .find(|it| it.state == Attention)
        .unwrap();
    assert_eq!(event.name, "notification");
    assert_eq!(event.reported_name, "Notification");
    assert_eq!(state(&COPILOT, "Notification"), Some(Attention));
    assert_eq!(state(&COPILOT, "notification"), None);
    assert_eq!(state(&COPILOT, "Stop"), Some(Done));
}

#[test]
fn copilot_asks_only_for_the_notifications_that_are_questions() {
    let event = COPILOT
        .events
        .iter()
        .find(|it| it.state == Attention)
        .unwrap();
    assert_eq!(event.matcher, Some("permission_prompt|elicitation_dialog"));
    assert!(
        COPILOT
            .events
            .iter()
            .all(|it| it.state == Attention || it.matcher.is_none())
    );
    assert!(GEMINI.events.iter().all(|it| it.matcher.is_none()));
}

#[test]
fn codex_names_a_subagent_as_claude_does() {
    assert_eq!(
        named(&CODEX, "SubagentStart").subagent_phase,
        Some(WorkerPhase::Started)
    );
    assert_eq!(
        named(&CODEX, "SubagentStop").subagent_phase,
        Some(WorkerPhase::Ended)
    );
    let in_codex = payload(
        r#"{"hook_event_name":"PreToolUse","agent_id":"t2","agent_type":"worker","tool_name":"shell"}"#,
    );
    assert_eq!(
        CODEX.event_for(&in_codex).unwrap().worker_change(&in_codex),
        Some(typed("t2", WorkerPhase::Working, "worker"))
    );
    assert!(GEMINI.events.iter().all(|it| it.subagent_phase.is_none()));
}

#[test]
fn copilot_names_a_subagent_by_its_conversation() {
    let transcript = copilot_transcript();
    let child_stop = payload(&format!(
        r#"{{"hook_event_name":"Stop","session_id":"{COPILOT_CHILD}","cwd":"/w","transcript_path":"{transcript}","stop_reason":"end_turn"}}"#
    ));
    assert!(COPILOT.event_for(&child_stop).is_none());
    let own_stop = payload(&format!(
        r#"{{"hook_event_name":"Stop","session_id":"{COPILOT_PARENT}","cwd":"/w","transcript_path":"{transcript}","stop_reason":"end_turn"}}"#
    ));
    assert_eq!(COPILOT.event_for(&own_stop).map(|it| it.state), Some(Done));
    let file_named_for_itself = payload(&format!(
        r#"{{"hook_event_name":"Stop","session_id":"{COPILOT_PARENT}","transcript_path":"/Users/dev/.copilot/session-state/{COPILOT_PARENT}.jsonl"}}"#
    ));
    assert_eq!(
        COPILOT.event_for(&file_named_for_itself).map(|it| it.state),
        Some(Done)
    );
    assert_eq!(CLAUDE.event_for(&child_stop).map(|it| it.state), Some(Done));

    let child_tool = payload(&format!(
        r#"{{"hook_event_name":"PreToolUse","session_id":"{COPILOT_CHILD}","cwd":"/w","tool_name":"Bash"}}"#
    ));
    let context = HookContext::default();
    assert_eq!(
        COPILOT
            .report(&child_tool, &context)
            .unwrap()
            .conversation_id
            .as_deref(),
        Some(COPILOT_CHILD)
    );
    assert_eq!(
        CLAUDE
            .report(&child_tool, &context)
            .unwrap()
            .conversation_id,
        None
    );

    let end = payload(&format!(
        r#"{{"hook_event_name":"SubagentStop","session_id":"{COPILOT_PARENT}","cwd":"/w","transcript_path":"{transcript}","agent_id":"{COPILOT_CHILD}","agent_type":"general-purpose","agent_name":"general-purpose","stop_reason":"end_turn"}}"#
    ));
    assert_eq!(
        COPILOT.event_for(&end).unwrap().worker_change(&end),
        Some(typed(COPILOT_CHILD, WorkerPhase::Ended, "general-purpose"))
    );
    assert!(!COPILOT.events.iter().any(|it| it.name == "SubagentStart"));
}
