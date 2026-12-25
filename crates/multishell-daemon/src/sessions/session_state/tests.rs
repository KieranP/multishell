mod program_status;
mod reports;

use std::collections::HashSet;

use super::*;
use crate::control::{ReportedState, WorkerPhase, WorkerReport};
use crate::protocol::SessionState;
use crate::sessions::agent_states::tests::{at, report};

pub(super) fn nothing_gone(_pid: i32) -> bool {
    false
}

impl StateKeeper {
    /// A report at the first second, no process having gone.
    pub(super) fn take(&mut self, report: SessionStateReport) -> Vec<StateNews> {
        self.take_report(&report, at(0.0), nothing_gone)
    }

    pub(super) fn summary(&self, now: ContinuousInstant) -> SessionSummary {
        let mut summary = SessionSummary::default();
        self.fill(&mut summary, now);
        summary
    }

    pub(super) fn state(&self) -> Option<SessionState> {
        self.summary(at(0.0)).state
    }

    pub(super) fn agent(&self) -> Option<String> {
        self.summary(at(0.0)).agent
    }

    pub(super) fn worker_ids(&self) -> Vec<String> {
        self.summary(at(0.0))
            .detail
            .workers
            .into_iter()
            .map(|worker| worker.id)
            .collect()
    }
}

pub(super) fn for_pane(state: ReportedState, pid: Option<i32>) -> SessionStateReport {
    SessionStateReport {
        pid,
        ..report(state)
    }
}

#[test]
fn a_reported_process_that_exits_clears_working_and_leaves_nothing_to_poll() {
    let mut keeper = StateKeeper::new(None);
    keeper.take(for_pane(ReportedState::Running, Some(4242)));
    assert_eq!(keeper.state(), Some(SessionState::Running));
    assert_eq!(keeper.watched_pids(), [4242]);

    keeper.sweep_gone_pids(at(2.0), |pid| pid == 4242);

    assert_eq!(keeper.state(), None);
    assert!(keeper.watched_pids().is_empty());
}

#[test]
fn a_reported_process_still_running_keeps_its_state_through_a_sweep() {
    let mut keeper = StateKeeper::new(None);
    keeper.take(for_pane(ReportedState::Running, Some(4242)));
    keeper.sweep_gone_pids(at(2.0), nothing_gone);
    assert_eq!(keeper.watched_pids(), [4242]);
    assert_eq!(keeper.state(), Some(SessionState::Running));
}

#[test]
fn an_agent_dying_with_its_shell_announces_nothing_whichever_is_swept_first() {
    for (agent, shell) in [(100, 200), (200, 100)] {
        let mut keeper = StateKeeper::new(None);
        keeper.take(for_pane(ReportedState::Running, Some(agent)));
        let stop = SessionStateReport {
            background_shells: Some(vec![shell]),
            ..for_pane(ReportedState::Done, Some(agent))
        };
        keeper.take(stop);
        let news = keeper.sweep_gone_pids(at(2.0), |_| true);
        assert_eq!(keeper.state(), None, "agent {agent}, shell {shell}");
        assert!(news.is_empty(), "agent {agent}, shell {shell}: {news:?}");
    }
}

#[test]
fn an_agent_whose_process_goes_leaves_the_prompt_for_the_tabs_own() {
    let mut keeper = StateKeeper::new(Some("codex".to_owned()));
    let hook = SessionStateReport {
        agent_id: Some("claude".to_owned()),
        ..for_pane(ReportedState::Idle, Some(4242))
    };
    keeper.take(hook);
    assert_eq!(keeper.agent().as_deref(), Some("claude"));
    assert_eq!(keeper.watched_pids(), [4242]);

    keeper.sweep_gone_pids(at(2.0), |pid| pid == 4242);

    assert_eq!(keeper.agent().as_deref(), Some("codex"));
    assert!(keeper.watched_pids().is_empty());
}

