use super::*;

fn plain(id: &str, phase: WorkerPhase) -> WorkerReport {
    WorkerReport::new(id, phase)
}

fn paused(id: &str) -> WorkerReport {
    WorkerReport {
        is_paused: Some(true),
        ..plain(id, WorkerPhase::Working)
    }
}

fn under(parent: &str, worker: WorkerReport) -> WorkerReport {
    WorkerReport {
        parent_id: Some(parent.to_owned()),
        ..worker
    }
}

fn launching(state: ReportedState, launched: WorkerReport) -> SessionStateReport {
    SessionStateReport {
        launched: Some(launched),
        ..report(state)
    }
}

fn listing(state: ReportedState, out: Vec<WorkerReport>) -> SessionStateReport {
    SessionStateReport {
        workers_out: Some(out),
        ..report(state)
    }
}

fn kinds(states: &AgentState) -> Vec<Option<&str>> {
    states
        .entry
        .roster
        .workers
        .iter()
        .map(|worker| worker.kind.as_deref())
        .collect()
}

fn parents(states: &AgentState) -> Vec<Option<&str>> {
    states
        .entry
        .roster
        .workers
        .iter()
        .map(|worker| worker.parent_id.as_deref())
        .collect()
}

#[test]
fn done_waits_for_the_last_worker_out_rather_than_the_main_loop_stopping() {
    let mut states = AgentState::of_session();
    states.told_state(Running, Some(started("w1")));
    states.told_state(Running, Some(started("w2")));

    assert_eq!(states.told_state(Done, None), Some(Running));
    assert_eq!(states.state(), Some(Running));

    assert_eq!(states.told_state(Running, Some(ended("w1"))), Some(Running));
    assert_eq!(states.told_state(Running, Some(ended("w2"))), Some(Done));
    assert_eq!(states.state(), Some(Done));
    assert!(states.workers_out().is_empty());
}

#[test]
fn a_workers_stop_list_ends_the_listed_workers_it_leaves_out_and_no_other() {
    let mut states = AgentState::of_session();
    let stop = |states: &mut AgentState, worker: WorkerReport, out: &[&str]| {
        let out = out
            .iter()
            .map(|id| plain(id, WorkerPhase::Working))
            .collect();
        states.told(SessionStateReport {
            worker: Some(worker),
            ..listing(Running, out)
        });
    };
    states.told_state(Running, Some(started("a0")));
    states.told_state(Running, Some(started("a1")));
    states.told_state(Running, Some(started("f1")));
    stop(&mut states, paused("a0"), &["a0", "a1"]);
    assert_eq!(states.workers_out(), ["a0", "a1", "f1"]);

    stop(&mut states, ended("a1"), &["a0"]);
    stop(&mut states, paused("a0"), &["a0"]);
    stop(&mut states, ended("x9"), &[]);
    assert_eq!(states.workers_out(), ["f1"]);
}

#[test]
fn a_killed_worker_pays_the_done_and_stays_listed_as_failed_until_swept() {
    let mut states = AgentState::of_session();
    let out = vec![plain("a0", WorkerPhase::Working)];
    states.told_state(Running, Some(started("a0")));
    assert_eq!(states.told(listing(Done, out)), Some(Running));
    let killed = WorkerReport {
        has_failed: Some(true),
        ..plain("a0", WorkerPhase::Ended)
    };
    let kill = SessionStateReport {
        worker: Some(killed),
        ..listing(Running, Vec::new())
    };
    assert_eq!(states.told(kill), Some(Done));
    let failed: Vec<bool> = states
        .entry
        .roster
        .workers
        .iter()
        .map(|worker| worker.has_failed)
        .collect();
    assert_eq!(failed, [true]);

    states.mutate(at(1000.0), |_| ());
    states.mutate(at(1001.0), |it| it.remove_failed_workers(at(1001.0)));
    assert!(states.workers_out().is_empty());
}

#[test]
fn a_worker_launched_inside_another_arrives_under_it_before_its_own_first_report() {
    let mut states = AgentState::of_session();
    states.told_state(Running, Some(started("a0")));
    let launched = WorkerReport {
        kind: Some("Explore".to_owned()),
        ..under("a0", plain("a1", WorkerPhase::Started))
    };
    states.told(SessionStateReport {
        worker: Some(working("a0")),
        ..launching(Running, launched)
    });
    assert_eq!(parents(&states), [None, Some("a0")]);
}

