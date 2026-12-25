use super::*;

fn stop_with_shells(shells: Vec<i32>) -> SessionStateReport {
    SessionStateReport {
        background_shells: Some(shells),
        ..report(Done)
    }
}

#[test]
fn a_stop_with_a_shell_still_running_is_held_until_the_shell_is_gone() {
    let mut states = AgentState::of_session();
    assert_eq!(states.told(stop_with_shells(vec![500])), Some(Running));
    assert_eq!(states.state(), Some(Running));
    let pids: Vec<Option<i32>> = states
        .entry
        .roster
        .workers
        .iter()
        .map(|it| it.pid)
        .collect();
    assert_eq!(pids, [Some(500)]);
    assert!(states.tracked_pids().contains(&500));

    assert_eq!(states.apply_shell_exit(500), [Some(Done)]);
    assert_eq!(states.state(), Some(Done));
    assert!(states.workers_out().is_empty());
    assert!(!states.tracked_pids().contains(&500));
}

#[test]
fn a_shell_named_by_two_stops_is_one_worker_and_ends_once() {
    let mut states = AgentState::of_session();
    states.told(stop_with_shells(vec![500]));
    states.told(report(Running));
    assert_eq!(states.told(stop_with_shells(vec![500, 501])), Some(Running));
    assert_eq!(states.entry.roster.worker_count(), 2);

    assert_eq!(states.apply_shell_exit(500), [Some(Running)]);
    assert_eq!(states.apply_shell_exit(501), [Some(Done)]);
    assert!(states.apply_shell_exit(501).is_empty());
}

#[test]
fn a_background_shell_has_no_subagent_type_and_is_marked_a_shell() {
    let mut states = AgentState::of_session();
    states.told(stop_with_shells(vec![500]));
    let shell = &states.worker_summaries(at(0.0))[0];
    assert_eq!(shell.kind, None);
    assert!(shell.is_shell);
}

#[test]
fn a_shell_nobody_reported_ending_moves_nothing() {
    let mut states = AgentState::of_session();
    states.told(stop_with_shells(vec![500]));
    assert!(states.apply_shell_exit(600).is_empty());
    assert_eq!(states.state(), Some(Running));
}
