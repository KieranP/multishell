use super::*;
use crate::control::ROSTER_CAPACITY;

use ProgramState as Program;

const PROGRAM_PID: i32 = 42;

fn status(state: ProgramState) -> ProgramStatus {
    ProgramStatus {
        app: Some("claude-code".to_owned()),
        ..ProgramStatus::new(state)
    }
}

fn named(state: ProgramState, app: &str) -> ProgramStatus {
    ProgramStatus {
        app: Some(app.to_owned()),
        ..ProgramStatus::new(state)
    }
}

fn child(state: ProgramState, id: &str) -> ProgramStatus {
    ProgramStatus {
        record_id: Some(id.to_owned()),
        ..status(state)
    }
}

fn worded(status: ProgramStatus, message: &str) -> ProgramStatus {
    ProgramStatus {
        message: Some(message.to_owned()),
        ..status
    }
}

fn unnamed(status: ProgramStatus) -> ProgramStatus {
    ProgramStatus {
        app: None,
        ..status
    }
}

fn note_at(
    states: &mut AgentState,
    status: ProgramStatus,
    pid: Option<i32>,
    second: f64,
) -> Option<Note> {
    states.apply_program_status(&status, pid, false, at(second))
}

fn program(states: &mut AgentState, status: ProgramStatus) -> Option<ReportedState> {
    program_from(states, status, Some(PROGRAM_PID))
}

fn program_from(
    states: &mut AgentState,
    status: ProgramStatus,
    pid: Option<i32>,
) -> Option<ReportedState> {
    note_at(states, status, pid, 0.0).map(|note| note.state)
}

fn from_shell(state: ReportedState) -> SessionStateReport {
    SessionStateReport {
        is_from_shell_integration: Some(true),
        ..report(state)
    }
}

fn from_agent(state: ReportedState, agent_id: &str) -> SessionStateReport {
    SessionStateReport {
        agent_id: Some(agent_id.to_owned()),
        ..report(state)
    }
}

fn resuming_done() -> SessionStateReport {
    SessionStateReport {
        resumes_after_workers: Some(true),
        ..report(Done)
    }
}

fn launched(id: &str) -> SessionStateReport {
    SessionStateReport {
        launched: Some(WorkerReport::new(id, WorkerPhase::Started)),
        ..report(Running)
    }
}

fn noted(states: &AgentState) -> Option<Message> {
    states.note().and_then(|note| note.message.clone())
}

fn said(words: &str) -> Message {
    Message::Words(words.to_owned())
}

fn program_agent_id(states: &AgentState) -> Option<&'static str> {
    states.program_agent().map(|agent| agent.id)
}

#[test]
fn a_programs_own_reports_move_the_dot_through_every_state() {
    let mut states = AgentState::of_session();

    assert_eq!(
        program(&mut states, status(Program::Working)),
        Some(Running)
    );
    assert_eq!(states.tracked_pids(), [PROGRAM_PID]);
    assert_eq!(
        program(&mut states, status(Program::Blocked)),
        Some(Attention)
    );
    assert_eq!(
        program(
            &mut states,
            worded(status(Program::Done), "Fixed the build")
        ),
        Some(Done)
    );
    assert_eq!(noted(&states), Some(said("Fixed the build")));
    assert_eq!(states.tracked_pids(), [PROGRAM_PID]);
    assert_eq!(program(&mut states, status(Program::Failed)), Some(Error));
    assert_eq!(program(&mut states, status(Program::Idle)), Some(Idle));
    assert_eq!(states.state(), None);
}

#[test]
fn a_program_rewording_the_state_it_is_in_raises_nothing() {
    let mut states = AgentState::of_session();
    assert_eq!(
        program(
            &mut states,
            worded(status(Program::Working), "Reading files")
        ),
        Some(Running)
    );

    assert_eq!(
        program(
            &mut states,
            worded(status(Program::Working), "Editing files")
        ),
        None
    );
    assert_eq!(states.state(), Some(Running));
}

#[test]
fn a_done_the_user_saw_stays_cleared_while_the_program_repeats_it() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Done));
    states.mark_seen();

    assert_eq!(
        program(&mut states, worded(status(Program::Done), "Summary")),
        None
    );
    assert_eq!(states.state(), None);
}