#[test]
fn background_work_launched_after_the_stop_survives_the_hand_back_prompt() {
    let mut states = AgentState::of_session();
    states.told(launching(Running, plain("a0", WorkerPhase::Started)));
    states.told(listing(Done, vec![plain("a0", WorkerPhase::Working)]));
    states.told(SessionStateReport {
        worker: Some(working("a0")),
        ..launching(Running, under("a0", plain("a1", WorkerPhase::Started)))
    });
    states.told(SessionStateReport {
        starts_turn: Some(true),
        ..report(Running)
    });

    assert_eq!(states.workers_out(), ["a0", "a1"]);
    assert_eq!(parents(&states), [None, Some("a0")]);
}

#[test]
fn a_workers_own_stop_arriving_after_the_done_leaves_the_done() {
    let mut states = AgentState::of_session();
    states.told(launching(Running, plain("a0", WorkerPhase::Started)));
    assert_eq!(states.told(listing(Done, Vec::new())), Some(Done));

    let late_stop = SessionStateReport {
        worker: Some(paused("a0")),
        ..listing(Running, Vec::new())
    };
    assert_eq!(states.told(late_stop), None);
    assert_eq!(states.state(), Some(Done));
    assert!(states.workers_out().is_empty());
}

#[test]
fn a_killed_worker_takes_its_prompt_with_it_whichever_way_the_kill_is_read() {
    let launches = [
        plain("a0", WorkerPhase::Started),
        plain("a1", WorkerPhase::Started),
    ];
    let kills = [
        SessionStateReport {
            killed_task_id: Some("a0".to_owned()),
            ..report(Running)
        },
        SessionStateReport {
            worker: Some(paused("a1")),
            ..listing(Running, vec![plain("a1", WorkerPhase::Working)])
        },
    ];
    for kill in kills {
        let mut states = AgentState::of_session();
        for launch in &launches {
            states.told(launching(Running, launch.clone()));
        }
        states.told(SessionStateReport {
            worker: Some(working("a1")),
            ..listing(Running, launches.to_vec())
        });
        states.told_state(Attention, Some(working("a0")));
        assert_eq!(states.state(), Some(Attention));

        let described = format!("{kill:?}");
        states.told(kill);
        assert_eq!(states.state(), Some(Running), "{described}");
    }
}

#[test]
fn an_agent_that_reports_no_workers_is_unaffected() {
    let mut states = AgentState::of_session();
    assert_eq!(states.told_state(Running, None), Some(Running));
    assert_eq!(states.told_state(Done, None), Some(Done));
    assert_eq!(states.state(), Some(Done));
}

#[test]
fn a_session_ending_or_failing_settles_the_turn_whatever_is_still_out() {
    for ending in [Idle, Error] {
        let mut states = AgentState::of_session();
        states.told_state(Running, Some(started("w1")));
        states.told_state(Done, None);
        assert_eq!(states.told_state(ending, None), Some(ending));
        assert!(states.workers_out().is_empty(), "{ending:?}");
        assert_eq!(
            states.told_state(Running, Some(ended("w1"))),
            None,
            "{ending:?}"
        );
        let left = (ending == Error).then_some(Error);
        assert_eq!(states.state(), left, "{ending:?}");
    }
}

#[test]
fn an_idle_that_keeps_background_work_ends_only_the_foreground_workers() {
    let mut states = AgentState::of_session();
    states.told(launching(Running, plain("bg", WorkerPhase::Started)));
    states.told_state(Running, Some(started("fg")));

    let keeping = SessionStateReport {
        keeps_background_work: Some(true),
        ..report(Idle)
    };
    assert_eq!(states.told(keeping), Some(Running));
    assert_eq!(states.workers_out(), ["bg"]);
    states.told(SessionStateReport {
        worker: Some(paused("bg")),
        ..listing(Running, vec![working("bg")])
    });
    states.told(SessionStateReport {
        starts_turn: Some(true),
        ..report(Running)
    });
    assert_eq!(states.told(listing(Done, Vec::new())), Some(Done));
    assert!(states.workers_out().is_empty());
}

