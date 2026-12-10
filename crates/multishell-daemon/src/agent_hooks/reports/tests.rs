mod events;

use std::cell::Cell;
use std::path::Path;

use multishell_test_support::scratch::scratch_dir;

use super::*;
use crate::agent_hooks::catalogue::{CLAUDE, CODEX, COPILOT, GEMINI};

fn payload(json: &str) -> AgentHookPayload {
    AgentHookPayload::parse(json.as_bytes()).unwrap()
}

fn report(integration: &AgentHookIntegration, json: &str) -> Option<SessionStateReport> {
    integration.report(&payload(json), &HookContext::default())
}

fn worker(id: &str, phase: WorkerPhase) -> WorkerReport {
    WorkerReport::new(id, phase)
}

fn typed(id: &str, phase: WorkerPhase, kind: &str) -> WorkerReport {
    WorkerReport {
        kind: Some(kind.to_owned()),
        ..worker(id, phase)
    }
}

fn shell(id: &str, phase: WorkerPhase) -> WorkerReport {
    WorkerReport {
        is_background_shell: Some(true),
        ..worker(id, phase)
    }
}

fn path_text(path: &Path) -> String {
    path.display().to_string()
}

#[test]
fn claudes_stop_says_a_turn_follows_where_its_transcript_has_a_notice_queued() {
    let directory = scratch_dir("hooks");
    let transcript = directory.path().join("session.jsonl");
    std::fs::write(
        &transcript,
        r#"{"type":"queue-operation","operation":"enqueue","timestamp":"2026-09-30T10:00:05.000Z","content":"<task-notification><task-id>a1</task-id>"}"#,
    )
    .unwrap();
    let follows = |integration: &AgentHookIntegration, event: &str| {
        let json = format!(
            r#"{{"hook_event_name":"{event}","transcript_path":"{}"}}"#,
            path_text(&transcript)
        );
        report(integration, &json)?.turn_follows
    };
    assert_eq!(follows(&CLAUDE, "Stop"), Some(true));
    assert_eq!(follows(&CLAUDE, "PreToolUse"), None);
    assert_eq!(follows(&CODEX, "Stop"), None);
}

#[test]
fn a_report_carries_the_conversation_the_pane_resumes() {
    let main = r#"{"hook_event_name":"UserPromptSubmit","session_id":"conv-1"}"#;
    for integration in [&CLAUDE, &CODEX] {
        assert_eq!(
            report(integration, main)
                .unwrap()
                .resumable_conversation_id
                .as_deref(),
            Some("conv-1")
        );
    }
}

#[test]
fn geminis_conversation_is_resumable_though_its_transcript_is_not_named_for_it() {
    let id = "0cb916d2-4a1e-4b9f-9c1d-6f2e1a3b5c7d";
    let json = format!(
        r#"{{"hook_event_name":"BeforeAgent","session_id":"{id}","transcript_path":"/u/.gemini/tmp/p/chats/session-2026-11-11T09-00-0cb916d2.jsonl"}}"#
    );
    assert_eq!(
        report(&GEMINI, &json)
            .unwrap()
            .resumable_conversation_id
            .as_deref(),
        Some(id)
    );
}