#[test]
fn a_child_record_still_working_holds_the_programs_done_until_it_clears() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Working));
    program(&mut states, child(Program::Working, "task1"));

    assert_eq!(program(&mut states, status(Program::Done)), None);
    assert_eq!(states.state(), Some(Running));
    assert_eq!(
        program(&mut states, child(Program::Clear, "task1")),
        Some(Done)
    );
}

#[test]
fn a_child_record_asking_the_user_makes_the_pane_wait_until_a_clear_takes_the_records_under_it() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Working));

    assert_eq!(
        program(&mut states, child(Program::Blocked, "remote/plan")),
        Some(Attention)
    );
    assert_eq!(
        program(&mut states, child(Program::Clear, "remote")),
        Some(Running)
    );
}

#[test]
fn a_program_clearing_its_records_drops_what_it_was_doing_but_keeps_a_finish() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Working));
    assert_eq!(program(&mut states, status(Program::Clear)), None);
    assert_eq!(states.state(), None);

    program(&mut states, status(Program::Failed));
    program(&mut states, status(Program::Clear));
    assert_eq!(states.state(), Some(Error));
}

#[test]
fn an_agents_hook_under_a_programs_status_lists_its_workers_and_moves_no_dot() {
    let mut states = AgentState::of_session();
    program_from(&mut states, status(Program::Working), Some(PID));

    assert_eq!(states.told_state(Running, Some(started("w1"))), None);
    assert_eq!(states.told_state(Done, None), None);
    assert_eq!(states.told_state(Attention, None), None);
    assert_eq!(states.state(), Some(Running));
    assert_eq!(states.workers_out(), ["w1"]);
}

#[test]
fn a_child_cleared_while_the_program_works_leaves_its_worker_to_the_hooks() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Working));
    states.told_state(Running, Some(started("w1")));
    program(&mut states, child(Program::Working, "w1"));

    program(&mut states, child(Program::Clear, "w1"));
    assert_eq!(states.workers_out(), ["w1"]);
}

#[test]
fn a_child_cleared_after_the_programs_done_ends_its_worker_and_lands_the_done() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Working));
    states.told_state(Running, Some(started("w1")));
    program(&mut states, child(Program::Working, "w1"));
    program(&mut states, status(Program::Done));
    assert_eq!(states.state(), Some(Running));

    assert_eq!(
        program(&mut states, child(Program::Clear, "w1")),
        Some(Done)
    );
    assert!(states.workers_out().is_empty());
}

#[test]
fn a_background_agent_cleared_before_its_own_stop_is_taken_off_when_the_stop_arrives() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Working));
    states.told(launched("bg"));
    program(&mut states, child(Program::Working, "bg"));
    program(&mut states, status(Program::Done));

    program(&mut states, child(Program::Clear, "bg"));
    let paused_at_its_stop = WorkerReport {
        is_paused: Some(true),
        ..WorkerReport::new("bg", WorkerPhase::Working)
    };
    states.told(with_worker(Running, paused_at_its_stop));

    assert!(states.workers_out().is_empty());
    assert_eq!(states.state(), Some(Done));
}

#[test]
fn background_work_past_the_roster_limit_cleared_after_the_programs_done_lands_the_done() {
    let mut states = AgentState::of_session();
    let ids: Vec<String> = (0..ROSTER_CAPACITY + 2)
        .map(|index| format!("w{index}"))
        .collect();
    program(&mut states, status(Program::Working));
    for id in &ids {
        states.told(launched(id));
        program(&mut states, child(Program::Working, id));
    }
    program(&mut states, status(Program::Done));

    for id in &ids {
        program(&mut states, child(Program::Clear, id));
    }

    assert_eq!(states.state(), Some(Done));
    assert!(
        states
            .entry
            .roster
            .workers
            .iter()
            .all(|worker| worker.has_failed)
    );
}

#[test]
fn the_shells_own_report_ends_the_programs_hold_on_the_dot() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Working));

    assert_eq!(states.told(from_shell(Done)), Some(Done));
    assert_eq!(states.told_state(Running, None), Some(Running));
}

