use super::*;

fn asking(id: &str) -> WorkerReport {
    WorkerReport::new(id, WorkerPhase::Working)
}

fn message_of(states: &AgentState) -> Option<Message> {
    states.note().and_then(|note| note.message.clone())
}

fn words(text: &str) -> Option<Message> {
    Some(Message::Words(text.to_owned()))
}

#[test]
fn a_worker_ending_takes_its_own_waiting_with_it() {
    let mut over_working = AgentState::of_session();
    over_working.told_state(Running, None);
    over_working.told_state(Running, Some(started("w1")));
    over_working.told_state(Attention, Some(asking("w1")));
    assert_eq!(
        over_working.told_state(Running, Some(ended("w1"))),
        Some(Running)
    );
    assert_eq!(over_working.state(), Some(Running));
    assert_eq!(over_working.told_state(Running, None), Some(Running));
    assert_eq!(over_working.told_state(Done, None), Some(Done));

    let mut over_nothing = AgentState::of_session();
    over_nothing.told_state(Running, Some(started("w1")));
    over_nothing.told_state(Attention, Some(asking("w1")));
    assert_eq!(
        over_nothing.told_state(Running, Some(ended("w1"))),
        Some(Idle)
    );
    assert!(over_nothing.shows_nothing());
}

#[test]
fn a_stop_over_a_workers_waiting_holds_the_prompt_until_the_worker_moves() {
    let mut states = AgentState::of_session();
    states.told_state(Running, Some(started("w1")));
    states.told_state(Attention, Some(asking("w1")));
    assert_eq!(states.told_state(Done, None), None);
    assert_eq!(states.state(), Some(Attention));
    assert_eq!(
        states.told_state(Running, Some(working("w1"))),
        Some(Running)
    );
    assert_eq!(states.told_state(Running, Some(ended("w1"))), Some(Done));
}

#[test]
fn each_prompt_is_cleared_by_its_own_thread() {
    let mut states = AgentState::of_session();
    states.told_state(Running, Some(started("w1")));
    states.told_state(Running, Some(started("w2")));
    states.told_state(Attention, Some(asking("w1")));
    states.told_state(Attention, Some(asking("w2")));
    assert_eq!(states.told_state(Running, Some(working("w2"))), None);
    assert_eq!(states.state(), Some(Attention));
    assert_eq!(
        states.told_state(Running, Some(working("w1"))),
        Some(Running)
    );
    assert_eq!(states.state(), Some(Running));
}

#[test]
fn a_worker_starting_or_ending_leaves_a_waiting_or_a_failure_alone() {
    for held in [Attention, Error] {
        for tick in [started("w2"), ended("w1")] {
            let phase = tick.phase;
            let mut states = AgentState::of_session();
            states.told_state(Running, Some(started("w1")));
            states.told_state(held, None);
            assert_eq!(states.state(), Some(held));

            assert_eq!(
                states.told_state(Running, Some(tick)),
                None,
                "{held:?} {phase:?}"
            );
            assert_eq!(states.state(), Some(held), "{held:?} {phase:?}");
        }
    }
}

#[test]
fn a_worker_tick_keeps_what_the_waiting_said() {
    let mut states = AgentState::of_session();
    states.told_state(Running, Some(started("w1")));
    states.told(with_message(Attention, "Needs Bash"));
    assert_eq!(message_of(&states), words("Needs Bash"));

    states.told_state(Running, Some(ended("w1")));

    assert_eq!(states.state(), Some(Attention));
    assert_eq!(message_of(&states), words("Needs Bash"));
}

#[test]
fn a_waiting_raised_inside_a_worker_is_cleared_by_that_workers_next_tool_call_alone() {
    let mut states = AgentState::of_session();
    states.told_state(Running, Some(started("w1")));
    states.told_state(Running, Some(started("w2")));
    assert_eq!(
        states.told_state(Attention, Some(working("w1"))),
        Some(Attention)
    );
    assert_eq!(states.state(), Some(Attention));

    assert_eq!(states.told_state(Running, Some(started("w3"))), None);
    assert_eq!(states.told_state(Running, Some(working("w2"))), None);
    assert_eq!(states.told_state(Running, None), None);
    assert_eq!(states.state(), Some(Attention));
    assert_eq!(
        states.told_state(Running, Some(working("w1"))),
        Some(Running)
    );
    assert_eq!(states.state(), Some(Running));
}

#[test]
fn a_waiting_raised_by_the_agent_survives_a_workers_tool_call() {
    let mut states = AgentState::of_session();
    states.told_state(Running, Some(started("w1")));
    states.told_state(Attention, None);
    assert_eq!(states.told_state(Running, Some(working("w1"))), None);
    assert_eq!(states.state(), Some(Attention));
    assert_eq!(states.told_state(Running, None), Some(Running));
}

