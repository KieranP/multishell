use super::*;
use crate::sessions::agent_states::{BlockedReason, ProgramState};

const FOREGROUND_PID: i32 = 4242;

fn named(state: ProgramState, app: &str) -> ProgramStatus {
    ProgramStatus {
        app: Some(app.to_owned()),
        ..ProgramStatus::new(state)
    }
}

fn worded(status: ProgramStatus, message: &str) -> ProgramStatus {
    ProgramStatus {
        message: Some(message.to_owned()),
        ..status
    }
}

fn child(status: ProgramStatus, id: &str) -> ProgramStatus {
    ProgramStatus {
        record_id: Some(id.to_owned()),
        ..status
    }
}

fn question(app: &str) -> ProgramStatus {
    ProgramStatus {
        blocked_reason: Some(BlockedReason::Question),
        ..named(ProgramState::Blocked, app)
    }
}

fn send(keeper: &mut StateKeeper, status: ProgramStatus, pid: Option<i32>) -> Option<StateNews> {
    keeper.take_program_status(&status, pid, at(0.0))
}

fn from_agent(state: ReportedState, agent_id: &str) -> SessionStateReport {
    SessionStateReport {
        agent_id: Some(agent_id.to_owned()),
        ..report(state)
    }
}

fn with_worker(id: &str, phase: WorkerPhase) -> SessionStateReport {
    SessionStateReport {
        worker: Some(WorkerReport::new(id, phase)),
        ..report(ReportedState::Running)
    }
}

#[test]
fn claudes_report_names_it_the_agent_at_the_prompt() {
    let mut keeper = StateKeeper::new(None);

    send(
        &mut keeper,
        named(ProgramState::Idle, "claude-code"),
        Some(FOREGROUND_PID),
    );

    assert_eq!(keeper.agent().as_deref(), Some("claude"));
}

#[test]
fn a_program_the_catalogue_does_not_know_moves_the_dot_and_names_no_agent() {
    let mut keeper = StateKeeper::new(None);

    send(
        &mut keeper,
        named(ProgramState::Working, "terraform"),
        Some(FOREGROUND_PID),
    );

    assert_eq!(keeper.agent(), None);
    assert_eq!(keeper.state(), Some(SessionState::Running));
}

#[test]
fn a_programs_done_is_news_once_with_its_message() {
    let mut keeper = StateKeeper::new(None);
    let done = worded(named(ProgramState::Done, "codex"), "Tests pass");

    send(
        &mut keeper,
        named(ProgramState::Working, "codex"),
        Some(FOREGROUND_PID),
    );
    let news = send(&mut keeper, done.clone(), Some(FOREGROUND_PID)).unwrap();
    let repeat = send(&mut keeper, done, Some(FOREGROUND_PID));

    assert_eq!(news.state, SessionState::Done);
    assert_eq!(news.message.as_deref(), Some("Tests pass"));
    assert_eq!(repeat, None);
}

#[test]
fn an_agents_question_the_program_left_unworded_travels_as_the_question_flag() {
    let mut keeper = StateKeeper::new(None);

    let news = send(&mut keeper, question("codex"), Some(FOREGROUND_PID)).unwrap();

    assert!(news.asks_question);
    assert_eq!(news.message, None);
    assert_eq!(keeper.state(), Some(SessionState::Waiting));
}

#[test]
fn a_child_record_naming_another_app_leaves_the_agent_at_the_prompt() {
    let mut keeper = StateKeeper::new(None);
    send(
        &mut keeper,
        named(ProgramState::Working, "claude-code"),
        Some(FOREGROUND_PID),
    );

    let task = |state| child(named(state, "codex"), "task1");
    send(
        &mut keeper,
        task(ProgramState::Working),
        Some(FOREGROUND_PID),
    );
    send(&mut keeper, task(ProgramState::Clear), Some(FOREGROUND_PID));

    assert_eq!(keeper.agent().as_deref(), Some("claude"));
}

#[test]
fn a_nested_agents_hook_leaves_the_holding_programs_agent_at_the_prompt() {
    let mut keeper = StateKeeper::new(None);
    send(
        &mut keeper,
        named(ProgramState::Working, "codex"),
        Some(FOREGROUND_PID),
    );

    keeper.take(from_agent(ReportedState::Running, "claude"));

    assert_eq!(keeper.agent().as_deref(), Some("codex"));
}