#[test]
fn the_command_finishing_ends_the_programs_hold_on_the_dot() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Working));

    states.note_command_finished(Some(0), false);

    assert_eq!(states.state(), Some(Done));
    assert_eq!(states.told_state(Running, None), Some(Running));
}

#[test]
fn the_programs_process_going_ends_its_hold_on_the_dot() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Blocked));

    states.note_process_gone(PROGRAM_PID);

    assert_eq!(states.state(), None);
    assert_eq!(states.told_state(Running, None), Some(Running));
}

#[test]
fn a_programs_first_report_takes_the_dot_from_the_shells_command() {
    let mut states = AgentState::of_session();
    states.told(from_shell(Running));

    assert_eq!(program(&mut states, status(Program::Idle)), Some(Idle));
    assert_eq!(states.state(), None);
}

#[test]
fn a_full_reset_in_a_pane_no_program_held_moves_nothing() {
    let mut states = AgentState::of_session();
    states.told(from_shell(Running));

    assert_eq!(
        program_from(&mut states, unnamed(status(Program::Clear)), None),
        None
    );
    assert_eq!(states.state(), Some(Running));
    assert_eq!(states.tracked_pids(), [PID]);
}

#[test]
fn a_held_done_lands_with_the_message_the_program_sent_with_it() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Working));
    program(&mut states, child(Program::Working, "task1"));
    program(
        &mut states,
        worded(status(Program::Done), "Fixed the build"),
    );

    assert_eq!(
        program(&mut states, unnamed(child(Program::Clear, "task1"))),
        Some(Done)
    );
    assert_eq!(noted(&states), Some(said("Fixed the build")));
}

#[test]
fn the_shells_done_after_the_programs_own_is_no_news_in_either_order() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Done));
    assert_eq!(states.told(from_shell(Done)), None);
    assert_eq!(states.state(), Some(Done));

    program(&mut states, status(Program::Done));
    states.note_command_finished(Some(0), false);
    assert_eq!(states.told(from_shell(Done)), None);
    assert_eq!(states.told_state(Running, None), Some(Running));
}

#[test]
fn a_command_failing_after_the_programs_done_still_fails() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Done));

    assert_eq!(states.told(from_shell(Error)), Some(Error));
}

#[test]
fn engine_activity_leaves_the_dot_the_program_holds() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Idle));

    states.note_activity(false);

    assert_eq!(states.state(), None);
}

#[test]
fn the_users_clear_ends_the_programs_hold() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Working));

    states.clear_by_user();

    assert_eq!(states.told_state(Running, None), Some(Running));
}

#[test]
fn the_program_clearing_its_records_takes_the_hooks_workers_with_it() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Working));
    states.told_state(Running, Some(started("w1")));

    program(&mut states, unnamed(status(Program::Clear)));

    assert!(states.workers_out().is_empty());
    assert!(states.tracked_pids().is_empty());
}

#[test]
fn a_report_with_no_foreground_pid_keeps_the_pid_a_hook_gave() {
    let mut states = AgentState::of_session();
    states.told_state(Running, None);

    assert_eq!(
        program_from(&mut states, status(Program::Blocked), None),
        Some(Attention)
    );
    assert_eq!(states.tracked_pids(), [PID]);
}

#[test]
fn a_program_the_catalogue_knows_as_no_agent_works_as_a_command_does() {
    let mut states = AgentState::of_session();
    program(&mut states, named(Program::Working, "terraform"));
    assert!(!states.is_agent_working(false));

    program(&mut states, named(Program::Working, "claude-code"));
    assert!(states.is_agent_working(false));
}

#[test]
fn the_shells_done_after_a_program_finished_and_cleared_is_no_news() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Done));
    program(&mut states, unnamed(status(Program::Clear)));

    assert_eq!(states.told(from_shell(Done)), None);
    assert_eq!(states.state(), Some(Done));
}

#[test]
fn the_shells_done_stays_no_news_when_the_commands_end_lands_between() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Done));
    program(&mut states, unnamed(status(Program::Clear)));

    states.note_command_finished(Some(0), false);

    assert_eq!(states.told(from_shell(Done)), None);
}

#[test]
fn a_command_ending_after_the_programs_finish_hands_the_dot_back_with_no_shell_report() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Done));

    states.note_command_finished(Some(0), false);

    assert_eq!(states.told_state(Running, None), Some(Running));
}