#[test]
fn a_start_an_ending_or_a_subagents_event_names_no_conversation_to_resume() {
    let resumable = |json: &str| report(&CLAUDE, json)?.resumable_conversation_id;
    assert_eq!(
        resumable(r#"{"hook_event_name":"UserPromptSubmit","session_id":"new"}"#).as_deref(),
        Some("new")
    );
    assert_eq!(
        resumable(r#"{"hook_event_name":"SessionStart","session_id":"unwritten"}"#),
        None
    );
    assert_eq!(
        resumable(r#"{"hook_event_name":"SessionEnd","session_id":"old"}"#),
        None
    );
    assert_eq!(
        resumable(r#"{"hook_event_name":"PreToolUse","session_id":"main","agent_id":"sub"}"#),
        None
    );
}

#[test]
fn claudes_permission_notification_for_a_question_is_marked_as_one() {
    let directory = scratch_dir("hooks");
    let transcript = directory.path().join("session.jsonl");
    let report_after = |tool: &str, is_answered: bool, integration: &AgentHookIntegration| {
        let mut lines = vec![format!(
            r#"{{"type":"assistant","message":{{"content":[{{"type":"tool_use","id":"t1","name":"{tool}"}}]}}}}"#
        )];
        if is_answered {
            lines.push(
                r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1"}]}}"#
                    .to_owned(),
            );
        }
        std::fs::write(&transcript, lines.join("\n")).unwrap();
        let json = format!(
            r#"{{"hook_event_name":"Notification","message":"Claude needs your permission","notification_type":"permission_prompt","transcript_path":"{}"}}"#,
            path_text(&transcript)
        );
        report(integration, &json).unwrap()
    };
    let question = report_after("AskUserQuestion", false, &CLAUDE);
    assert_eq!(question.asks_question, Some(true));
    assert_eq!(
        question.message.as_deref(),
        Some("Claude needs your permission")
    );
    assert_eq!(report_after("Bash", false, &CLAUDE).asks_question, None);
    assert_eq!(
        report_after("AskUserQuestion", true, &CLAUDE).asks_question,
        None
    );
    assert_eq!(
        report_after("AskUserQuestion", false, &COPILOT).asks_question,
        None
    );
}

#[test]
fn a_claude_workers_tool_call_carries_its_parent_and_name_from_beside_the_transcript() {
    let directory = scratch_dir("hooks");
    let transcript = directory.path().join("session.jsonl");
    let subagents = directory.path().join("session/subagents");
    std::fs::create_dir_all(&subagents).unwrap();
    std::fs::write(
        subagents.join("agent-a1.meta.json"),
        r#"{"agentType":"general-purpose","description":"Efficiency angle","name":"reuse","parentAgentId":"a0","spawnDepth":2}"#,
    )
    .unwrap();
    let worker_at = |event: &str, id: &str, integration: &AgentHookIntegration| {
        let json = format!(
            r#"{{"hook_event_name":"{event}","agent_id":"{id}","agent_type":"general-purpose","transcript_path":"{}"}}"#,
            path_text(&transcript)
        );
        report(integration, &json)?.worker
    };
    assert_eq!(
        worker_at("PreToolUse", "a1", &CLAUDE),
        Some(WorkerReport {
            parent_id: Some("a0".to_owned()),
            name: Some("reuse".to_owned()),
            description: Some("Efficiency angle".to_owned()),
            ..typed("a1", WorkerPhase::Working, "general-purpose")
        })
    );
    assert_eq!(
        worker_at("SubagentStop", "a1", &CLAUDE).unwrap().parent_id,
        None
    );
    assert_eq!(
        worker_at("PreToolUse", "a2", &CLAUDE).unwrap().description,
        None
    );
    assert_eq!(
        worker_at("SubagentStart", "a1", &CLAUDE).unwrap().phase,
        WorkerPhase::Working
    );
    assert_eq!(
        worker_at("SubagentStart", "a2", &CLAUDE).unwrap().phase,
        WorkerPhase::Started
    );
    assert_eq!(
        worker_at("PreToolUse", "a1", &CODEX).unwrap().parent_id,
        None
    );
}

#[test]
fn a_claude_worker_still_listed_at_its_own_stop_is_paused_and_the_stop_says_what_is_out() {
    let stop = |tasks: &[(&str, &str)], integration: &AgentHookIntegration| {
        let listed: Vec<String> = tasks
            .iter()
            .map(|(id, kind)| format!(r#"{{"id":"{id}","type":"{kind}","status":"running"}}"#))
            .collect();
        let json = format!(
            r#"{{"hook_event_name":"SubagentStop","agent_id":"a0","agent_type":"general-purpose","background_tasks":[{}]}}"#,
            listed.join(",")
        );
        report(integration, &json).unwrap()
    };
    let paused = stop(&[("a0", "subagent"), ("b1", "shell")], &CLAUDE);
    assert_eq!(
        paused.worker,
        Some(WorkerReport {
            is_paused: Some(true),
            ..typed("a0", WorkerPhase::Working, "general-purpose")
        })
    );
    assert_eq!(
        paused.workers_out,
        Some(vec![
            typed("a0", WorkerPhase::Working, "subagent"),
            shell("b1", WorkerPhase::Working),
        ])
    );
    let phase =
        |tasks: &[(&str, &str)], integration| stop(tasks, integration).worker.unwrap().phase;
    assert_eq!(phase(&[("a1", "subagent")], &CLAUDE), WorkerPhase::Ended);
    assert_eq!(phase(&[("a0", "monitor")], &CLAUDE), WorkerPhase::Ended);
    assert_eq!(stop(&[], &CLAUDE).workers_out, Some(vec![]));
    assert_eq!(phase(&[("a0", "subagent")], &CODEX), WorkerPhase::Ended);
}

#[test]
fn a_background_claude_worker_its_own_stop_leaves_out_has_failed() {
    let directory = scratch_dir("hooks");
    let transcript = directory.path().join("session.jsonl");
    let subagents = directory.path().join("session/subagents");
    std::fs::create_dir_all(&subagents).unwrap();
    std::fs::write(
        subagents.join("agent-a0.meta.json"),
        r#"{"description":"Sleep","requestShape":"background"}"#,
    )
    .unwrap();
    std::fs::write(
        subagents.join("agent-a1.meta.json"),
        r#"{"description":"Look","requestShape":"foreground"}"#,
    )
    .unwrap();
    let end = |id: &str, listing: Option<&str>| {
        let list = listing.map_or(String::new(), |it| format!(r#","background_tasks":{it}"#));
        let json = format!(
            r#"{{"hook_event_name":"SubagentStop","agent_id":"{id}","transcript_path":"{}"{list}}}"#,
            path_text(&transcript)
        );
        report(&CLAUDE, &json).unwrap().worker.unwrap()
    };
    assert_eq!(
        end("a0", Some("[]")),
        WorkerReport {
            has_failed: Some(true),
            ..worker("a0", WorkerPhase::Ended)
        }
    );
    assert_eq!(end("a1", Some("[]")).has_failed, None);
    assert_eq!(end("a0", None).has_failed, None);
}

#[test]
fn claudes_tool_result_names_the_worker_or_shell_it_launched_in_the_background() {
    let launched = |tool: &str,
                    input: &str,
                    response: &str,
                    inside: Option<&str>,
                    integration: &AgentHookIntegration| {
        let worker = inside.map_or(String::new(), |id| {
            format!(r#""agent_id":"{id}","agent_type":"general-purpose","#)
        });
        let json = format!(
            r#"{{"hook_event_name":"PostToolUse",{worker}"tool_name":"{tool}","tool_input":{input},"tool_response":{response}}}"#
        );
        report(integration, &json).unwrap().launched
    };
    let agent_input = r#"{"subagent_type":"Explore","name":"scout","description":"Map the hooks"}"#;
    let async_launch = r#"{"isAsync":true,"status":"async_launched","agentId":"a1","description":"Map the hooks"}"#;
    assert_eq!(
        launched("Agent", agent_input, async_launch, Some("a0"), &CLAUDE),
        Some(WorkerReport {
            parent_id: Some("a0".to_owned()),
            name: Some("scout".to_owned()),
            description: Some("Map the hooks".to_owned()),
            ..typed("a1", WorkerPhase::Started, "Explore")
        })
    );
    assert_eq!(
        launched("Agent", agent_input, async_launch, None, &CLAUDE)
            .unwrap()
            .parent_id,
        None
    );
    assert_eq!(
        launched(
            "Bash",
            r#"{"command":"sleep 30"}"#,
            r#"{"backgroundTaskId":"b1"}"#,
            Some("a0"),
            &CLAUDE
        ),
        Some(WorkerReport {
            parent_id: Some("a0".to_owned()),
            ..shell("b1", WorkerPhase::Started)
        })
    );
    assert_eq!(
        launched(
            "Agent",
            agent_input,
            r#"{"status":"completed","agentId":"a1"}"#,
            Some("a0"),
            &CLAUDE
        ),
        None
    );
    assert_eq!(
        launched("Agent", agent_input, async_launch, Some("a0"), &CODEX),
        None
    );
}

#[test]
fn claudes_task_stop_result_names_the_task_it_killed() {
    let killed = |response: &str, integration: &AgentHookIntegration| {
        let json = format!(
            r#"{{"hook_event_name":"PostToolUse","tool_name":"TaskStop","tool_input":{{"task_id":"a0"}},"tool_response":{response}}}"#
        );
        report(integration, &json).unwrap().killed_task_id
    };
    let stopped = r#"{"message":"Successfully stopped task: a0 (x)","task_id":"a0","task_type":"local_agent"}"#;
    assert_eq!(killed(stopped, &CLAUDE).as_deref(), Some("a0"));
    assert_eq!(killed(r#"{"message":"not running"}"#, &CLAUDE), None);
    assert_eq!(killed(stopped, &CODEX), None);
}

#[test]
fn an_agent_that_wakes_for_its_workers_says_so_at_its_stop() {
    let resumes = |integration: &AgentHookIntegration| {
        integration
            .report(&AgentHookPayload::named("Stop"), &HookContext::default())?
            .resumes_after_workers
    };
    assert_eq!(resumes(&CLAUDE), Some(true));
    assert_eq!(resumes(&COPILOT), Some(true));
    assert_eq!(resumes(&CODEX), None);
}

#[test]
fn claudes_stop_lists_what_is_out_shells_included() {
    let stop = |tasks: &str| {
        let walked = Cell::new(false);
        let find = |_: &str| {
            walked.set(true);
            Some(vec![500])
        };
        let context = HookContext {
            pid: Some(7),
            find_background_shells: Some(&find),
            ..HookContext::default()
        };
        let json = format!(r#"{{"hook_event_name":"Stop","background_tasks":{tasks}}}"#);
        let report = CLAUDE.report(&payload(&json), &context).unwrap();
        (report, walked.get())
    };
    let subagent = r#"{"id":"a1","type":"subagent","status":"running","description":"d","agent_type":"Explore"}"#;
    let monitor = r#"{"id":"m1","type":"monitor","status":"running","description":"d"}"#;
    let shell_task =
        r#"{"id":"b1","type":"shell","status":"running","description":"d","command":"x"}"#;
    let dream = r#"{"id":"d1","type":"dream","status":"running","description":"dreaming"}"#;
    let cloud = r#"{"id":"r1","type":"cloud session","status":"running","description":"d"}"#;
    let scan = r#"{"id":"s1","type":"auto-mode scan","status":"running","description":"d"}"#;

    let (quiet, walked) = stop("[]");
    assert_eq!(quiet.workers_out, Some(vec![]));
    assert!(!walked);

    let (busy, walked) = stop(&format!(
        "[{subagent},{dream},{monitor},{scan},{cloud},{shell_task}]"
    ));
    assert_eq!(
        busy.workers_out,
        Some(vec![
            typed("a1", WorkerPhase::Working, "Explore"),
            typed("r1", WorkerPhase::Working, "cloud session"),
            shell("b1", WorkerPhase::Working),
        ])
    );
    assert!(!walked);
    assert_eq!(busy.background_shells, None);
}

#[test]
fn claudes_stop_counts_no_monitor_since_a_plugins_session_long_watch_lists_as_a_script_does() {
    let plugin_watch = r#"{"id":"b2","type":"monitor","status":"running","description":"d","command":"tail -f x"}"#;
    let json = format!(r#"{{"hook_event_name":"Stop","background_tasks":[{plugin_watch}]}}"#);
    assert_eq!(report(&CLAUDE, &json).unwrap().workers_out, Some(vec![]));
}

#[test]
fn geminis_stop_names_the_shells_its_marker_finds_and_another_event_walks_nothing() {
    let asked = Cell::new(None::<String>);
    let find = |marker: &str| {
        asked.set(Some(marker.to_owned()));
        Some(vec![500])
    };
    let context = HookContext {
        find_background_shells: Some(&find),
        ..HookContext::default()
    };
    let at = |event: &str| {
        GEMINI
            .report(&AgentHookPayload::named(event), &context)
            .unwrap()
    };
    assert_eq!(at("BeforeTool").background_shells, None);
    assert_eq!(asked.take(), None);
    assert_eq!(at("AfterAgent").background_shells, Some(vec![500]));
    assert_eq!(asked.take().as_deref(), Some("/gemini-shell-"));
}

#[test]
fn the_pane_its_directory_and_pid_come_from_the_helper_and_a_payloads_directory_wins() {
    let context = HookContext {
        session: Some(Uuid::nil()),
        working_directory: Some("/pane".to_owned()),
        pid: Some(42),
        ..HookContext::default()
    };
    let without = CLAUDE
        .report(&AgentHookPayload::named("Stop"), &context)
        .unwrap();
    assert_eq!(without.session, Some(Uuid::nil()));
    assert_eq!(without.working_directory.as_deref(), Some("/pane"));
    assert_eq!(without.pid, Some(42));
    assert_eq!(without.agent_id.as_deref(), Some("claude"));
    let with = CLAUDE
        .report(
            &payload(r#"{"hook_event_name":"Stop","cwd":"/w/repo"}"#),
            &context,
        )
        .unwrap();
    assert_eq!(with.working_directory.as_deref(), Some("/w/repo"));
}
