use super::*;
use crate::control::LONGEST_WORKERS_OUT;

fn listed(ids: &[&str]) -> Vec<WorkerReport> {
    ids.iter()
        .map(|id| WorkerReport::new(id, WorkerPhase::Working))
        .collect()
}

/// As a resuming agent reports: its Done says it takes another turn.
fn resuming(state: ReportedState) -> SessionStateReport {
    SessionStateReport {
        resumes_after_workers: Some(state == Done),
        background_shells: Some(Vec::new()),
        ..report(state)
    }
}

fn resuming_worker(state: ReportedState, worker: WorkerReport) -> SessionStateReport {
    SessionStateReport {
        worker: Some(worker),
        ..resuming(state)
    }
}

fn plain(id: &str, phase: WorkerPhase) -> WorkerReport {
    WorkerReport::new(id, phase)
}

fn turn_start() -> SessionStateReport {
    SessionStateReport {
        starts_turn: Some(true),
        ..resuming(Running)
    }
}

fn stop_listing(out: &[&str], shells: &[i32]) -> SessionStateReport {
    SessionStateReport {
        background_shells: Some(shells.to_vec()),
        resumes_after_workers: Some(true),
        workers_out: Some(listed(out)),
        ..report(Done)
    }
}

fn cancelled(id: &str) -> WorkerReport {
    WorkerReport {
        wakes_agent: Some(false),
        ..WorkerReport::new(id, WorkerPhase::Ended)
    }
}

fn background_shell(id: &str) -> WorkerReport {
    WorkerReport {
        is_background_shell: Some(true),
        ..WorkerReport::new(id, WorkerPhase::Working)
    }
}

fn dones(meant: &[Option<ReportedState>]) -> usize {
    meant.iter().filter(|state| **state == Some(Done)).count()
}

#[test]
fn the_woken_turns_stop_pays_the_done_rather_than_the_last_shell_out() {
    let mut states = AgentState::of_session();
    let mut meant = vec![states.told(SessionStateReport {
        background_shells: Some(vec![500]),
        ..resuming(Done)
    })];
    meant.extend(states.apply_shell_exit(500));
    assert_eq!(states.state(), Some(Running));

    meant.push(states.told(resuming(Running)));
    meant.push(states.told(resuming(Done)));
    assert_eq!(states.state(), Some(Done));
    assert_eq!(dones(&meant), 1);
}

#[test]
fn a_woken_turn_that_only_stops_still_pays_once() {
    let mut states = AgentState::of_session();
    states.told(SessionStateReport {
        background_shells: Some(vec![500]),
        ..resuming(Done)
    });
    assert_eq!(states.apply_shell_exit(500), [None]);
    assert_eq!(states.told(resuming(Done)), Some(Done));
}

#[test]
fn the_last_subagent_out_leaves_the_done_to_the_turn_its_end_starts() {
    let mut states = AgentState::of_session();
    states.told(resuming_worker(Running, plain("w1", WorkerPhase::Started)));
    assert_eq!(states.told(resuming(Done)), Some(Running));
    assert_eq!(states.told(resuming_worker(Running, ended("w1"))), None);
    assert_eq!(states.state(), Some(Running));
    assert_eq!(states.told(resuming(Done)), Some(Done));
}

#[test]
fn a_worker_out_in_the_woken_turn_leaves_its_stop_to_pay() {
    let mut states = AgentState::of_session();
    states.told(SessionStateReport {
        background_shells: Some(vec![500]),
        ..resuming(Done)
    });
    states.apply_shell_exit(500);
    assert_eq!(
        states.told(resuming_worker(Running, plain("w2", WorkerPhase::Started))),
        Some(Running)
    );
    assert_eq!(
        states.told(resuming_worker(Running, ended("w2"))),
        Some(Running)
    );
    assert_eq!(states.state(), Some(Running));
    assert_eq!(states.told(resuming(Done)), Some(Done));
}