#[test]
fn a_dot_returning_to_the_programs_work_keeps_no_words_of_the_child_that_asked() {
    let mut states = AgentState::of_session();
    program(&mut states, worded(status(Program::Working), "Refactoring"));
    program(
        &mut states,
        worded(child(Program::Blocked, "plan"), "Approve plan?"),
    );
    assert_eq!(noted(&states), Some(said("Approve plan?")));

    assert_eq!(
        program(
            &mut states,
            worded(child(Program::Done, "plan"), "Plan approved")
        ),
        Some(Running)
    );
    assert_eq!(noted(&states), None);
}

#[test]
fn a_program_rewording_its_work_changes_nothing_stored() {
    let mut states = AgentState::of_session();
    program(
        &mut states,
        worded(status(Program::Working), "Reading files"),
    );
    let before = states.clone();

    program(
        &mut states,
        worded(status(Program::Working), "Editing files"),
    );

    assert_eq!(states, before);
}

#[test]
fn a_commands_finish_is_timed_from_when_its_work_began_through_a_question() {
    let mut states = AgentState::of_session();
    let pid = Some(PROGRAM_PID);
    note_at(&mut states, named(Program::Working, "npm"), pid, 100.0);
    note_at(&mut states, named(Program::Blocked, "npm"), pid, 280.0);
    note_at(&mut states, named(Program::Working, "npm"), pid, 285.0);

    let finish = note_at(&mut states, named(Program::Done, "npm"), pid, 287.0);
    assert_eq!(finish.and_then(|note| note.duration), Some(187.0));
}

#[test]
fn an_agents_finish_is_not_timed() {
    let mut states = AgentState::of_session();
    let pid = Some(PROGRAM_PID);
    note_at(&mut states, status(Program::Working), pid, 100.0);

    let finish = note_at(&mut states, status(Program::Done), pid, 103.0).unwrap();
    assert_eq!(finish.duration, None);
}

#[test]
fn a_command_reporting_only_its_done_is_timed_from_the_shells_start_of_it() {
    let mut states = AgentState::of_session();
    states.mutate(at(100.0), |it| it.told(from_shell(Running)));

    let finish = note_at(
        &mut states,
        named(Program::Done, "mytool"),
        Some(PROGRAM_PID),
        101.0,
    );
    assert_eq!(finish.and_then(|note| note.duration), Some(1.0));
}

#[test]
fn a_child_records_finish_leaving_no_record_moves_nothing() {
    let mut states = AgentState::of_session();
    states.told(from_shell(Running));
    program(
        &mut states,
        ProgramStatus {
            record_id: Some("deploy/us".to_owned()),
            ..named(Program::Working, "terraform")
        },
    );

    let finish = ProgramStatus {
        record_id: Some("deploy/us".to_owned()),
        ..named(Program::Done, "terraform")
    };
    assert_eq!(program(&mut states, finish), None);
    assert_eq!(states.state(), Some(Running));
    assert_eq!(states.told_state(Running, Some(started("w1"))), None);
}

#[test]
fn a_stray_child_finish_on_a_pane_no_program_holds_moves_nothing() {
    let mut states = AgentState::of_session();
    states.told(from_shell(Running));

    let stray = ProgramStatus {
        record_id: Some("x".to_owned()),
        ..named(Program::Done, "terraform")
    };
    assert_eq!(program(&mut states, stray), None);
    assert_eq!(states.state(), Some(Running));
    assert_eq!(states.told_state(Attention, None), Some(Attention));
}

#[test]
fn the_programs_process_going_ends_a_hold_that_rests_on_its_done() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Working));
    program(&mut states, status(Program::Done));

    states.note_process_gone(PROGRAM_PID);

    assert_eq!(states.told_state(Running, None), Some(Running));
}

#[test]
fn a_bare_finish_after_idle_is_timed_as_instant() {
    let mut states = AgentState::of_session();
    let pid = Some(PROGRAM_PID);
    note_at(&mut states, named(Program::Working, "npm"), pid, 100.0);
    note_at(&mut states, named(Program::Done, "npm"), pid, 101.0);
    note_at(&mut states, named(Program::Idle, "npm"), pid, 500.0);

    let finish = note_at(&mut states, named(Program::Done, "npm"), pid, 501.0);
    assert_eq!(finish.and_then(|note| note.duration), Some(0.0));
}

