mod background_shells;
mod background_workers;
mod claude_capture;
mod program_records;
mod program_status;
mod resuming_agents;
mod roster_limit;
mod worker_prompts;

use std::sync::OnceLock;
use std::time::Duration;

use super::*;
use crate::control::SessionStateReport;

const PID: i32 = 99;

/// A fixed origin, so a test's times are seconds after it.
pub(in crate::sessions) fn at(second: f64) -> ContinuousInstant {
    static ORIGIN: OnceLock<ContinuousInstant> = OnceLock::new();
    *ORIGIN.get_or_init(ContinuousInstant::now) + Duration::from_secs_f64(second)
}

pub(in crate::sessions) fn report(state: ReportedState) -> SessionStateReport {
    SessionStateReport::new(state)
}

pub(in crate::sessions) fn with_worker(
    state: ReportedState,
    worker: WorkerReport,
) -> SessionStateReport {
    SessionStateReport {
        worker: Some(worker),
        ..report(state)
    }
}

pub(super) fn paused(id: &str) -> WorkerReport {
    WorkerReport {
        is_paused: true,
        ..WorkerReport::new(id, WorkerPhase::Working)
    }
}

pub(super) fn under(parent: &str, worker: WorkerReport) -> WorkerReport {
    WorkerReport {
        parent_id: Some(parent.to_owned()),
        ..worker
    }
}

fn message_of(states: &AgentState) -> Option<Message> {
    states.note().and_then(|note| note.message.clone())
}

fn with_message(state: ReportedState, message: &str) -> SessionStateReport {
    SessionStateReport {
        message: Some(message.to_owned()),
        ..report(state)
    }
}

pub(in crate::sessions) fn started(id: &str) -> WorkerReport {
    WorkerReport {
        kind: Some("Explore".to_owned()),
        ..WorkerReport::new(id, WorkerPhase::Started)
    }
}

pub(in crate::sessions) fn working(id: &str) -> WorkerReport {
    WorkerReport {
        kind: Some("Explore".to_owned()),
        ..WorkerReport::new(id, WorkerPhase::Working)
    }
}

pub(in crate::sessions) fn ended(id: &str) -> WorkerReport {
    WorkerReport::new(id, WorkerPhase::Ended)
}

pub(in crate::sessions) fn named(state: ProgramState, app: &str) -> ProgramStatus {
    ProgramStatus {
        app: Some(app.to_owned()),
        ..ProgramStatus::new(state)
    }
}

pub(in crate::sessions) fn worded(status: ProgramStatus, message: &str) -> ProgramStatus {
    ProgramStatus {
        message: Some(message.to_owned()),
        ..status
    }
}

pub(in crate::sessions) fn from_agent(state: ReportedState, agent_id: &str) -> SessionStateReport {
    SessionStateReport {
        agent_id: Some(agent_id.to_owned()),
        ..report(state)
    }
}

impl AgentState {
    fn state(&self) -> Option<ReportedState> {
        self.entry.state
    }

    /// A report about the pane, not looked at, from `PID`; what it moved to,
    /// `None` where it was only bookkeeping.
    fn told(&mut self, report: SessionStateReport) -> Option<ReportedState> {
        self.apply_report(&report, Some(PID), false)
            .map(|note| note.state)
    }

    fn told_state(
        &mut self,
        state: ReportedState,
        worker: Option<WorkerReport>,
    ) -> Option<ReportedState> {
        self.told(SessionStateReport {
            worker,
            ..report(state)
        })
    }

    fn workers_out(&self) -> Vec<String> {
        self.entry
            .roster
            .workers
            .iter()
            .map(|worker| worker.id.clone())
            .collect()
    }

    fn note(&self) -> Option<&Note> {
        self.entry.note.as_ref()
    }

    fn pid(&self) -> Option<i32> {
        self.entry.pid
    }

    /// Nothing showing and nothing out; a stamp and a note outlive the state
    /// they were about, so neither counts.
    fn shows_nothing(&self) -> bool {
        self.entry.state.is_none() && self.entry.roster.workers.is_empty()
    }

    /// What each worker's end meant, applied as the poll's sweep applies it.
    fn apply_shell_exit(&mut self, pid: i32) -> Vec<Option<ReportedState>> {
        self.endings_of_shell(pid)
            .into_iter()
            .map(|ending| {
                self.apply_report(&with_worker(Running, ending), None, false)
                    .map(|note| note.state)
            })
            .collect()
    }
}