#[test]
fn a_subagent_start_landing_after_the_stop_leaves_the_done_to_the_woken_turn() {
    let mut states = AgentState::of_session();
    assert_eq!(states.told(resuming(Done)), Some(Done));
    assert_eq!(
        states.told(resuming_worker(Running, plain("w1", WorkerPhase::Started))),
        Some(Running)
    );
    assert_eq!(states.told(resuming_worker(Running, ended("w1"))), None);
    assert_eq!(states.state(), Some(Running));
    assert_eq!(states.told(resuming(Done)), Some(Done));
}

#[test]
fn a_stop_listing_nothing_out_pays_the_done_though_an_end_never_came() {
    let mut states = AgentState::of_session();
    states.told(resuming_worker(Running, plain("w1", WorkerPhase::Started)));
    assert_eq!(states.told(stop_listing(&["w1"], &[])), Some(Running));
    assert_eq!(states.told(stop_listing(&[], &[])), Some(Done));
    assert!(states.workers_out().is_empty());

    assert_eq!(states.told(resuming_worker(Running, ended("w1"))), None);
    assert_eq!(states.state(), Some(Done));
}

#[test]
fn a_stop_listing_a_worker_whose_start_has_not_landed_holds_the_done() {
    let mut states = AgentState::of_session();
    assert_eq!(states.told(stop_listing(&["w1"], &[])), Some(Running));
    assert_eq!(states.workers_out(), ["w1"]);
    states.told(resuming_worker(Running, plain("w1", WorkerPhase::Working)));
    assert_eq!(
        states.told(resuming_worker(Running, plain("w1", WorkerPhase::Started))),
        Some(Running)
    );
    assert_eq!(states.entry.roster.workers[0].occurrences, 1);

    assert_eq!(states.told(resuming_worker(Running, ended("w1"))), None);
    assert_eq!(states.state(), Some(Running));
    assert_eq!(states.told(stop_listing(&[], &[])), Some(Done));
}

#[test]
fn a_stop_keeps_only_the_workers_it_lists_and_those_after_it_by_hook() {
    let mut states = AgentState::of_session();
    states.told(resuming_worker(Running, plain("w1", WorkerPhase::Started)));
    states.told(resuming_worker(Running, plain("w2", WorkerPhase::Started)));
    assert_eq!(states.told(stop_listing(&["w2"], &[])), Some(Running));
    assert_eq!(states.workers_out(), ["w2"]);
    states.told(resuming_worker(Running, plain("w3", WorkerPhase::Started)));
    assert_eq!(states.workers_out(), ["w2", "w3"]);
}

#[test]
fn a_stop_keeps_the_foreground_worker_of_a_worker_it_lists_and_that_workers_prompt() {
    let mut states = AgentState::of_session();
    states.told(resuming_worker(
        Running,
        plain("review", WorkerPhase::Started),
    ));
    states.told(resuming_worker(
        Running,
        plain("angle", WorkerPhase::Started),
    ));
    let prompt = WorkerReport {
        parent_id: Some("review".to_owned()),
        ..plain("angle", WorkerPhase::Working)
    };
    states.told(resuming_worker(Attention, prompt));
    states.told(stop_listing(&["review"], &[]));
    assert_eq!(states.workers_out(), ["review", "angle"]);
    assert_eq!(states.state(), Some(Attention));
}

#[test]
fn a_stop_drops_a_worker_under_one_it_no_longer_lists() {
    let mut states = AgentState::of_session();
    states.told(resuming_worker(
        Running,
        plain("review", WorkerPhase::Started),
    ));
    let child = WorkerReport {
        parent_id: Some("review".to_owned()),
        ..plain("angle", WorkerPhase::Working)
    };
    states.told(resuming_worker(Running, child));
    assert_eq!(states.told(stop_listing(&[], &[])), Some(Done));
    assert!(states.workers_out().is_empty());
}

#[test]
fn a_stop_listing_no_shell_drops_the_shells_an_earlier_stop_left() {
    let mut states = AgentState::of_session();
    assert_eq!(states.told(stop_listing(&[], &[500])), Some(Running));
    assert_eq!(states.told(stop_listing(&[], &[500])), Some(Running));
    assert_eq!(states.told(stop_listing(&[], &[])), Some(Done));
    assert!(states.workers_out().is_empty());
}