#[test]
fn a_program_known_only_by_its_children_is_at_work_once_the_last_child_finishes() {
    let mut states = AgentState::of_session();
    states.told(from_shell(Running));
    let asking = ProgramStatus {
        record_id: Some("deploy/us".to_owned()),
        ..named(Program::Blocked, "terraform")
    };
    assert_eq!(program(&mut states, asking), Some(Attention));

    let finish = ProgramStatus {
        record_id: Some("deploy/us".to_owned()),
        ..named(Program::Done, "terraform")
    };
    assert_eq!(program(&mut states, finish), Some(Running));
}

#[test]
fn a_program_the_hooks_name_as_an_agent_works_as_that_agent() {
    let mut states = AgentState::of_session();
    program(&mut states, named(Program::Working, "agy-unknown"));
    assert!(!states.is_agent_working(false));

    states.apply_report(
        &from_agent(Running, "antigravity"),
        Some(PROGRAM_PID),
        false,
    );

    assert!(states.is_agent_working(false));
    assert_eq!(program_agent_id(&states), Some("antigravity"));
}

#[test]
fn the_shells_failed_after_the_programs_own_failed_is_no_news() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Working));
    program(&mut states, worded(status(Program::Failed), "apply failed"));
    states.note_command_finished(Some(1), false);

    assert_eq!(states.told(from_shell(Error)), None);
    assert_eq!(noted(&states), Some(said("apply failed")));
}

#[test]
fn a_done_the_user_saw_stays_cleared_at_its_commands_end() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Done));
    states.mark_seen();

    states.note_command_finished(Some(0), false);

    assert_eq!(states.state(), None);
}

#[test]
fn an_agent_its_hooks_named_before_its_first_report_is_known_to_the_hold() {
    let mut states = AgentState::of_session();
    states.told(from_agent(Idle, "antigravity"));

    program(&mut states, named(Program::Working, "agy-unknown"));

    assert!(states.is_agent_working(false));
}

#[test]
fn a_seen_done_stays_cleared_when_the_shells_report_comes_before_the_commands_end() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Done));
    states.mark_seen();

    assert_eq!(states.told(from_shell(Done)), None);
    states.note_command_finished(Some(0), false);

    assert_eq!(states.state(), None);
}

#[test]
fn the_next_commands_end_is_news_where_no_shell_report_came_between() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Done));
    states.mark_seen();
    states.note_command_finished(Some(0), false);

    states.note_command_finished(Some(0), false);

    assert_eq!(states.state(), Some(Done));
}

#[test]
fn an_agent_named_by_its_hooks_has_its_unworded_question_worded_as_an_agents() {
    let mut states = AgentState::of_session();
    states.told(from_agent(Idle, "antigravity"));

    let question = ProgramStatus {
        blocked_reason: Some(BlockedReason::Question),
        ..named(Program::Blocked, "agy-unknown")
    };
    let note = note_at(&mut states, question, Some(PROGRAM_PID), 0.0).unwrap();

    assert_eq!(note.message, Some(Message::AgentQuestion));
}

#[test]
fn an_agent_its_hooks_named_is_forgotten_once_its_process_goes() {
    let mut states = AgentState::of_session();
    states.told(from_agent(Done, "gemini"));

    states.note_process_gone(PID);
    program(&mut states, named(Program::Working, "terraform"));

    assert!(!states.is_agent_working(false));
}

#[test]
fn a_hold_whose_reports_name_no_pid_polls_the_one_the_hook_gave() {
    let mut states = AgentState::of_session();
    states.told(from_agent(Running, "claude"));

    program_from(&mut states, status(Program::Done), None);

    assert!(states.tracked_pids().contains(&PID));
}

#[test]
fn a_hook_report_with_no_pid_keeps_the_pid_its_agent_gave_for_the_sweep() {
    let mut states = AgentState::of_session();
    states.apply_report(&from_agent(Idle, "antigravity"), Some(PID), false);
    states.apply_report(&from_agent(Idle, "antigravity"), None, false);

    states.note_process_gone(PID);
    program(&mut states, named(Program::Working, "terraform"));

    assert!(!states.is_agent_working(false));
}