use ReportedState::{Attention, Done, Error, Idle, Running};

#[test]
fn done_is_about_the_user_and_clears_when_seen() {
    let mut states = AgentState::of_session();
    states.apply_report(&report(Done), None, false);
    assert_eq!(states.state(), Some(Done));
    states.mark_seen();
    assert_eq!(states.state(), None);
    states.apply_report(&report(Done), None, true);
    assert_eq!(states.state(), None);
}

#[test]
fn working_and_waiting_stay_while_the_user_looks() {
    let mut a = AgentState::of_session();
    let mut b = AgentState::of_session();
    a.apply_report(&report(Running), Some(10), true);
    b.apply_report(&report(Attention), Some(11), true);
    a.mark_seen();
    b.mark_seen();
    assert_eq!(a.state(), Some(Running));
    assert_eq!(b.state(), Some(Attention));
    assert_eq!(a.tracked_pids(), [10]);
    assert_eq!(b.tracked_pids(), [11]);
}

#[test]
fn a_clear_after_an_interrupted_turn_leaves_the_pane_idle() {
    let mut states = AgentState::of_session();
    let turn = SessionStateReport {
        starts_turn: true,
        ..report(Running)
    };
    states.apply_report(&turn, Some(10), true);
    states.apply_report(&report(Idle), Some(10), true);
    let start = SessionStateReport {
        starts_session: true,
        ..report(Idle)
    };
    states.apply_report(&start, Some(10), true);
    assert_eq!(states.state(), None);
}

#[test]
fn failed_survives_a_look_and_the_process_that_failed_and_goes_on_a_report_or_a_clear() {
    let mut states = AgentState::of_session();
    states.apply_report(&report(Error), Some(7), true);
    assert_eq!(states.state(), Some(Error));
    states.mark_seen();
    assert_eq!(states.state(), Some(Error));
    states.note_process_gone(7);
    assert_eq!(states.state(), Some(Error));
    states.apply_report(&report(Running), Some(8), true);
    assert_eq!(states.state(), Some(Running));

    let mut other = AgentState::of_session();
    other.apply_report(&report(Error), Some(9), false);
    other.clear_state();
    assert_eq!(other.state(), None);
}

#[test]
fn the_source_clears_waiting_by_reporting_again_and_a_pid_survives_a_report_without_one() {
    let mut states = AgentState::of_session();
    states.apply_report(&report(Attention), Some(7), false);
    states.apply_report(&report(Running), None, false);
    assert_eq!(states.state(), Some(Running));
    assert_eq!(states.pid(), Some(7));
    states.apply_report(&report(Idle), None, false);
    assert_eq!(states.state(), None);
    assert!(states.tracked_pids().is_empty());
}

#[test]
fn engine_activity_never_downgrades_a_reported_state() {
    let mut a = AgentState::of_session();
    a.apply_report(&report(Running), None, false);
    a.note_activity(false);
    assert_eq!(a.state(), Some(Running));

    let mut b = AgentState::of_session();
    b.note_activity(false);
    assert_eq!(b.state(), Some(Done));
    let mut seen = AgentState::of_session();
    seen.note_activity(true);
    assert_eq!(seen.state(), None);
}

#[test]
fn a_finished_command_outranks_a_report() {
    let mut a = AgentState::of_session();
    a.apply_report(&report(Running), Some(5), false);
    a.note_command_finished(Some(0), false);
    assert_eq!(a.state(), Some(Done));
    assert!(a.tracked_pids().is_empty());

    let mut b = AgentState::of_session();
    b.apply_report(&report(Attention), Some(6), true);
    b.note_command_finished(Some(0), true);
    assert_eq!(b.state(), None);
}

#[test]
fn a_non_zero_exit_is_failed_and_outlives_an_unseen_done_and_only_a_clear_takes_it() {
    let mut a = AgentState::of_session();
    a.note_command_finished(Some(0), false);
    a.note_command_finished(Some(2), false);
    assert_eq!(a.state(), Some(Error));
    a.note_command_finished(Some(0), false);
    assert_eq!(a.state(), Some(Error));
    a.note_command_finished(Some(130), false);
    assert_eq!(a.state(), Some(Error));

    let mut b = AgentState::of_session();
    b.note_command_finished(Some(130), false);
    assert_eq!(b.state(), Some(Done));

    let mut worktree = AgentState::of_worktree();
    worktree.apply_report(&report(Error), None, false);
    assert_eq!(worktree.state(), Some(Error));
    a.mark_seen();
    worktree.mark_seen();
    assert_eq!((a.state(), worktree.state()), (Some(Error), Some(Error)));
    a.clear_by_user();
    worktree.clear_by_user();
    assert_eq!((a.state(), worktree.state()), (None, None));
}