#[test]
fn the_conversation_a_clear_starts_with_background_work_out_is_the_panes_own() {
    let in_conversation = |report: SessionStateReport, id: &str| SessionStateReport {
        conversation_id: Some(id.to_owned()),
        ..report
    };
    let mut states = AgentState::of_session();
    states.told(in_conversation(
        SessionStateReport {
            starts_turn: Some(true),
            ..report(Running)
        },
        "old",
    ));
    states.told(in_conversation(listing(Done, vec![working("bg")]), "old"));
    states.told(in_conversation(
        SessionStateReport {
            keeps_background_work: Some(true),
            ..report(Idle)
        },
        "old",
    ));
    states.told(in_conversation(
        SessionStateReport {
            starts_session: Some(true),
            ..report(Idle)
        },
        "new",
    ));
    states.told(in_conversation(
        SessionStateReport {
            starts_turn: Some(true),
            ..report(Running)
        },
        "new",
    ));

    assert_eq!(states.workers_out(), ["bg"]);
}

#[test]
fn an_idle_that_keeps_background_work_with_none_out_clears_the_pane() {
    let mut states = AgentState::of_session();
    states.told_state(Running, Some(started("fg")));

    let keeping = SessionStateReport {
        keeps_background_work: Some(true),
        ..report(Idle)
    };
    assert_eq!(states.told(keeping), Some(Idle));
    assert_eq!(states.state(), None);
    assert!(states.workers_out().is_empty());
}

#[test]
fn a_stop_with_no_worker_out_is_still_done_after_a_worker_has_come_and_gone() {
    let mut states = AgentState::of_session();
    states.told_state(Running, Some(started("w1")));
    states.told_state(Running, Some(ended("w1")));
    assert_eq!(states.told_state(Done, None), Some(Done));
}

#[test]
fn an_agents_own_state_naming_a_worker_adds_none_to_the_roster() {
    let mut states = AgentState::of_session();
    states.told_state(Running, None);
    assert_eq!(states.told_state(Done, Some(working("w1"))), Some(Done));
    assert!(states.workers_out().is_empty());
}

#[test]
fn a_stray_worker_ending_leaves_nothing_owed_and_moves_nothing() {
    let mut states = AgentState::of_session();
    assert_eq!(states.told_state(Running, Some(ended("w1"))), None);
    assert!(states.shows_nothing());
    assert_eq!(states.told_state(Done, None), Some(Done));
}

#[test]
fn the_roster_is_kept_by_id_in_order_of_arrival() {
    let mut states = AgentState::of_session();
    states.told_state(Running, Some(started("w1")));
    states.told_state(Running, Some(started("w1")));
    states.told_state(Running, Some(working("w2")));
    let plan = WorkerReport {
        kind: Some("Plan".to_owned()),
        ..plain("w3", WorkerPhase::Started)
    };
    states.told_state(Running, Some(plan));
    assert_eq!(states.workers_out(), ["w1", "w2", "w3"]);
    assert_eq!(
        kinds(&states),
        [Some("Explore"), Some("Explore"), Some("Plan")]
    );

    states.told_state(Running, Some(ended("w2")));
    assert_eq!(states.workers_out(), ["w1", "w3"]);
    states.told_state(Running, Some(ended("nobody")));
    assert_eq!(states.workers_out(), ["w1", "w3"]);
}

#[test]
fn two_workers_under_one_name_take_two_ends_to_pay_a_done() {
    let mut states = AgentState::of_session();
    states.told_state(Running, None);
    states.told_state(Done, None);

    states.told_state(Running, Some(started("code-review")));
    states.told_state(Running, Some(started("code-review")));
    assert_eq!(states.workers_out(), ["code-review"]);
    states.told_state(Running, Some(working("code-review")));

    assert_eq!(
        states.told_state(Running, Some(ended("code-review"))),
        Some(Running)
    );
    assert_eq!(states.workers_out(), ["code-review"]);
    assert_eq!(
        states.told_state(Running, Some(ended("code-review"))),
        Some(Done)
    );
    assert!(states.workers_out().is_empty());
}