#[test]
fn a_nested_agents_exit_leaves_the_program_holding_the_pane() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Working));
    states.apply_report(&from_agent(Running, "gemini"), Some(77), false);

    states.note_process_gone(77);

    assert_eq!(states.state(), Some(Running));
    assert_eq!(states.told_state(Running, None), None);
}

#[test]
fn a_hook_naming_an_agent_for_a_worktree_keeps_nothing() {
    let mut states = AgentState::of_worktree();

    states.apply_report(&from_agent(Idle, "claude"), Some(PID), false);

    assert_eq!(states, AgentState::of_worktree());
}

#[test]
fn a_commands_end_is_news_once_a_report_has_moved_the_dot_since_the_program_left() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Done));
    program(&mut states, unnamed(status(Program::Clear)));
    states.told_state(Running, None);

    states.note_command_finished(Some(0), false);

    assert_eq!(states.state(), Some(Done));
}

#[test]
fn the_shells_done_is_news_once_a_later_command_has_ended() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Done));
    program(&mut states, unnamed(status(Program::Clear)));
    states.note_command_finished(Some(0), false);
    states.mark_seen();
    states.note_command_finished(Some(0), true);

    assert_eq!(states.told(from_shell(Done)), Some(Done));
}

#[test]
fn the_agents_session_end_after_its_clear_leaves_its_finish_announced() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Done));
    program(&mut states, unnamed(status(Program::Clear)));
    states.told_state(Idle, None);

    states.note_command_finished(Some(0), false);

    assert_eq!(states.state(), Some(Done));
    assert_eq!(states.told(from_shell(Done)), None);
}

#[test]
fn a_nested_agent_leaves_the_agent_an_unknown_programs_hooks_named() {
    let mut states = AgentState::of_session();
    states.apply_report(&from_agent(Idle, "antigravity"), Some(PID), false);
    program(&mut states, named(Program::Working, "agy-unknown"));
    states.apply_report(&from_agent(Running, "gemini"), Some(77), false);

    states.note_process_gone(77);

    assert_eq!(program_agent_id(&states), Some("antigravity"));
}

#[test]
fn a_hold_whose_reports_name_no_pid_never_polls_the_shell_itself() {
    let mut states = AgentState::of_session();
    states.told(from_shell(Running));

    program_from(&mut states, status(Program::Done), None);

    assert!(!states.tracked_pids().contains(&PID));
}

#[test]
fn a_report_naming_no_app_leaves_the_agent_the_hold_began_with() {
    let mut states = AgentState::of_session();
    program(&mut states, named(Program::Working, "claude-code"));

    program(&mut states, unnamed(status(Program::Idle)));

    assert_eq!(program_agent_id(&states), Some("claude"));
}

#[test]
fn a_hold_never_polls_the_shells_pid_through_a_hook_that_named_none() {
    let mut states = AgentState::of_session();
    states.told(from_shell(Running));
    states.apply_report(&report(Running), None, false);

    program_from(&mut states, status(Program::Done), None);

    assert!(!states.tracked_pids().contains(&PID));
}

#[test]
fn a_nested_agents_stop_leaves_the_holding_agents_workers_listed() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Working));
    states.apply_report(
        &with_worker(Running, started("w1")),
        Some(PROGRAM_PID),
        false,
    );

    let nested_stop = SessionStateReport {
        workers_out: Some(Vec::new()),
        ..from_agent(Done, "codex")
    };
    states.apply_report(&nested_stop, Some(77), false);

    assert_eq!(states.workers_out(), ["w1"]);
}

#[test]
fn an_unknown_program_with_no_pid_takes_its_own_hooks_agent() {
    let mut states = AgentState::of_session();
    program_from(&mut states, named(Program::Working, "agy-unknown"), None);

    states.apply_report(&from_agent(Running, "antigravity"), Some(300), false);

    assert_eq!(program_agent_id(&states), Some("antigravity"));
}

#[test]
fn a_report_from_another_foreground_process_leaves_the_holds_pid() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Working));
    program_from(&mut states, child(Program::Working, "task1"), Some(400));

    states.note_process_gone(400);

    assert_eq!(states.state(), Some(Running));
}