#[test]
fn a_notification_announcing_a_workers_prompt_leaves_it_to_that_worker_to_answer() {
    let mut states = AgentState::of_session();
    states.told_state(Running, None);
    states.told_state(Running, Some(started("w1")));
    states.told_state(Attention, Some(working("w1")));
    states.told(SessionStateReport {
        announces_raised_prompt: Some(true),
        ..report(Attention)
    });
    assert_eq!(
        states.told_state(Running, Some(working("w1"))),
        Some(Running)
    );
}

#[test]
fn a_notification_over_no_raised_prompt_is_the_agents_own() {
    let mut states = AgentState::of_session();
    states.told_state(Running, Some(started("w1")));
    states.told(SessionStateReport {
        announces_raised_prompt: Some(true),
        ..report(Attention)
    });
    assert_eq!(states.told_state(Running, Some(working("w1"))), None);
    assert_eq!(states.state(), Some(Attention));
}

#[test]
fn a_workers_prompt_keeps_what_its_start_displaced() {
    let mut states = AgentState::of_session();
    states.told_state(Running, Some(started("w1")));
    states.told_state(Attention, Some(asking("w1")));
    states.told_state(Running, Some(working("w1")));
    assert_eq!(states.state(), Some(Running));
    assert_eq!(states.told_state(Running, Some(ended("w1"))), Some(Idle));
    assert!(states.shows_nothing());
}

#[test]
fn a_failure_stands_through_a_workers_tool_calls_and_comes_back_after_its_prompt() {
    let mut states = AgentState::of_session();
    states.told_state(Running, Some(started("w1")));
    states.told_state(Error, None);
    assert!(states.workers_out().is_empty());
    assert_eq!(states.told_state(Running, Some(working("w1"))), None);
    assert_eq!(states.state(), Some(Error));
    assert_eq!(states.workers_out(), ["w1"]);

    assert_eq!(
        states.told_state(Attention, Some(asking("w1"))),
        Some(Attention)
    );
    assert_eq!(
        states.told_state(Running, Some(working("w1"))),
        Some(Running)
    );
    assert_eq!(states.told_state(Running, Some(ended("w1"))), None);
    assert_eq!(states.state(), Some(Error));
}

#[test]
fn the_owed_done_outranks_a_waiting_left_over() {
    let mut states = AgentState::of_session();
    states.told_state(Running, Some(started("w1")));
    states.told_state(Done, None);
    states.told_state(Attention, None);
    assert_eq!(states.told_state(Running, Some(ended("w1"))), Some(Done));
}

#[test]
fn the_last_worker_out_leaves_the_woken_turns_own_prompt_on_the_dot() {
    let mut states = AgentState::of_session();
    states.told(SessionStateReport {
        starts_turn: Some(true),
        ..report(Running)
    });
    states.told_state(Running, Some(started("w1")));
    states.told_state(Running, Some(started("w2")));
    let stop = SessionStateReport {
        resumes_after_workers: Some(true),
        workers_out: Some(vec![working("w1"), working("w2")]),
        ..report(Done)
    };
    assert_eq!(states.told(stop), Some(Running));
    states.told_state(Running, Some(ended("w1")));
    states.told_state(Running, None);
    assert_eq!(states.told_state(Attention, None), Some(Attention));

    assert_eq!(states.told_state(Running, Some(ended("w2"))), None);
    assert_eq!(states.state(), Some(Attention));
    assert_eq!(states.told_state(Running, None), Some(Running));
    let woken_stop = SessionStateReport {
        resumes_after_workers: Some(true),
        workers_out: Some(Vec::new()),
        ..report(Done)
    };
    assert_eq!(states.told(woken_stop), Some(Done));
}

#[test]
fn a_worker_ending_after_an_unseen_start_leaves_a_done_or_a_failure_alone() {
    for finished in [Done, Error] {
        let mut states = AgentState::of_session();
        states.told_state(Running, None);
        states.told(with_message(finished, "all green"));

        assert_eq!(
            states.told_state(Running, Some(ended("w1"))),
            None,
            "{finished:?}"
        );
        assert_eq!(states.state(), Some(finished));
        assert_eq!(message_of(&states), words("all green"));
        assert_eq!(states.pid(), None);
    }
}

#[test]
fn a_held_stop_leaves_a_failure_a_workers_prompt_covered_alone() {
    let mut states = AgentState::of_session();
    states.told_state(Running, Some(started("w1")));
    states.told_state(Error, None);
    assert_eq!(
        states.told_state(Attention, Some(asking("w1"))),
        Some(Attention)
    );

    assert_eq!(states.told_state(Done, None), None);
    assert_eq!(
        states.told_state(Running, Some(working("w1"))),
        Some(Running)
    );
    assert_eq!(states.told_state(Running, Some(ended("w1"))), None);
    assert_eq!(states.state(), Some(Error));
}