#[test]
fn the_worker_count_counts_workers_and_not_roster_places() {
    let mut states = AgentState::of_session();
    states.told_state(Running, Some(started("code-review")));
    states.told_state(Running, Some(started("code-review")));
    states.told_state(Running, Some(started("w1")));
    let roster = &states.entry.roster;
    assert_eq!(roster.workers.len(), 2);
    assert_eq!(roster.worker_count(), 3);
    assert_eq!(roster.workers[0].occurrences, 2);
    assert_eq!(roster.workers[1].occurrences, 1);

    states.told_state(Running, Some(ended("code-review")));
    assert_eq!(states.entry.roster.worker_count(), 2);
}

#[test]
fn an_end_that_names_no_worker_takes_one_off_the_roster() {
    let mut states = AgentState::of_session();
    states.told_state(Running, Some(started("w1")));
    states.told_state(Done, None);
    assert_eq!(states.state(), Some(Running));

    let unnamed = plain(WorkerReport::ANONYMOUS_ID, WorkerPhase::Ended);
    assert_eq!(states.told_state(Running, Some(unnamed)), Some(Done));
    assert!(states.workers_out().is_empty());
}

#[test]
fn a_workers_tool_calls_leave_the_roster_as_it_was() {
    let mut states = AgentState::of_session();
    states.told_state(Running, Some(started("w1")));
    let before = states.clone();
    assert_eq!(
        states.told_state(Running, Some(working("w1"))),
        Some(Running)
    );
    assert_eq!(states, before);
}

#[test]
fn a_worker_is_stamped_once_at_its_first_report() {
    let mut states = AgentState::of_session();
    states.mutate(at(1000.0), |it| it.told_state(Running, Some(started("w1"))));
    assert_eq!(states.entry.roster.workers[0].started_at, Some(at(1000.0)));

    states.mutate(at(1030.0), |it| it.told_state(Running, Some(working("w1"))));
    assert_eq!(states.entry.roster.workers[0].started_at, Some(at(1000.0)));
}

#[test]
fn an_older_helpers_count_is_kept_as_unnamed_workers() {
    let mut states = AgentState::of_session();
    let anonymous = WorkerReport::ANONYMOUS_ID;
    states.told_state(Running, Some(plain(anonymous, WorkerPhase::Started)));
    states.told_state(Running, Some(plain(anonymous, WorkerPhase::Started)));
    states.told_state(Running, Some(started("w1")));
    assert_eq!(states.entry.roster.workers.len(), 3);
    assert_eq!(kinds(&states), [None, None, Some("Explore")]);

    states.told_state(Running, Some(ended(anonymous)));
    assert_eq!(kinds(&states), [None, Some("Explore")]);
    states.told_state(Done, None);
    states.told_state(Running, Some(ended("w1")));
    assert_eq!(states.state(), Some(Running));
    assert_eq!(
        states.told_state(Running, Some(ended(anonymous))),
        Some(Done)
    );
}

#[test]
fn a_worker_out_lifts_a_done_to_working_and_the_last_out_pays_it_back() {
    let mut states = AgentState::of_session();
    states.told_state(Running, None);
    states.told(with_message(Done, "all green"));

    assert_eq!(
        states.told_state(Running, Some(started("w1"))),
        Some(Running)
    );
    assert_eq!(states.state(), Some(Running));
    assert_eq!(
        states.told_state(Running, Some(working("w1"))),
        Some(Running)
    );
    assert_eq!(states.told_state(Running, Some(ended("w1"))), Some(Done));
    assert_eq!(states.state(), Some(Done));
}

#[test]
fn a_worker_out_lifts_nothing_to_working_and_the_last_out_clears_it() {
    let mut states = AgentState::of_session();
    assert_eq!(
        states.told_state(Running, Some(started("w1"))),
        Some(Running)
    );
    assert_eq!(states.state(), Some(Running));
    assert_eq!(states.told_state(Running, Some(ended("w1"))), Some(Idle));
    assert_eq!(states.state(), None);
    assert!(states.shows_nothing());
}