#[test]
fn an_agent_started_through_a_wrapper_lists_its_own_workers_under_its_hold() {
    let mut states = AgentState::of_session();
    program_from(&mut states, named(Program::Working, "codex"), Some(100));

    let hook = SessionStateReport {
        worker: Some(started("w1")),
        ..from_agent(Running, "codex")
    };
    states.apply_report(&hook, Some(150), false);

    assert_eq!(states.workers_out(), ["w1"]);
}

#[test]
fn the_agents_late_stop_after_its_clear_is_no_news() {
    let mut states = AgentState::of_session();
    program(&mut states, status(Program::Done));
    program(&mut states, unnamed(status(Program::Clear)));

    assert_eq!(states.told(from_agent(Done, "claude")), None);
    assert_eq!(states.state(), Some(Done));
}

#[test]
fn a_programs_done_with_background_work_out_waits_for_the_turn_its_end_wakes() {
    let mut states = AgentState::of_session();
    program_from(&mut states, status(Program::Working), Some(PID));
    states.told_state(Running, Some(started("shell1")));
    states.told(resuming_done());

    assert_eq!(
        program_from(&mut states, status(Program::Done), Some(PID)),
        None
    );
    assert_eq!(states.state(), Some(Running));
    assert_eq!(states.told_state(Running, Some(ended("shell1"))), None);
    assert_eq!(
        program_from(&mut states, status(Program::Working), Some(PID)),
        None
    );
    assert_eq!(
        program_from(&mut states, status(Program::Done), Some(PID)),
        Some(Done)
    );
}

#[test]
fn a_program_that_takes_no_turn_for_its_workers_is_paid_by_the_last_one_out() {
    let mut states = AgentState::of_session();
    program_from(&mut states, named(Program::Working, "codex"), Some(PID));
    states.told_state(Running, Some(started("w1")));

    assert_eq!(
        program_from(&mut states, named(Program::Done, "codex"), Some(PID)),
        None
    );
    assert_eq!(states.told_state(Running, Some(ended("w1"))), Some(Done));
}

#[test]
fn a_prompt_after_a_held_done_keeps_the_worker_its_stop_saw_out() {
    let mut states = AgentState::of_session();
    program_from(&mut states, named(Program::Working, "codex"), Some(PID));
    states.told_state(Running, Some(started("w1")));
    states.told_state(Done, None);
    program_from(&mut states, named(Program::Done, "codex"), Some(PID));

    states.told(SessionStateReport {
        starts_turn: Some(true),
        ..from_agent(Running, "codex")
    });
    program_from(&mut states, named(Program::Working, "codex"), Some(PID));

    assert_eq!(states.workers_out(), ["w1"]);
    assert_eq!(
        program_from(&mut states, named(Program::Done, "codex"), Some(PID)),
        None
    );
    assert_eq!(states.state(), Some(Running));
}

#[test]
fn an_interrupt_under_a_programs_hold_ends_the_workers_it_killed() {
    let mut states = AgentState::of_session();
    program_from(&mut states, named(Program::Working, "codex"), Some(PID));
    states.told_state(Running, Some(started("w1")));

    states.told(from_agent(Idle, "codex"));

    assert!(states.workers_out().is_empty());
}

#[test]
fn a_stop_whose_list_empties_the_roster_pays_the_held_done() {
    let mut states = AgentState::of_session();
    program_from(&mut states, status(Program::Working), Some(PID));
    states.told_state(Running, Some(started("shell1")));
    program_from(&mut states, status(Program::Done), Some(PID));

    let stop = SessionStateReport {
        workers_out: Some(Vec::new()),
        ..resuming_done()
    };
    assert_eq!(states.told(stop), Some(Done));
}

#[test]
fn a_cancelled_workers_end_pays_the_held_done() {
    let mut states = AgentState::of_session();
    program_from(&mut states, status(Program::Working), Some(PID));
    states.told_state(Running, Some(started("w1")));
    states.told(resuming_done());
    program_from(&mut states, status(Program::Done), Some(PID));

    let cancelled = WorkerReport {
        wakes_agent: Some(false),
        ..ended("w1")
    };
    assert_eq!(states.told_state(Running, Some(cancelled)), Some(Done));
}