#[test]
fn a_shell_the_stop_lists_is_counted_as_a_shell_and_goes_when_no_longer_listed() {
    let mut states = AgentState::of_session();
    let stop = SessionStateReport {
        resumes_after_workers: Some(true),
        workers_out: Some(vec![background_shell("b1")]),
        ..report(Done)
    };
    assert_eq!(states.told(stop), Some(Running));
    let workers = &states.entry.roster.workers;
    assert_eq!(workers.len(), 1);
    assert!(workers[0].is_background_shell());
    assert_eq!(states.told(stop_listing(&[], &[])), Some(Done));
}

#[test]
fn a_stop_takes_back_the_prompt_of_a_worker_it_no_longer_lists() {
    let mut states = AgentState::of_session();
    states.told(resuming_worker(Running, plain("w1", WorkerPhase::Started)));
    assert_eq!(
        states.told(resuming_worker(
            Attention,
            plain("w1", WorkerPhase::Working)
        )),
        Some(Attention)
    );
    assert_eq!(states.told(stop_listing(&[], &[])), Some(Done));
}

#[test]
fn a_cancelled_last_worker_wakes_no_turn_so_its_end_pays_the_done() {
    let mut states = AgentState::of_session();
    states.told(resuming_worker(Running, plain("w1", WorkerPhase::Started)));
    assert_eq!(states.told(resuming(Done)), Some(Running));
    assert_eq!(
        states.told(resuming_worker(Running, cancelled("w1"))),
        Some(Done)
    );
}

#[test]
fn a_cancelled_last_worker_leaves_the_done_to_a_turn_an_earlier_end_woke() {
    let mut states = AgentState::of_session();
    states.told(resuming_worker(Running, plain("w1", WorkerPhase::Started)));
    states.told(resuming_worker(Running, plain("w2", WorkerPhase::Started)));
    assert_eq!(states.told(resuming(Done)), Some(Running));
    states.told(resuming_worker(Running, ended("w1")));
    assert_eq!(states.told(resuming_worker(Running, cancelled("w2"))), None);
    assert_eq!(states.told(resuming(Done)), Some(Done));
}

#[test]
fn a_cancelled_last_worker_after_the_woken_turn_stopped_pays_the_done() {
    let mut states = AgentState::of_session();
    states.told(resuming_worker(Running, plain("w1", WorkerPhase::Started)));
    states.told(resuming_worker(Running, plain("w2", WorkerPhase::Started)));
    states.told(resuming(Done));
    states.told(resuming_worker(Running, ended("w1")));
    states.told(resuming(Running));
    assert_eq!(states.told(resuming(Done)), Some(Running));
    assert_eq!(
        states.told(resuming_worker(Running, cancelled("w2"))),
        Some(Done)
    );
}

#[test]
fn a_cancelled_last_worker_during_the_woken_turn_leaves_the_done_to_that_turns_stop() {
    let mut states = AgentState::of_session();
    let mut meant = vec![
        states.told(resuming_worker(Running, plain("c1", WorkerPhase::Started))),
        states.told(resuming_worker(Running, plain("c2", WorkerPhase::Started))),
        states.told(SessionStateReport {
            workers_out: Some(listed(&["c1", "c2"])),
            ..resuming(Done)
        }),
        states.told(resuming_worker(Running, ended("c1"))),
        states.told(resuming(Running)),
        states.told(resuming_worker(Running, cancelled("c2"))),
    ];
    assert_eq!(states.state(), Some(Running));
    meant.push(states.told(SessionStateReport {
        workers_out: Some(Vec::new()),
        ..resuming(Done)
    }));
    assert_eq!(dones(&meant), 1);
}

