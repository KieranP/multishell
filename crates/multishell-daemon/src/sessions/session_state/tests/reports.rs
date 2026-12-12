mod copilot_workers;
mod repeat_reports;
mod resuming_agents;

use super::*;
use crate::sessions::agent_states::AgentState;
use crate::sessions::agent_states::tests::{ended, started, working};
use ReportedState::{Attention, Done, Idle, Running};

/// What the app could raise a banner for: a move it is told of, loud, to
/// a state a banner is ever about.
pub(super) fn banners(news: &[StateNews]) -> Vec<SessionState> {
    news.iter()
        .filter(|news| !news.is_silent && news.state != SessionState::Running)
        .map(|news| news.state)
        .collect()
}

pub(super) fn from_claude(state: ReportedState) -> SessionStateReport {
    SessionStateReport {
        agent_id: Some("claude".to_owned()),
        ..report(state)
    }
}

pub(super) fn with_worker(state: ReportedState, worker: WorkerReport) -> SessionStateReport {
    SessionStateReport {
        worker: Some(worker),
        ..from_claude(state)
    }
}

fn typed_at_the_prompt(command: &str, pid: Option<i32>) -> SessionStateReport {
    SessionStateReport {
        command: Some(command.to_owned()),
        is_from_shell_integration: Some(true),
        ..for_pane(Running, pid)
    }
}

#[test]
fn a_report_about_a_live_session_colours_it_and_looking_is_not_answering() {
    let mut keeper = StateKeeper::new(None);
    keeper.take(report(Running));
    assert_eq!(keeper.state(), Some(SessionState::Running));
    assert!(keeper.summary(at(0.0)).is_agent_working);

    keeper.take(report(Attention));
    keeper.set_seen(true, at(0.0));
    assert_eq!(keeper.state(), Some(SessionState::Waiting));

    keeper.take(report(Done));
    assert_eq!(keeper.state(), None);
}

#[test]
fn a_plain_command_running_is_no_agent_still_working() {
    let mut keeper = StateKeeper::new(None);
    keeper.take(typed_at_the_prompt("make", None));
    assert_eq!(keeper.state(), Some(SessionState::Running));
    assert!(!keeper.summary(at(0.0)).is_agent_working);

    keeper.take(from_claude(Running));
    assert!(keeper.summary(at(0.0)).is_agent_working);
}

#[test]
fn an_agent_typed_at_the_prompt_with_no_hooks_counts_as_working() {
    let mut keeper = StateKeeper::new(None);
    keeper.take(typed_at_the_prompt("codex", None));
    assert!(keeper.summary(at(0.0)).is_agent_working);
}

#[test]
fn a_report_naming_only_a_directory_marks_the_worktree_until_it_is_seen() {
    let mut worktree = AgentState::of_worktree();
    worktree.apply_report(&report(Attention), None, false);
    assert_eq!(worktree.shown_state(), Some(SessionState::Waiting));
    worktree.apply_report(&report(Done), None, false);
    assert_eq!(worktree.shown_state(), Some(SessionState::Done));
    worktree.mark_seen();
    assert_eq!(worktree.shown_state(), None);
}

#[test]
fn a_report_naming_the_daemons_own_pid_still_names_its_agent_with_no_process_to_poll() {
    let own = i32::try_from(std::process::id()).unwrap();
    let mut keeper = StateKeeper::new(None);
    keeper.take(SessionStateReport {
        pid: Some(own),
        ..from_claude(Running)
    });
    assert_eq!(keeper.state(), Some(SessionState::Running));
    assert_eq!(keeper.agent().as_deref(), Some("claude"));
    assert!(keeper.watched_pids().is_empty());
}

#[test]
fn a_worker_tick_raises_no_second_banner_for_a_prompt_already_up() {
    let mut keeper = StateKeeper::new(None);
    let mut news = keeper.take(with_worker(Running, started("w1")));
    news.extend(keeper.take(SessionStateReport {
        message: Some("Needs Bash".to_owned()),
        ..report(Attention)
    }));
    assert_eq!(banners(&news), [SessionState::Waiting]);
    assert_eq!(news.last().unwrap().message.as_deref(), Some("Needs Bash"));

    let tick = keeper.take(with_worker(Running, ended("w1")));

    assert!(banners(&tick).is_empty(), "{tick:?}");
    assert_eq!(keeper.state(), Some(SessionState::Waiting));
    let detail = keeper.summary(at(0.0)).detail;
    assert_eq!(detail.message.as_deref(), Some("Needs Bash"));
}

#[test]
fn a_worker_out_over_a_done_is_work_and_the_last_one_out_brings_the_done_back_once() {
    let mut keeper = StateKeeper::new(None);
    let mut news = keeper.take(from_claude(Running));
    news.extend(keeper.take(from_claude(Done)));
    assert_eq!(keeper.state(), Some(SessionState::Done));
    assert_eq!(banners(&news), [SessionState::Done]);

    let start = with_worker(Running, started("w1"));
    news.extend(keeper.take_report(&start, at(1.0), nothing_gone));
    assert_eq!(keeper.state(), Some(SessionState::Running));
    let workers = keeper.summary(at(1.0)).detail.workers;
    assert_eq!(
        workers
            .iter()
            .map(|it| it.kind.as_deref())
            .collect::<Vec<_>>(),
        [Some("Explore")]
    );
    assert!(workers[0].age.is_some());

    news.extend(keeper.take(with_worker(Running, ended("w1"))));
    assert!(keeper.worker_ids().is_empty());
    assert_eq!(keeper.state(), Some(SessionState::Done));
    assert_eq!(banners(&news), [SessionState::Done, SessionState::Done]);
}

#[test]
fn a_worker_reported_by_directory_alone_keeps_the_worktree_working() {
    let mut worktree = AgentState::of_worktree();
    worktree.apply_report(&with_worker(Running, working("w2")), None, false);
    assert_eq!(worktree.shown_state(), Some(SessionState::Running));
    assert_eq!(worker_ids(&worktree), ["w2"]);
    worktree.apply_report(&with_worker(Running, ended("w2")), None, false);
    assert!(worker_ids(&worktree).is_empty());
}

fn worker_ids(states: &AgentState) -> Vec<String> {
    states
        .worker_summaries(at(0.0))
        .into_iter()
        .map(|worker| worker.id)
        .collect()
}

#[test]
fn launching_an_agent_flashes_then_idles_until_a_prompt_drives_its_own_states() {
    let mut keeper = StateKeeper::new(None);
    keeper.take(report(Running));
    assert_eq!(keeper.state(), Some(SessionState::Running));
    keeper.take(report(Idle));
    assert_eq!(keeper.state(), None);
    keeper.take(report(Running));
    assert_eq!(keeper.state(), Some(SessionState::Running));
    keeper.take(SessionStateReport {
        message: Some("Needs Bash".to_owned()),
        ..report(Attention)
    });
    assert_eq!(keeper.state(), Some(SessionState::Waiting));
    keeper.take(report(Done));
    assert_eq!(keeper.state(), Some(SessionState::Done));
}

#[test]
fn an_agents_session_start_clears_the_shells_own_working() {
    let mut keeper = StateKeeper::new(None);
    keeper.take(typed_at_the_prompt("claude", Some(4242)));
    keeper.take(SessionStateReport {
        starts_session: Some(true),
        ..report(Idle)
    });
    assert_eq!(keeper.state(), None);
}