#[test]
fn another_agent_run_at_a_tabs_prompt_leaves_the_conversation_the_tab_resumes_alone() {
    let mut keeper = StateKeeper::new(Some("claude".to_owned()));
    for (agent, conversation) in [("claude", "mine"), ("codex", "theirs")] {
        keeper.take(SessionStateReport {
            agent_id: Some(agent.to_owned()),
            resumable_conversation_id: Some(conversation.to_owned()),
            ..for_pane(ReportedState::Running, None)
        });
    }

    let conversation = keeper.summary(at(0.0)).conversation;
    assert_eq!(conversation.as_deref(), Some("mine"));
}

#[test]
fn the_agent_at_the_prompt_is_in_the_directory_it_last_reported_until_it_goes() {
    let hook = |agent: &str, directory: Option<&str>| SessionStateReport {
        agent_id: Some(agent.to_owned()),
        working_directory: directory.map(str::to_owned),
        ..for_pane(ReportedState::Idle, Some(4242))
    };
    let mut keeper = StateKeeper::new(Some("claude".to_owned()));
    assert_eq!(keeper.agent_directory(), None);

    keeper.take(hook("claude", Some("/repos/demo/app")));
    keeper.take(hook("claude", None));
    assert_eq!(keeper.agent_directory(), Some(Path::new("/repos/demo/app")));

    keeper.take(hook("codex", None));
    assert_eq!(keeper.agent_directory(), None, "another agent's");

    keeper.take(hook("codex", Some("/repos/demo")));
    keeper.sweep_gone_pids(at(2.0), |pid| pid == 4242);
    assert_eq!(keeper.agent().as_deref(), Some("claude"));
    assert_eq!(keeper.agent_directory(), None);
}

#[test]
fn a_killed_workers_row_goes_once_its_linger_is_over() {
    let mut keeper = StateKeeper::new(None);
    let launch = SessionStateReport {
        launched: Some(WorkerReport::new("a0", WorkerPhase::Started)),
        ..report(ReportedState::Running)
    };
    keeper.take_report(&launch, at(0.0), nothing_gone);
    let kill = SessionStateReport {
        killed_task_id: Some("a0".to_owned()),
        ..report(ReportedState::Running)
    };
    keeper.take_report(&kill, at(1.0), nothing_gone);
    let workers = keeper.summary(at(1.0)).detail.workers;
    assert_eq!(workers.len(), 1);
    assert!(workers[0].has_failed);
    let due = keeper.next_failed_worker_sweep().unwrap();
    assert_eq!(due, at(1.0) + FAILED_WORKER_LINGERING);

    keeper.remove_failed_workers(due);
    assert_eq!(
        keeper.worker_ids(),
        ["a0"],
        "stamped at the cutoff, not before it"
    );
    keeper.remove_failed_workers(due + std::time::Duration::from_millis(100));
    assert!(keeper.worker_ids().is_empty());
    assert_eq!(keeper.next_failed_worker_sweep(), None);
}

#[test]
fn a_done_in_a_pane_nobody_looks_at_stays_until_it_is_seen() {
    let mut keeper = StateKeeper::new(None);
    keeper.take(report(ReportedState::Done));
    assert_eq!(keeper.state(), Some(SessionState::Done));
    keeper.set_seen(true, at(1.0));
    assert_eq!(keeper.state(), None);
}

#[test]
fn a_done_in_the_pane_being_looked_at_is_seen_at_once() {
    let mut keeper = StateKeeper::new(None);
    keeper.set_seen(true, at(0.0));
    keeper.take(report(ReportedState::Done));
    assert_eq!(keeper.state(), None);
}

#[test]
fn activity_raises_a_dot_only_where_nobody_looks() {
    let mut unseen = StateKeeper::new(None);
    unseen.note_activity(at(0.0));
    assert_eq!(unseen.state(), Some(SessionState::Done));
    let mut seen = StateKeeper::new(None);
    seen.set_seen(true, at(0.0));
    seen.note_activity(at(0.0));
    assert_eq!(seen.state(), None);
}

#[test]
fn clearing_by_hand_drops_a_stale_working_dot_and_its_poll() {
    let mut keeper = StateKeeper::new(None);
    keeper.take(for_pane(ReportedState::Running, Some(4242)));
    keeper.clear(at(1.0));
    assert_eq!(keeper.state(), None);
    assert!(keeper.watched_pids().is_empty());
}