#[test]
fn a_held_stop_leaves_a_standing_failure_alone() {
    let mut states = AgentState::of_session();
    states.told_state(Running, Some(started("w1")));
    states.told_state(Error, None);
    assert_eq!(states.told_state(Running, Some(working("w1"))), None);

    assert_eq!(states.told_state(Done, None), None);
    assert_eq!(states.state(), Some(Error));
    assert_eq!(states.told_state(Running, Some(ended("w1"))), None);
    assert_eq!(states.state(), Some(Error));
}

#[test]
fn each_unnamed_workers_prompt_is_its_own() {
    let mut states = AgentState::of_session();
    let anonymous = WorkerReport::new(WorkerReport::ANONYMOUS_ID, WorkerPhase::Started);
    states.told_state(Running, Some(anonymous.clone()));
    assert_eq!(
        states.told_state(Attention, Some(anonymous.clone())),
        Some(Attention)
    );
    assert_eq!(
        states.told_state(Attention, Some(anonymous)),
        Some(Attention)
    );

    let ended = WorkerReport::new(WorkerReport::ANONYMOUS_ID, WorkerPhase::Ended);
    assert_eq!(states.told_state(Running, Some(ended.clone())), None);
    assert_eq!(states.state(), Some(Attention));
    assert_eq!(states.told_state(Running, Some(ended)), Some(Running));
}

#[test]
fn the_agents_own_working_gives_up_what_a_worker_displaced_even_unanswered() {
    let mut over_done = AgentState::of_session();
    over_done.told_state(Running, None);
    over_done.told_state(Done, None);
    over_done.told_state(Running, Some(started("w1")));
    over_done.told_state(Running, Some(started("w2")));
    over_done.told_state(Attention, Some(asking("w1")));

    assert_eq!(over_done.told_state(Running, None), None);
    assert_eq!(over_done.told_state(Running, Some(ended("w2"))), None);
    assert_eq!(
        over_done.told_state(Running, Some(ended("w1"))),
        Some(Running)
    );
    assert_eq!(over_done.state(), Some(Running));

    let mut over_nothing = AgentState::of_session();
    over_nothing.told_state(Running, Some(started("w1")));
    over_nothing.told_state(Attention, Some(asking("w1")));
    assert_eq!(over_nothing.told_state(Running, None), None);
    assert_eq!(
        over_nothing.told_state(Running, Some(ended("w1"))),
        Some(Running)
    );
    assert_eq!(over_nothing.state(), Some(Running));
}

#[test]
fn a_prompt_under_a_shared_place_stands_until_its_last_worker_is_out() {
    let mut by_end = AgentState::of_session();
    by_end.told_state(Running, Some(started("code-review")));
    by_end.told_state(Running, Some(started("code-review")));
    by_end.told(SessionStateReport {
        worker: Some(asking("code-review")),
        ..with_message(Attention, "Needs Bash")
    });
    assert_eq!(by_end.state(), Some(Attention));

    assert_eq!(by_end.told_state(Running, Some(ended("code-review"))), None);
    assert_eq!(by_end.state(), Some(Attention));
    assert_eq!(message_of(&by_end), words("Needs Bash"));
    assert_eq!(
        by_end.told_state(Running, Some(ended("code-review"))),
        Some(Idle)
    );

    let mut by_tool_call = AgentState::of_session();
    by_tool_call.told_state(Running, Some(started("code-review")));
    by_tool_call.told_state(Running, Some(started("code-review")));
    by_tool_call.told_state(Attention, Some(asking("code-review")));
    assert_eq!(
        by_tool_call.told_state(Running, Some(working("code-review"))),
        None
    );
    assert_eq!(by_tool_call.state(), Some(Attention));
}

#[test]
fn a_restored_failure_keeps_what_the_failure_said() {
    let mut states = AgentState::of_session();
    states.told_state(Running, Some(started("w1")));
    states.told(with_message(Error, "build failed"));
    states.told_state(Running, Some(working("w1")));
    states.told(SessionStateReport {
        worker: Some(asking("w1")),
        ..with_message(Attention, "Needs Bash")
    });
    states.told_state(Running, Some(working("w1")));

    assert_eq!(states.told_state(Running, Some(ended("w1"))), None);
    assert_eq!(states.state(), Some(Error));
    let standing = states.standing_note().and_then(|note| note.message.clone());
    assert_eq!(standing, words("build failed"));
}

#[test]
fn a_restored_failure_keeps_when_it_failed() {
    let mut states = AgentState::of_session();
    let steps = [
        with_worker(Running, started("w1")),
        with_message(Error, "build failed"),
        SessionStateReport {
            worker: Some(asking("w1")),
            ..with_message(Attention, "Needs Bash")
        },
        with_worker(Running, working("w1")),
        with_worker(Running, ended("w1")),
    ];
    for (step, report) in steps.into_iter().enumerate() {
        let second = 1000.0 + 10.0 * step as f64;
        states.mutate(at(second), |it| it.told(report));
    }

    assert_eq!(states.state(), Some(Error));
    assert_eq!(states.since(), Some(at(1010.0)));
}