#[test]
fn an_agents_own_working_outlives_the_worker_that_lifted_it() {
    let mut states = AgentState::of_session();
    states.told_state(Running, Some(started("w1")));
    assert_eq!(states.told_state(Running, None), Some(Running));
    assert_eq!(states.told_state(Running, Some(ended("w1"))), Some(Running));
    assert_eq!(states.state(), Some(Running));
    assert_eq!(states.told_state(Done, None), Some(Done));
}

#[test]
fn a_worker_first_seen_at_a_tool_call_lifts_as_a_start_does() {
    let mut over_done = AgentState::of_session();
    over_done.told_state(Running, None);
    over_done.told_state(Done, None);
    assert_eq!(
        over_done.told_state(Running, Some(working("w1"))),
        Some(Running)
    );
    assert_eq!(over_done.told_state(Running, Some(ended("w1"))), Some(Done));

    let mut over_nothing = AgentState::of_session();
    assert_eq!(
        over_nothing.told_state(Running, Some(working("w1"))),
        Some(Running)
    );
    assert_eq!(
        over_nothing.told_state(Running, Some(ended("w1"))),
        Some(Idle)
    );
    assert!(over_nothing.shows_nothing());
}

#[test]
fn the_shells_command_ending_settles_workers_its_dead_agent_left_out() {
    let mut engine_first = AgentState::of_session();
    engine_first.told_state(Running, Some(started("w1")));
    engine_first.note_command_finished(Some(0), false);
    assert!(engine_first.workers_out().is_empty());
    assert_eq!(engine_first.told_state(Done, None), Some(Done));
    assert_eq!(engine_first.state(), Some(Done));

    let mut socket_first = AgentState::of_session();
    socket_first.told_state(Running, Some(started("w1")));
    socket_first.told_state(Done, None);
    socket_first.note_command_finished(Some(0), false);
    socket_first.told_state(Running, None);
    assert_eq!(socket_first.told_state(Done, None), Some(Done));
}

#[test]
fn an_agent_whose_process_is_gone_owes_nothing() {
    let mut states = AgentState::of_session();
    states.told_state(Running, Some(started("w1")));
    states.told_state(Done, None);
    states.note_process_gone(PID);
    assert!(states.workers_out().is_empty());
    assert_eq!(states.told_state(Done, None), Some(Done));
}

#[test]
fn a_new_turn_clears_what_the_last_turn_owed_but_keeps_what_its_stop_saw_out() {
    let turn = || SessionStateReport {
        starts_turn: Some(true),
        ..report(Running)
    };
    let mut states = AgentState::of_session();
    states.told_state(Running, Some(started("w1")));
    states.told_state(Done, None);
    assert_eq!(states.state(), Some(Running));

    assert_eq!(states.told(turn()), Some(Running));
    assert_eq!(states.workers_out(), ["w1"]);
    assert_eq!(states.told_state(Done, None), Some(Running));
    assert_eq!(states.told_state(Running, Some(ended("w1"))), Some(Done));

    let mut lifted = AgentState::of_session();
    lifted.told_state(Running, Some(started("w1")));
    lifted.told(turn());
    assert_eq!(lifted.state(), Some(Running));
    assert_eq!(lifted.told_state(Running, Some(ended("w1"))), Some(Running));
}

#[test]
fn a_held_done_outlives_the_agents_own_later_working() {
    let mut states = AgentState::of_session();
    states.told_state(Running, Some(started("w1")));
    assert_eq!(states.told_state(Done, None), Some(Running));
    assert_eq!(states.told_state(Running, None), Some(Running));
    assert_eq!(states.told_state(Running, Some(ended("w1"))), Some(Done));
    assert_eq!(states.state(), Some(Done));
}

#[test]
fn an_unnamed_workers_tool_call_takes_a_place_already_out() {
    let mut states = AgentState::of_session();
    let call = plain(WorkerReport::ANONYMOUS_ID, WorkerPhase::Working);
    states.told_state(Running, Some(call.clone()));
    states.told_state(Running, Some(call));
    assert_eq!(states.workers_out().len(), 1);
}

#[test]
fn the_users_clear_takes_the_roster() {
    let mut states = AgentState::of_session();
    states.told_state(Running, Some(started("w1")));
    states.clear_key();
    assert!(states.workers_out().is_empty());
    assert!(states.shows_nothing());
}