#[test]
fn a_done_held_over_workers_is_not_announced_so_the_commands_end_lands_it() {
    let mut states = AgentState::of_session();
    program_from(&mut states, status(Program::Working), Some(PID));
    states.told_state(Running, Some(started("w1")));
    program_from(&mut states, status(Program::Done), Some(PID));
    program(&mut states, unnamed(status(Program::Clear)));

    states.note_command_finished(Some(0), false);

    assert_eq!(states.state(), Some(Done));
}

#[test]
fn the_shells_report_and_the_commands_end_after_a_held_done_land_it() {
    let mut states = AgentState::of_session();
    program_from(&mut states, status(Program::Working), Some(PID));
    states.told_state(Running, Some(started("w1")));
    program_from(&mut states, status(Program::Done), Some(PID));

    states.told(from_shell(Done));
    states.note_command_finished(Some(0), false);

    assert_eq!(states.state(), Some(Done));
}

#[test]
fn the_last_worker_out_pays_the_held_done_with_the_programs_words() {
    let mut states = AgentState::of_session();
    program_from(&mut states, named(Program::Working, "codex"), Some(PID));
    states.told_state(Running, Some(started("w1")));
    program_from(
        &mut states,
        worded(named(Program::Done, "codex"), "Implemented X"),
        Some(PID),
    );

    states.told_state(Running, Some(ended("w1")));

    let note = states.note().unwrap();
    assert_eq!(note.state, Done);
    assert_eq!(note.message, Some(said("Implemented X")));
    assert_eq!(note.duration, None);
}

#[test]
fn a_done_held_over_workers_keeps_its_words_off_the_working_note() {
    let mut states = AgentState::of_session();
    program_from(&mut states, status(Program::Working), Some(PID));
    states.told_state(Running, Some(started("w1")));
    program_from(
        &mut states,
        worded(status(Program::Blocked), "Allow?"),
        Some(PID),
    );

    program_from(
        &mut states,
        worded(status(Program::Done), "Turn summary"),
        Some(PID),
    );

    assert_eq!(noted(&states), None);
}

fn hold_a_done_for_a_wake_that_has_not_come(states: &mut AgentState) {
    program_from(states, status(Program::Working), Some(PID));
    states.told_state(Running, Some(started("shell1")));
    states.told(resuming_done());
    program_from(states, status(Program::Done), Some(PID));
    states.told_state(Running, Some(ended("shell1")));
}

#[test]
fn the_commands_end_lands_a_done_held_for_a_wake_that_never_came() {
    let mut states = AgentState::of_session();
    hold_a_done_for_a_wake_that_has_not_come(&mut states);

    states.note_command_finished(Some(0), false);

    assert_eq!(states.state(), Some(Done));
}

#[test]
fn the_shells_done_lands_a_done_held_for_a_wake_that_never_came() {
    let mut states = AgentState::of_session();
    hold_a_done_for_a_wake_that_has_not_come(&mut states);

    assert_eq!(states.told(from_shell(Done)), Some(Done));
}

#[test]
fn a_worker_heard_after_the_programs_done_landed_puts_the_dot_back_to_work() {
    let mut states = AgentState::of_session();
    program_from(&mut states, status(Program::Working), Some(PID));
    program_from(&mut states, status(Program::Done), Some(PID));

    assert_eq!(
        states.told_state(Running, Some(started("w1"))),
        Some(Running)
    );
}

#[test]
fn a_report_with_no_pid_never_takes_another_agents_pid_from_the_hooks() {
    let mut states = AgentState::of_session();
    states.apply_report(&from_agent(Idle, "claude"), Some(77), false);

    program_from(&mut states, named(Program::Working, "codex"), None);

    assert!(!states.tracked_pids().contains(&77));
}

#[test]
fn a_child_record_naming_the_hooks_agent_never_gives_another_agents_hold_its_pid() {
    let mut states = AgentState::of_session();
    states.apply_report(&from_agent(Idle, "claude"), Some(77), false);
    program_from(&mut states, named(Program::Working, "codex"), None);

    program_from(&mut states, child(Program::Working, "task1"), None);

    assert!(!states.tracked_pids().contains(&77));
}