#[test]
fn a_worker_out_at_the_stop_stays_out_across_the_next_prompt() {
    let in_conversation = |report: SessionStateReport, id: &str| SessionStateReport {
        conversation_id: Some(id.to_owned()),
        ..report
    };
    let mut states = AgentState::of_session();
    states.told(in_conversation(turn_start(), "P"));
    states.told(in_conversation(resuming(Running), "C"));
    assert_eq!(
        states.told(in_conversation(resuming(Done), "P")),
        Some(Running)
    );
    states.told(in_conversation(turn_start(), "P"));
    assert_eq!(states.workers_out(), ["C"]);
    assert_eq!(
        states.told(in_conversation(resuming(Done), "P")),
        Some(Running)
    );
}

#[test]
fn a_worker_heard_only_in_a_turn_that_never_stopped_goes_at_the_next_prompt() {
    let mut states = AgentState::of_session();
    states.told(resuming_worker(Running, plain("w1", WorkerPhase::Started)));
    states.told(turn_start());
    assert!(states.workers_out().is_empty());
    assert_eq!(states.told(resuming(Done)), Some(Done));
}

#[test]
fn a_stop_with_a_notice_still_queued_leaves_the_done_to_the_turn_it_starts() {
    let mut states = AgentState::of_session();
    states.told(resuming_worker(Running, plain("w1", WorkerPhase::Started)));
    states.told(resuming_worker(Running, ended("w1")));
    let held = states.told(SessionStateReport {
        resumes_after_workers: Some(true),
        workers_out: Some(Vec::new()),
        turn_follows: Some(true),
        ..report(Done)
    });
    assert_eq!(held, Some(Running));
    assert_eq!(states.told(resuming(Running)), Some(Running));
    assert_eq!(states.told(stop_listing(&[], &[])), Some(Done));
}

#[test]
fn a_stop_with_nothing_queued_and_nothing_out_is_done() {
    let mut states = AgentState::of_session();
    states.told(resuming_worker(Running, plain("w1", WorkerPhase::Started)));
    states.told(resuming_worker(Running, ended("w1")));
    assert_eq!(states.told(stop_listing(&[], &[])), Some(Done));
}

#[test]
fn a_worker_silent_since_the_last_stop_goes_at_the_next_prompt() {
    let mut states = AgentState::of_session();
    states.told(resuming_worker(Running, plain("w1", WorkerPhase::Started)));
    assert_eq!(states.told(resuming(Done)), Some(Running));
    states.told(turn_start());
    assert_eq!(states.told(resuming(Done)), Some(Running));
    states.told(turn_start());
    assert!(states.workers_out().is_empty());
    assert_eq!(states.told(resuming(Done)), Some(Done));
}

#[test]
fn a_worker_heard_from_in_the_turn_stays_out_across_the_next_prompt() {
    let mut states = AgentState::of_session();
    states.told(resuming_worker(Running, plain("w1", WorkerPhase::Started)));
    states.told(resuming(Done));
    states.told(turn_start());
    states.told(resuming_worker(Running, plain("w1", WorkerPhase::Working)));
    states.told(resuming(Done));
    states.told(turn_start());
    assert_eq!(states.workers_out(), ["w1"]);
}

#[test]
fn a_stray_end_for_a_worker_not_out_wakes_no_turn() {
    let mut states = AgentState::of_session();
    assert_eq!(
        states.told(SessionStateReport {
            workers_out: Some(listed(&["w2"])),
            ..resuming(Done)
        }),
        Some(Running)
    );
    states.told(resuming_worker(Running, ended("w1")));
    assert_eq!(
        states.told(resuming_worker(Running, cancelled("w2"))),
        Some(Done)
    );
}

#[test]
fn a_stop_over_a_failure_still_marks_its_workers_out() {
    let mut states = AgentState::of_session();
    states.told(resuming_worker(Running, plain("w1", WorkerPhase::Started)));
    states.told(resuming(Error));
    states.told(resuming_worker(Running, plain("w1", WorkerPhase::Started)));
    states.told(resuming(Done));
    states.told(turn_start());
    assert_eq!(states.workers_out(), ["w1"]);
}