#[test]
fn a_gone_process_takes_working_and_waiting_but_not_done() {
    let mut a = AgentState::of_session();
    let mut worktree = AgentState::of_worktree();
    let mut b = AgentState::of_session();
    a.apply_report(&report(Running), Some(42), false);
    worktree.apply_report(&report(Attention), Some(42), false);
    b.apply_report(&report(Done), None, false);
    for states in [&mut a, &mut worktree, &mut b] {
        states.note_process_gone(42);
    }
    assert_eq!(a.state(), None);
    assert_eq!(worktree.state(), None);
    assert_eq!(b.state(), Some(Done));
    assert!(a.tracked_pids().is_empty() && worktree.tracked_pids().is_empty());
}

#[test]
fn a_state_that_moves_is_stamped_and_one_that_repeats_is_not() {
    let mut states = AgentState::of_session();
    states.change_and_stamp(at(0.0), |it| {
        it.apply_report(&report(Running), Some(1), false)
    });
    assert_eq!(states.since(), Some(at(0.0)));
    states.change_and_stamp(at(60.0), |it| {
        it.apply_report(&report(Running), Some(1), false)
    });
    assert_eq!(states.since(), Some(at(0.0)));
    states.change_and_stamp(at(90.0), |it| it.apply_report(&report(Done), None, false));
    assert_eq!(states.since(), Some(at(90.0)));
}

#[test]
fn going_back_to_nothing_is_stamped_too_and_drops_the_note() {
    let mut states = AgentState::of_session();
    states.apply_report(&with_message(Attention, "Needs Bash"), Some(1), false);
    assert_eq!(
        states.note().and_then(|note| note.message.clone()),
        Some(Message::Words("Needs Bash".to_owned()))
    );
    states.change_and_stamp(at(0.0), |it| {
        it.mark_seen();
        it.apply_report(&report(Idle), None, false);
    });
    assert_eq!(states.state(), None);
    assert_eq!(states.since(), Some(at(0.0)));
    assert_eq!(states.note(), None);
}

#[test]
fn a_note_carries_the_state_it_arrived_with() {
    let mut states = AgentState::of_session();
    let timed = SessionStateReport {
        duration: Some(194.0),
        ..report(Done)
    };
    states.apply_report(&timed, None, false);
    let note = states.note().unwrap();
    assert_eq!(note.state, Done);
    assert_eq!(note.duration, Some(Duration::from_secs(194)));
    assert!(states.standing_note().is_some());
    states.apply_report(&report(Attention), None, false);
    assert_eq!(states.note().map(|note| note.state), Some(Attention));
}

#[test]
fn a_note_stops_standing_once_an_engine_signal_moves_the_state() {
    let mut states = AgentState::of_session();
    states.apply_report(&with_message(Running, "building"), Some(1), false);
    states.note_command_finished(Some(0), false);
    assert_eq!(states.state(), Some(Done));
    assert_eq!(states.standing_note(), None);
}

#[test]
fn a_report_about_a_shown_tab_leaves_no_note() {
    let mut states = AgentState::of_session();
    let timed = SessionStateReport {
        duration: Some(3.0),
        ..report(Done)
    };
    states.apply_report(&timed, None, true);
    assert_eq!(states.state(), None);
    assert_eq!(states.note(), None);
}

#[test]
fn clearing_by_hand_takes_everything_for_the_key() {
    let mut a = AgentState::of_session();
    let mut worktree = AgentState::of_worktree();
    a.apply_report(&report(Running), Some(1), false);
    worktree.apply_report(&report(Attention), Some(2), false);
    a.clear_by_user();
    worktree.clear_by_user();
    assert!(a.shows_nothing() && a.tracked_pids().is_empty());
    assert!(worktree.shows_nothing() && worktree.tracked_pids().is_empty());
}

#[test]
fn a_question_is_noted_for_the_app_to_word() {
    let mut states = AgentState::of_session();
    let question = SessionStateReport {
        asks_question: true,
        message: Some("Claude needs your permission".to_owned()),
        ..report(Attention)
    };
    let note = states.apply_report(&question, None, false).unwrap();
    assert_eq!(note.message, Some(Message::AgentQuestion));
}
