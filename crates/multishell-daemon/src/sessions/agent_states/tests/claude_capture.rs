use std::collections::{HashMap, HashSet};
use std::fs;

use serde_json::Value;
use tempfile::TempDir;

use super::super::worker::Worker;
use super::*;
use crate::agent_hooks::{self, AgentHookPayload, HookContext};

/// Claude Code's hooks from captured runs, trimmed to the fields read, and
/// each worker's `meta.json`; see Docs/develop/tests/conventions.md.
const FAN_OUT: &str = include_str!("claude_hook_captures/fan-out.jsonl");
const KILLS_AND_CHAINS: &str = include_str!("claude_hook_captures/kills-and-chains.jsonl");
const KILLED_PARENT: &str = include_str!("claude_hook_captures/killed-parent.jsonl");
const KILLED_MIDDLE: &str = include_str!("claude_hook_captures/killed-middle.jsonl");
const MAIN_INTERRUPTED: &str = include_str!("claude_hook_captures/main-interrupted.jsonl");
const CTRL_C_ENDS_BACKGROUND_WORK: &str =
    include_str!("claude_hook_captures/ctrl-c-ends-background-work.jsonl");
const CLEAR_WITH_WORKER_OUT: &str =
    include_str!("claude_hook_captures/clear-with-worker-out.jsonl");
const INTERRUPT_AND_MOVE_TO_BACKGROUND: &str =
    include_str!("claude_hook_captures/interrupt-and-move-to-background.jsonl");
const BACKGROUND_SHELLS_END: &str =
    include_str!("claude_hook_captures/background-shells-end.jsonl");
const WORKER_METADATA: &str = include_str!("claude_hook_captures/worker-metadata.json");

const PROGRAM_PID: i32 = 42;

fn payloads(capture: &str) -> Vec<&str> {
    capture.lines().filter(|line| !line.is_empty()).collect()
}

/// The hooks alone, as a pane no OSC 7501 report holds reads them.
fn hooks(capture: &str) -> Vec<&str> {
    payloads(capture)
        .into_iter()
        .filter(|line| !line.contains("osc7501"))
        .collect()
}

fn captured(capture: &str, under_program_hold: bool) -> Vec<&str> {
    if under_program_hold {
        payloads(capture)
    } else {
        hooks(capture)
    }
}

fn position(payloads: &[&str], needles: &[&str]) -> usize {
    payloads
        .iter()
        .position(|line| needles.iter().all(|needle| line.contains(needle)))
        .unwrap_or_else(|| panic!("no payload holds {needles:?}"))
}

fn last_position(payloads: &[&str], needle: &str) -> usize {
    payloads
        .iter()
        .rposition(|line| line.contains(needle))
        .unwrap_or_else(|| panic!("no payload holds {needle}"))
}