#[test]
fn clearing_by_hand_ends_a_programs_hold_so_its_hooks_move_the_dot_again() {
    let mut keeper = StateKeeper::new(None);
    let working = ProgramStatus {
        app: Some("claude-code".to_owned()),
        ..ProgramStatus::new(super::super::agent_states::ProgramState::Working)
    };
    keeper.take_program_status(&working, None, at(0.0));
    keeper.clear(at(1.0));
    keeper.take(report(ReportedState::Attention));
    assert_eq!(keeper.state(), Some(SessionState::Waiting));
}

#[test]
fn a_report_naming_the_daemons_own_pid_names_none() {
    let own = i32::try_from(std::process::id()).unwrap();
    let mut keeper = StateKeeper::new(None);
    keeper.take(for_pane(ReportedState::Running, Some(own)));
    assert_eq!(keeper.state(), Some(SessionState::Running));
    assert!(keeper.watched_pids().is_empty());
}

#[test]
fn the_summary_ages_the_state_and_its_workers_from_their_stamps() {
    let mut keeper = StateKeeper::new(None);
    let start = SessionStateReport {
        worker: Some(WorkerReport::new("a0", WorkerPhase::Started)),
        ..report(ReportedState::Running)
    };
    keeper.take_report(&start, at(10.0), nothing_gone);
    let detail = keeper.summary(at(25.0)).detail;
    assert_eq!(detail.age, Some(std::time::Duration::from_secs(15)));
    assert_eq!(
        detail.workers.iter().map(|it| it.age).collect::<Vec<_>>(),
        [Some(std::time::Duration::from_secs(15))]
    );
}

#[test]
fn a_question_travels_as_a_flag_for_the_app_to_word() {
    let mut keeper = StateKeeper::new(None);
    let question = SessionStateReport {
        asks_question: true,
        message: Some("Claude needs your permission".to_owned()),
        ..report(ReportedState::Attention)
    };
    let news = keeper.take(question);
    assert_eq!(news.len(), 1);
    assert!(news[0].asks_question && news[0].message.is_none());
    let detail = keeper.summary(at(0.0)).detail;
    assert!(detail.asks_question && detail.message.is_none());
}

#[test]
fn an_idle_report_is_no_news_and_a_silent_one_says_so() {
    let mut keeper = StateKeeper::new(None);
    assert!(keeper.take(report(ReportedState::Idle)).is_empty());
    let silent = SessionStateReport {
        is_silent: true,
        ..report(ReportedState::Attention)
    };
    let news = keeper.take(silent);
    assert_eq!(news.len(), 1);
    assert!(news[0].is_silent);
}

#[test]
fn the_watched_pids_are_the_states_and_the_reported_agents_each_once() {
    let mut keeper = StateKeeper::new(None);
    let hook = SessionStateReport {
        agent_id: Some("claude".to_owned()),
        ..for_pane(ReportedState::Running, Some(7))
    };
    keeper.take(hook);
    let stop = SessionStateReport {
        background_shells: Some(vec![8]),
        ..for_pane(ReportedState::Done, Some(7))
    };
    keeper.take(stop);
    let watched: HashSet<i32> = keeper.watched_pids().into_iter().collect();
    assert_eq!(watched, HashSet::from([7, 8]));
}

fn shell_running(command: &str) -> SessionStateReport {
    SessionStateReport {
        is_from_shell_integration: true,
        command: Some(command.to_owned()),
        ..report(ReportedState::Running)
    }
}

#[test]
fn a_report_outranks_the_typed_agent_which_outranks_the_tabs_own() {
    let mut keeper = StateKeeper::new(Some("gemini".to_owned()));
    assert_eq!(keeper.agent().as_deref(), Some("gemini"));

    keeper.take(shell_running("codex"));
    assert_eq!(keeper.agent().as_deref(), Some("codex"));

    keeper.take(SessionStateReport {
        agent_id: Some("claude".to_owned()),
        ..report(ReportedState::Running)
    });
    assert_eq!(keeper.agent().as_deref(), Some("claude"));
}
