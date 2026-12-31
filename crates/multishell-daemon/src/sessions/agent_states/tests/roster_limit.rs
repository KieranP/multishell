use super::*;
use crate::control::ROSTER_CAPACITY;

fn worker_count(states: &AgentState) -> usize {
    states.entry.roster.worker_count() as usize
}

fn start_many(states: &mut AgentState, count: usize) {
    for index in 0..count {
        states.told_state(Running, Some(started(&format!("w{index}"))));
    }
}

#[test]
fn a_roster_with_no_ends_stops_growing_at_its_limit_and_still_counts_every_worker() {
    let mut states = AgentState::of_session();
    start_many(&mut states, ROSTER_CAPACITY + 10);
    assert_eq!(states.workers_out().len(), ROSTER_CAPACITY + 1);
    assert_eq!(states.workers_out()[0], "w0");
    assert_eq!(worker_count(&states), ROSTER_CAPACITY + 10);
}

#[test]
fn a_done_waits_for_every_worker_started_past_the_roster_limit() {
    let mut states = AgentState::of_session();
    start_many(&mut states, ROSTER_CAPACITY + 6);
    assert_eq!(states.told(report(Done)), Some(Running));

    for index in (1..ROSTER_CAPACITY + 6).rev() {
        states.told_state(Running, Some(ended(&format!("w{index}"))));
    }
    assert_eq!(states.state(), Some(Running));

    assert_eq!(states.told_state(Running, Some(ended("w0"))), Some(Done));
    assert!(states.workers_out().is_empty());
}

#[test]
fn a_worker_past_the_roster_limit_is_counted_once_however_many_tool_calls_it_makes() {
    let mut states = AgentState::of_session();
    start_many(&mut states, ROSTER_CAPACITY + 6);
    for _ in 0..5 {
        states.told_state(Running, Some(working(&format!("w{}", ROSTER_CAPACITY + 5))));
    }
    assert_eq!(worker_count(&states), ROSTER_CAPACITY + 6);

    states.told(report(Done));
    for index in 0..ROSTER_CAPACITY + 6 {
        states.told_state(Running, Some(ended(&format!("w{index}"))));
    }
    assert_eq!(states.state(), Some(Done));
    assert!(states.workers_out().is_empty());
}

#[test]
fn a_worker_launched_past_the_roster_limit_is_counted_once_when_its_start_lands() {
    let mut states = AgentState::of_session();
    start_many(&mut states, ROSTER_CAPACITY);
    states.told(SessionStateReport {
        launched: Some(started("late")),
        ..report(Running)
    });
    states.told_state(Running, Some(started("late")));
    assert_eq!(worker_count(&states), ROSTER_CAPACITY + 1);
}

#[test]
fn a_stray_end_past_the_roster_limit_pays_no_worker_still_out() {
    let mut states = AgentState::of_session();
    start_many(&mut states, ROSTER_CAPACITY + 6);
    states.told(report(Done));
    states.told_state(Running, Some(ended("never-started")));
    assert_eq!(worker_count(&states), ROSTER_CAPACITY + 6);
}

#[test]
fn unnamed_workers_past_the_roster_limit_are_counted_and_ended_like_named_ones() {
    let mut states = AgentState::of_session();
    start_many(&mut states, ROSTER_CAPACITY);
    let unnamed = WorkerReport::ANONYMOUS_ID;
    for _ in 0..2 {
        states.told_state(
            Running,
            Some(WorkerReport::new(unnamed, WorkerPhase::Started)),
        );
    }
    states.told_state(
        Running,
        Some(WorkerReport::new(unnamed, WorkerPhase::Working)),
    );
    assert_eq!(worker_count(&states), ROSTER_CAPACITY + 2);

    for _ in 0..2 {
        states.told_state(Running, Some(ended(unnamed)));
    }
    let named: Vec<String> = (0..ROSTER_CAPACITY)
        .map(|index| format!("w{index}"))
        .collect();
    assert_eq!(states.workers_out(), named);
}

#[test]
fn a_stop_naming_as_many_shells_as_the_wire_carries_keeps_every_one() {
    let mut states = AgentState::of_session();
    let capacity = i32::try_from(ROSTER_CAPACITY).unwrap();
    states.told(SessionStateReport {
        background_shells: Some((1..=capacity).collect()),
        ..report(Done)
    });
    assert_eq!(states.workers_out().len(), ROSTER_CAPACITY);
}

#[test]
fn a_stop_naming_thousands_of_shells_keeps_no_more_than_the_roster_holds() {
    let mut states = AgentState::of_session();
    states.told(SessionStateReport {
        background_shells: Some((1..=5000).collect()),
        ..report(Done)
    });
    assert!(states.workers_out().len() <= ROSTER_CAPACITY);
}