#[test]
fn a_listed_subagent_takes_its_kind_from_its_start() {
    let mut states = AgentState::of_session();
    let listed_kind = WorkerReport {
        kind: Some("subagent".to_owned()),
        ..plain("w1", WorkerPhase::Working)
    };
    states.told(SessionStateReport {
        resumes_after_workers: Some(true),
        workers_out: Some(vec![listed_kind]),
        ..report(Done)
    });
    let start = WorkerReport {
        kind: Some("Explore".to_owned()),
        ..plain("w1", WorkerPhase::Started)
    };
    states.told(resuming_worker(Running, start));
    assert_eq!(
        states.entry.roster.workers[0].kind.as_deref(),
        Some("Explore")
    );
}

#[test]
fn the_agents_own_prompt_while_a_stop_is_held_is_no_turn_underway() {
    let mut states = AgentState::of_session();
    states.told(resuming_worker(Running, plain("w1", WorkerPhase::Started)));
    states.told(resuming(Done));
    states.told(resuming(Attention));
    assert_eq!(
        states.told(resuming_worker(Running, cancelled("w1"))),
        Some(Done)
    );
}

#[test]
fn a_stop_listing_every_one_of_many_workers_keeps_them_all() {
    let mut states = AgentState::of_session();
    let ids: Vec<String> = (1..=70).map(|number| format!("w{number}")).collect();
    for id in &ids {
        states.told(resuming_worker(Running, plain(id, WorkerPhase::Started)));
    }
    let names: Vec<&str> = ids.iter().map(String::as_str).collect();
    states.told(SessionStateReport {
        resumes_after_workers: Some(true),
        workers_out: Some(listed(&names)),
        ..report(Done)
    });
    for id in &ids[..69] {
        states.told(resuming_worker(Running, ended(id)));
    }
    assert!(!states.workers_out().is_empty());
}

#[test]
fn a_list_cut_at_its_limit_takes_nobody_off() {
    let mut states = AgentState::of_session();
    states.told(resuming_worker(Running, plain("w0", WorkerPhase::Started)));
    let full: Vec<WorkerReport> = (1..=LONGEST_WORKERS_OUT)
        .map(|number| plain(&format!("l{number}"), WorkerPhase::Working))
        .collect();
    states.told(SessionStateReport {
        resumes_after_workers: Some(true),
        workers_out: Some(full),
        ..report(Done)
    });
    assert!(states.workers_out().iter().any(|id| id == "w0"));
}

#[test]
fn a_prompt_keeps_the_workers_overflowed_past_the_limit_that_a_stop_saw_out() {
    let mut states = AgentState::of_session();
    let ids: Vec<String> = (1..=70).map(|number| format!("w{number}")).collect();
    for id in &ids {
        states.told(resuming_worker(Running, plain(id, WorkerPhase::Started)));
    }
    states.told(resuming(Done));
    states.told(turn_start());
    for id in &ids[..69] {
        states.told(resuming_worker(Running, ended(id)));
    }
    assert_eq!(states.told(resuming(Done)), Some(Running));
}

#[test]
fn a_shell_every_stop_finds_alive_stays_out_across_each_prompt() {
    let mut states = AgentState::of_session();
    for _ in 0..3 {
        states.told(SessionStateReport {
            background_shells: Some(vec![500]),
            ..report(Done)
        });
        states.told(turn_start());
        let pids: Vec<Option<i32>> = states
            .entry
            .roster
            .workers
            .iter()
            .map(|worker| worker.pid)
            .collect();
        assert_eq!(pids, [Some(500)]);
    }
}

#[test]
fn a_shell_every_list_names_stays_out_across_each_prompt() {
    let mut states = AgentState::of_session();
    for _ in 0..3 {
        states.told(SessionStateReport {
            resumes_after_workers: Some(true),
            workers_out: Some(vec![background_shell("b1")]),
            ..report(Done)
        });
        states.told(turn_start());
        assert_eq!(states.workers_out(), ["b1"]);
    }
}