#[test]
fn a_commands_done_is_news_with_its_duration_and_an_agents_without_one() {
    let mut keeper = StateKeeper::new(None);

    send(
        &mut keeper,
        named(ProgramState::Working, "terraform"),
        Some(FOREGROUND_PID),
    );
    let command = send(
        &mut keeper,
        named(ProgramState::Done, "terraform"),
        Some(FOREGROUND_PID),
    )
    .unwrap();
    assert_eq!(command.duration, Some(0.0));

    send(
        &mut keeper,
        named(ProgramState::Working, "claude-code"),
        Some(FOREGROUND_PID),
    );
    let agent = send(
        &mut keeper,
        named(ProgramState::Done, "claude-code"),
        Some(FOREGROUND_PID),
    )
    .unwrap();
    assert_eq!(agent.duration, None);
}

#[test]
fn a_pane_whose_program_asks_as_claude_waits_with_claude_at_the_prompt() {
    let mut keeper = StateKeeper::new(None);

    send(
        &mut keeper,
        named(ProgramState::Blocked, "claude-code"),
        None,
    );

    assert_eq!(keeper.state(), Some(SessionState::Waiting));
    assert_eq!(keeper.agent().as_deref(), Some("claude"));
}

#[test]
fn a_commands_unworded_question_is_news_not_flagged_as_an_agents() {
    let mut keeper = StateKeeper::new(None);

    let news = send(&mut keeper, question("terraform"), Some(FOREGROUND_PID)).unwrap();

    assert_eq!(news.state, SessionState::Waiting);
    assert!(!news.asks_question);
}

#[test]
fn the_programs_clear_at_its_exit_takes_its_agent_off_the_prompt() {
    let mut keeper = StateKeeper::new(None);
    send(
        &mut keeper,
        named(ProgramState::Idle, "claude-code"),
        Some(FOREGROUND_PID),
    );

    send(
        &mut keeper,
        ProgramStatus::new(ProgramState::Clear),
        Some(FOREGROUND_PID),
    );

    assert_eq!(keeper.agent(), None);
}

#[test]
fn a_report_naming_no_app_keeps_the_hooks_agent_while_the_program_holds() {
    let mut keeper = StateKeeper::new(None);
    keeper.take(from_agent(ReportedState::Running, "claude"));
    keeper.take(SessionStateReport {
        is_from_shell_integration: Some(true),
        ..report(ReportedState::Running)
    });
    send(
        &mut keeper,
        named(ProgramState::Working, "claude-code"),
        None,
    );

    send(&mut keeper, ProgramStatus::new(ProgramState::Idle), None);

    assert_eq!(keeper.agent().as_deref(), Some("claude"));
}

#[test]
fn the_poll_ending_a_wrapped_agents_hold_takes_its_agent_off_the_prompt() {
    let wrapper = FOREGROUND_PID + 1;
    let mut keeper = StateKeeper::new(None);
    keeper.take(from_agent(ReportedState::Idle, "claude"));
    send(
        &mut keeper,
        named(ProgramState::Working, "claude-code"),
        Some(wrapper),
    );

    keeper.sweep_gone_pids(at(2.0), |pid| pid == wrapper);

    assert_eq!(keeper.agent(), None);
    assert_eq!(keeper.state(), None);
}

#[test]
fn the_last_worker_out_is_news_with_the_programs_own_words() {
    let mut keeper = StateKeeper::new(None);
    send(&mut keeper, named(ProgramState::Working, "codex"), None);
    keeper.take(with_worker("w1", WorkerPhase::Started));
    let held = send(
        &mut keeper,
        worded(named(ProgramState::Done, "codex"), "Implemented X"),
        None,
    );
    assert_eq!(held, None);

    let news = keeper.take(with_worker("w1", WorkerPhase::Ended));

    assert_eq!(news.len(), 1);
    assert_eq!(news[0].state, SessionState::Done);
    assert_eq!(news[0].message.as_deref(), Some("Implemented X"));
}
