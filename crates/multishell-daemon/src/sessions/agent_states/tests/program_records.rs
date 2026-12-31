use super::*;
use crate::control::ROSTER_CAPACITY;
use crate::sessions::agent_states::program_records::ProgramStatusRecords;

fn record(records: &mut ProgramStatusRecords, state: ProgramState, id: Option<&str>) {
    let status = ProgramStatus {
        record_id: id.map(str::to_owned),
        ..ProgramStatus::new(state)
    };
    records.record(&status, None, at(0.0));
}

#[test]
fn a_child_records_finish_leaves_the_dot_to_the_programs_own() {
    let mut records = ProgramStatusRecords::default();
    record(&mut records, ProgramState::Done, None);
    record(&mut records, ProgramState::Failed, Some("deploy/eu"));

    assert_eq!(records.shown_state(), Done);
}

#[test]
fn a_clear_takes_the_record_and_the_records_under_it_but_not_a_sibling_sharing_its_prefix() {
    let mut records = ProgramStatusRecords::default();
    record(&mut records, ProgramState::Idle, None);
    record(&mut records, ProgramState::Working, Some("deploy/us"));
    record(&mut records, ProgramState::Working, Some("deployment"));

    record(&mut records, ProgramState::Clear, Some("deploy"));
    assert_eq!(records.shown_state(), Running);

    record(&mut records, ProgramState::Clear, Some("deployment"));
    assert_eq!(records.shown_state(), Idle);
}

#[test]
fn child_records_past_the_roster_capacity_are_dropped_and_known_ones_still_update() {
    let mut records = ProgramStatusRecords::default();
    for index in 0..ROSTER_CAPACITY {
        record(
            &mut records,
            ProgramState::Working,
            Some(&format!("task{index}")),
        );
    }

    record(&mut records, ProgramState::Blocked, Some("late"));
    assert_eq!(records.shown_state(), Running);

    record(&mut records, ProgramState::Blocked, Some("task0"));
    assert_eq!(records.shown_state(), Attention);
}

#[test]
fn finished_child_records_take_no_place_from_one_that_asks_later() {
    let mut records = ProgramStatusRecords::default();
    record(&mut records, ProgramState::Working, None);
    for index in 0..ROSTER_CAPACITY {
        record(
            &mut records,
            ProgramState::Done,
            Some(&format!("job{index}")),
        );
    }

    record(&mut records, ProgramState::Blocked, Some("late"));

    assert_eq!(records.shown_state(), Attention);
}