fn handed_back(id: &str) -> [String; 3] {
    [
        r#""hook_event_name":"PostToolUse""#.to_owned(),
        format!(r#""agent_id":"{id}""#),
        r#""tool_name":"SubagentHandback""#.to_owned(),
    ]
}

fn handed_back_at(payloads: &[&str], id: &str) -> usize {
    let needles = handed_back(id);
    let needles: Vec<&str> = needles.iter().map(String::as_str).collect();
    position(payloads, &needles)
}

fn label(worker: &Worker) -> String {
    worker
        .description
        .clone()
        .unwrap_or_else(|| worker.id.clone())
}

/// Each worker after its parent, siblings in the order heard; one whose
/// parent is not out is drawn at the top, as the app's roster draws them.
fn nested(workers: &[Worker]) -> Vec<(&Worker, usize)> {
    let ids: HashSet<&str> = workers.iter().map(|worker| worker.id.as_str()).collect();
    let has_parent_on_roster = |worker: &Worker| {
        worker
            .parent_id
            .as_deref()
            .is_some_and(|parent| ids.contains(parent))
    };
    let mut placed = HashSet::new();
    let mut ordered = Vec::new();
    fn place<'a>(
        worker: &'a Worker,
        depth: usize,
        workers: &'a [Worker],
        placed: &mut HashSet<&'a str>,
        ordered: &mut Vec<(&'a Worker, usize)>,
    ) {
        if !placed.insert(worker.id.as_str()) {
            return;
        }
        ordered.push((worker, depth));
        for child in workers
            .iter()
            .filter(|child| child.parent_id.as_deref() == Some(worker.id.as_str()))
        {
            place(child, depth + 1, workers, placed, ordered);
        }
    }
    for root in workers
        .iter()
        .filter(|worker| !has_parent_on_roster(worker))
    {
        place(root, 0, workers, &mut placed, &mut ordered);
    }
    for leftover in workers {
        place(leftover, 0, workers, &mut placed, &mut ordered);
    }
    ordered
}

fn program_state(word: &str) -> ProgramState {
    match word {
        "idle" => ProgramState::Idle,
        "working" => ProgramState::Working,
        "done" => ProgramState::Done,
        "blocked" => ProgramState::Blocked,
        "failed" => ProgramState::Failed,
        "clear" => ProgramState::Clear,
        _ => panic!("no program state {word}"),
    }
}

fn blocked_reason(word: &str) -> BlockedReason {
    match word {
        "permission" => BlockedReason::Permission,
        "question" => BlockedReason::Question,
        "auth" => BlockedReason::Auth,
        _ => panic!("no blocked reason {word}"),
    }
}

struct ClaudeHookReplay {
    directory: TempDir,
    states: AgentState,
    last_listed: HashSet<String>,
    launcher_by_worker: HashMap<String, String>,
    started_workers: HashSet<String>,
    metadata: HashMap<String, String>,
    notes: Vec<Note>,
}

impl ClaudeHookReplay {
    fn new() -> ClaudeHookReplay {
        let directory = TempDir::new().unwrap();
        fs::create_dir_all(directory.path().join("session/subagents")).unwrap();
        let Value::Object(objects) = serde_json::from_str(WORKER_METADATA).unwrap() else {
            panic!("worker metadata is not an object");
        };
        let metadata = objects
            .into_iter()
            .map(|(id, object)| (id, object.to_string()))
            .collect();
        ClaudeHookReplay {
            directory,
            states: AgentState::of_session(),
            last_listed: HashSet::new(),
            launcher_by_worker: HashMap::new(),
            started_workers: HashSet::new(),
            metadata,
            notes: Vec::new(),
        }
    }

    fn under_program_hold() -> ClaudeHookReplay {
        let mut replay = ClaudeHookReplay::new();
        let working = ProgramStatus {
            app: Some("claude-code".to_owned()),
            ..ProgramStatus::new(ProgramState::Working)
        };
        replay
            .states
            .apply_program_status(&working, Some(PROGRAM_PID), false, at(0.0));
        replay
    }

    fn workers(&self) -> &[Worker] {
        &self.states.entry.roster.workers
    }

    fn worker_ids(&self) -> HashSet<String> {
        self.workers()
            .iter()
            .map(|worker| worker.id.clone())
            .collect()
    }

    /// Claude writes a worker's metadata just after its first start. A line
    /// holding `osc7501` is a report Claude wrote to its terminal instead.
    fn feed(&mut self, line: &str) {
        let transcript = self.directory.path().join("session.jsonl");
        let json = line.replace("TRANSCRIPT", transcript.to_str().unwrap());
        let object: Value = serde_json::from_str(&json).unwrap();
        if let Some(fields) = object.get("osc7501") {
            self.feed_program_status(fields);
            return;
        }
        let payload = AgentHookPayload::parse(json.as_bytes()).expect("a hook payload");
        let claude = agent_hooks::integration("claude").unwrap();
        let agent_id = object.get("agent_id").and_then(Value::as_str);
        if let Some(report) = claude.report(&payload, &HookContext::default()) {
            if let (Some(launched), Some(launcher)) = (&report.launched, agent_id) {
                self.launcher_by_worker
                    .insert(launched.id.clone(), launcher.to_owned());
            }
            if let Some(out) = &report.workers_out {
                self.last_listed = out.iter().map(|worker| worker.id.clone()).collect();
            }
            if let Some(note) = self.states.apply_report(&report, None, false) {
                self.notes.push(note);
            }
        }
        let is_start =
            object.get("hook_event_name").and_then(Value::as_str) == Some("SubagentStart");
        if let (true, Some(id)) = (is_start, agent_id)
            && self.started_workers.insert(id.to_owned())
            && let Some(metadata) = self.metadata.get(id)
        {
            let file = format!("session/subagents/agent-{id}.meta.json");
            fs::write(self.directory.path().join(file), metadata).unwrap();
        }
    }

    fn feed_program_status(&mut self, fields: &Value) {
        let field = |key: &str| fields.get(key).and_then(Value::as_str);
        let status = ProgramStatus {
            state: program_state(field("state").expect("a state")),
            blocked_reason: field("kind").map(blocked_reason),
            record_id: field("id").map(str::to_owned),
            app: field("app").map(str::to_owned),
            message: None,
        };
        if let Some(note) =
            self.states
                .apply_program_status(&status, Some(PROGRAM_PID), false, at(0.0))
        {
            self.notes.push(note);
        }
    }

    fn assert_listed_workers_on_roster(&self, index: usize) {
        let on_roster = self.worker_ids();
        let missing: Vec<&String> = self.last_listed.difference(&on_roster).collect();
        assert!(
            missing.is_empty(),
            "event {index}: listed but missing {missing:?}"
        );
    }

    fn drawn_workers(&self) -> Vec<String> {
        nested(self.workers())
            .into_iter()
            .map(|(worker, depth)| format!("{}{}", "  ".repeat(depth), label(worker)))
            .collect()
    }
}

#[test]
fn a_claude_worker_compacting_mid_turn_leaves_the_pane_working_and_the_worker_out() {
    for under_program_hold in [false, true] {
        let mut replay = if under_program_hold {
            ClaudeHookReplay::under_program_hold()
        } else {
            ClaudeHookReplay::new()
        };
        for line in [
            r#"{"hook_event_name":"UserPromptSubmit","session_id":"s1"}"#,
            r#"{"hook_event_name":"SubagentStart","agent_id":"a1","agent_type":"Explore"}"#,
            r#"{"hook_event_name":"PreToolUse","agent_id":"a1","agent_type":"Explore"}"#,
            r#"{"hook_event_name":"SessionStart","source":"compact","agent_id":"a1","agent_type":"Explore"}"#,
        ] {
            replay.feed(line);
        }
        assert_eq!(
            replay.states.state(),
            Some(Running),
            "held: {under_program_hold}"
        );
        assert_eq!(
            replay.states.workers_out(),
            ["a1"],
            "held: {under_program_hold}"
        );
    }
}

#[test]
fn claudes_captured_fan_out_never_drops_listed_work_or_loses_a_launcher() {
    let mut replay = ClaudeHookReplay::new();
    for (index, line) in payloads(FAN_OUT).into_iter().enumerate() {
        replay.feed(line);
        let on_roster: HashMap<&str, &Worker> = replay
            .workers()
            .iter()
            .map(|worker| (worker.id.as_str(), worker))
            .collect();
        replay.assert_listed_workers_on_roster(index);
        for (child, launcher) in &replay.launcher_by_worker {
            let (Some(worker), true) = (
                on_roster.get(child.as_str()),
                on_roster.contains_key(launcher.as_str()),
            ) else {
                continue;
            };
            assert_eq!(
                worker.parent_id.as_deref(),
                Some(launcher.as_str()),
                "event {index}: {child} not under {launcher}"
            );
        }
        assert!(
            replay
                .workers()
                .iter()
                .all(|worker| worker.occurrences == 1),
            "event {index}: a resume counted twice"
        );
        assert!(
            !replay.workers().iter().any(|worker| worker.has_failed),
            "event {index}: nothing here was killed"
        );
    }
    assert!(replay.states.workers_out().is_empty());
    assert_eq!(replay.states.state(), Some(Done));
}

#[test]
fn claudes_captured_kills_turn_only_the_killed_workers_and_their_shells_failed() {
    let mut replay = ClaudeHookReplay::new();
    let killed: HashSet<String> = ["paused-victim", "busy-victim", "b3udsevyd"]
        .map(str::to_owned)
        .into();
    let mut failed_seen = HashSet::new();
    let captured = payloads(KILLS_AND_CHAINS);
    let last_stop = last_position(&captured, r#""hook_event_name":"Stop""#);
    for (index, line) in captured[..=last_stop].iter().enumerate() {
        replay.feed(line);
        replay.assert_listed_workers_on_roster(index);
        for worker in replay.workers().iter().filter(|worker| worker.has_failed) {
            let name = label(worker);
            assert!(killed.contains(&name), "event {index}: {name} drawn failed");
            failed_seen.insert(name);
        }
    }
    assert_eq!(failed_seen, killed);
    assert_eq!(replay.states.state(), Some(Done));
    let left: HashSet<String> = replay.workers().iter().map(label).collect();
    assert_eq!(left, killed);
}

#[test]
fn claudes_captured_chain_stays_nested_under_parents_that_handed_back() {
    let mut replay = ClaudeHookReplay::new();
    let captured = payloads(KILLS_AND_CHAINS);
    let chain_three_launched = position(&captured, &["abb8e1ca3cb19e05f"]);
    for line in &captured[..=chain_three_launched + 1] {
        replay.feed(line);
    }
    let drawn = replay.drawn_workers();
    for expected in [
        "chain-1",
        "  chain-2",
        "    chain-3",
        "shell-leaver",
        "  b09wzp9ad",
    ] {
        assert!(
            drawn.iter().any(|line| line == expected),
            "{expected} not in {drawn:?}"
        );
    }
}

#[test]
fn claudes_captured_fan_out_draws_each_worker_under_its_launcher_mid_run() {
    let mut replay = ClaudeHookReplay::new();
    let captured = payloads(FAN_OUT);
    let first_phantom_stop = position(&captured, &["a54f52491c72bb5d4"]);
    for line in &captured[..=first_phantom_stop] {
        replay.feed(line);
    }
    assert_eq!(
        replay.drawn_workers(),
        [
            "short-parent",
            "  long-child",
            "outer",
            "  inner-2",
            "    b0fcq54hb",
            "  inner-1",
            "    bcdy37379",
            "victim",
            "b25al8j9c",
        ]
    );
}

#[test]
fn claudes_captured_task_stop_turns_the_parent_and_what_it_held_failed() {
    let mut replay = ClaudeHookReplay::new();
    let captured = payloads(KILLED_PARENT);
    let two_waits_handed_back = handed_back_at(&captured, "aac8aafe04779d061");
    let mut failed_seen = HashSet::new();
    for (index, line) in captured.into_iter().enumerate() {
        replay.feed(line);
        replay.assert_listed_workers_on_roster(index);
        if (10..=two_waits_handed_back).contains(&index) {
            assert!(
                replay.worker_ids().contains("aac8aafe04779d061"),
                "event {index}: two-waits missing"
            );
        }
        for worker in replay.workers().iter().filter(|worker| worker.has_failed) {
            if let Some(description) = &worker.description {
                failed_seen.insert(description.clone());
            }
        }
    }
    let expected: HashSet<String> = ["doomed-parent", "doomed-child", "two-waits"]
        .map(str::to_owned)
        .into();
    assert_eq!(failed_seen, expected);
}

#[test]
fn claudes_captured_mid_chain_kill_leaves_the_top_out_with_the_killed_under_it() {
    let mut replay = ClaudeHookReplay::new();
    let top = "aadf87884f3bd3b86";
    let captured = payloads(KILLED_MIDDLE);
    let top_handed_back = handed_back_at(&captured, top);
    let killed: HashSet<String> = ["middle", "leaf", "waiter", "list-victim"]
        .map(str::to_owned)
        .into();
    let mut failed_seen = HashSet::new();
    let mut middle_seen_under_top = false;
    for (index, line) in captured.into_iter().enumerate() {
        replay.feed(line);
        replay.assert_listed_workers_on_roster(index);
        if (8..=top_handed_back).contains(&index) {
            assert!(
                replay.worker_ids().contains(top),
                "event {index}: top missing"
            );
        }
        for worker in replay.workers().iter().filter(|worker| worker.has_failed) {
            let Some(name) = &worker.description else {
                continue;
            };
            assert!(killed.contains(name), "event {index}: {name} drawn failed");
            failed_seen.insert(name.clone());
        }
        let drawn = nested(replay.workers());
        let is_drawn_failed_at = |name: &str, level: usize| {
            drawn.iter().any(|(worker, depth)| {
                worker.description.as_deref() == Some(name) && *depth == level && worker.has_failed
            })
        };
        if is_drawn_failed_at("middle", 1) && is_drawn_failed_at("leaf", 2) {
            middle_seen_under_top = true;
        }
    }
    assert_eq!(failed_seen, killed);
    assert!(
        middle_seen_under_top,
        "the killed middle and leaf drawn failed under top"
    );
}

#[test]
fn claudes_captured_ctrl_c_at_the_prompt_ends_its_background_work_and_lands_done() {
    let mut replay = ClaudeHookReplay::new();
    let captured = payloads(CTRL_C_ENDS_BACKGROUND_WORK);
    let last_report = last_position(&captured, "osc7501");
    for line in &captured[..=last_report] {
        replay.feed(line);
    }
    assert_eq!(replay.states.state(), Some(Done));
    let still_out: Vec<&str> = replay
        .workers()
        .iter()
        .filter(|worker| !worker.has_failed)
        .map(|worker| worker.id.as_str())
        .collect();
    assert!(still_out.is_empty(), "{still_out:?} still out");
    let killed = replay
        .workers()
        .iter()
        .find(|worker| worker.id == "ab239669f04ede7ec");
    assert!(killed.is_some_and(|worker| worker.has_failed));
}

#[test]
fn claudes_captured_clear_keeps_the_background_agent_out_until_it_hands_back() {
    for under_program_hold in [false, true] {
        let mut replay = ClaudeHookReplay::new();
        let captured = captured(CLEAR_WITH_WORKER_OUT, under_program_hold);
        let cleared = position(&captured, &[r#""source":"clear""#]);
        let quit = last_position(&captured, r#""hook_event_name":"SessionEnd""#);
        for (index, line) in captured[..quit].iter().enumerate() {
            replay.feed(line);
            if index == cleared {
                assert_eq!(
                    replay.states.workers_out(),
                    ["a61b5b726c8c0c6e9"],
                    "held: {under_program_hold}"
                );
                assert_eq!(
                    replay.states.state(),
                    Some(Running),
                    "held: {under_program_hold}"
                );
            }
        }
        assert_eq!(
            replay.states.state(),
            Some(Done),
            "held: {under_program_hold}"
        );
        assert!(replay.workers().is_empty(), "held: {under_program_hold}");
    }
}

#[test]
fn claudes_captured_esc_idles_the_pane_and_moved_shells_end_in_done() {
    for under_program_hold in [false, true] {
        let mut replay = ClaudeHookReplay::new();
        let captured = captured(INTERRUPT_AND_MOVE_TO_BACKGROUND, under_program_hold);
        let interrupt = position(&captured, &[r#""Interrupt""#]);
        let quit = last_position(&captured, r#""hook_event_name":"SessionEnd""#);
        for (index, line) in captured[..quit].iter().enumerate() {
            replay.feed(line);
            replay.assert_listed_workers_on_roster(index);
            assert!(
                !replay.workers().iter().any(|worker| worker.has_failed),
                "held: {under_program_hold}, event {index}"
            );
            if index == interrupt {
                assert_eq!(replay.states.state(), None, "held: {under_program_hold}");
            }
        }
        assert_eq!(
            replay.states.state(),
            Some(Done),
            "held: {under_program_hold}"
        );
        assert!(replay.workers().is_empty(), "held: {under_program_hold}");
    }
}

#[test]
fn claudes_captured_background_shells_ending_leave_the_pane_done() {
    for under_program_hold in [false, true] {
        let mut replay = ClaudeHookReplay::new();
        let captured = captured(BACKGROUND_SHELLS_END, under_program_hold);
        let quit = last_position(&captured, r#""hook_event_name":"SessionEnd""#);
        for (index, line) in captured[..quit].iter().enumerate() {
            replay.feed(line);
            assert!(
                !replay.workers().iter().any(|worker| worker.has_failed),
                "held: {under_program_hold}, event {index}"
            );
        }
        assert_eq!(
            replay.states.state(),
            Some(Done),
            "held: {under_program_hold}"
        );
        assert!(replay.workers().is_empty(), "held: {under_program_hold}");
    }
}

#[test]
fn claudes_captured_background_shells_announce_only_the_turns_their_exits_wake() {
    for under_program_hold in [false, true] {
        let mut replay = ClaudeHookReplay::new();
        let captured = captured(BACKGROUND_SHELLS_END, under_program_hold);
        let quit = last_position(&captured, r#""hook_event_name":"SessionEnd""#);
        for line in &captured[..quit] {
            replay.feed(line);
        }
        let states: Vec<ReportedState> = replay.notes.iter().map(|note| note.state).collect();
        let dones = states.iter().filter(|state| **state == Done).count();
        assert_eq!(dones, 2, "held: {under_program_hold}, {states:?}");
    }
}

#[test]
fn claudes_captured_esc_on_the_agent_ends_no_worker_it_had_out() {
    let mut replay = ClaudeHookReplay::new();
    let captured = payloads(MAIN_INTERRUPTED);
    let worker_ids = [
        "a016787520450c970",
        "a502d28281e37813e",
        "a0ae5dc453dd75eb6",
        "a6d07f6e138030eec",
    ];
    let out_spans: Vec<(&str, usize, usize)> = worker_ids
        .into_iter()
        .map(|id| {
            let launch = position(&captured, &[&format!(r#""agentId":"{id}""#)]);
            (id, launch, handed_back_at(&captured, id))
        })
        .collect();
    for (index, line) in captured.into_iter().enumerate() {
        replay.feed(line);
        let on_roster = replay.worker_ids();
        replay.assert_listed_workers_on_roster(index);
        for (id, launch, hand_back) in &out_spans {
            if (*launch..=*hand_back).contains(&index) {
                assert!(on_roster.contains(*id), "event {index}: {id} missing");
            }
        }
        assert!(
            !replay.workers().iter().any(|worker| worker.has_failed),
            "event {index}: nothing here was killed"
        );
    }
    assert_eq!(replay.states.state(), Some(Done));
}
