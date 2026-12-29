use std::collections::HashSet;
use std::time::Duration;

use super::*;
use crate::control::{ROSTER_CAPACITY, shell, typed};
use crate::sessions::agent_states::tests::{paused, under};

const ANOTHER: &str = "another";

impl WorkerRoster {
    fn take(&mut self, report: WorkerReport) {
        self.record(&report, &HashSet::new());
    }

    fn ids(&self) -> Vec<&str> {
        self.workers
            .iter()
            .map(|worker| worker.id.as_str())
            .collect()
    }

    fn parents(&self) -> Vec<Option<&str>> {
        self.workers
            .iter()
            .map(|worker| worker.parent_id.as_deref())
            .collect()
    }

    fn ended(&self) -> Vec<bool> {
        self.workers.iter().map(|worker| worker.has_ended).collect()
    }

    fn failed(&self) -> Vec<bool> {
        self.workers
            .iter()
            .map(|worker| worker.has_failed)
            .collect()
    }
}

use WorkerPhase::{Ended, Started, Working};

#[test]
fn a_worker_forgotten_past_the_roster_limit_takes_every_start_under_its_id() {
    let mut roster = WorkerRoster::default();
    for index in 0..ROSTER_CAPACITY {
        roster.take(typed(&format!("w{index}"), Started, "Explore"));
    }
    roster.take(typed("conversation", Started, "Explore"));
    roster.take(typed("conversation", Started, "Explore"));

    roster.forget("conversation");

    assert_eq!(roster.worker_count() as usize, ROSTER_CAPACITY);
    assert!(roster.overflowed.is_empty());
}

#[test]
fn a_tool_call_naming_the_parent_after_the_start_puts_the_worker_under_it() {
    let mut roster = WorkerRoster::default();
    roster.take(typed("a0", Started, "general-purpose"));
    roster.take(typed("a1", Started, "general-purpose"));
    roster.take(WorkerReport {
        parent_id: Some("a0".to_owned()),
        name: Some("Efficiency angle".to_owned()),
        ..typed("a1", Working, "general-purpose")
    });
    roster.take(typed("a1", Working, "general-purpose"));

    let last = roster.workers.last().unwrap();
    assert_eq!(last.parent_id.as_deref(), Some("a0"));
    assert_eq!(last.name.as_deref(), Some("Efficiency angle"));
    assert_eq!(last.occurrences, 1);
}

#[test]
fn a_worker_that_stops_with_a_child_out_stays_above_it_until_the_child_ends() {
    let mut roster = WorkerRoster::default();
    roster.take(WorkerReport::new("a0", Started));
    roster.take(under("a0", WorkerReport::new("a1", Working)));
    roster.take(WorkerReport::new("a0", Ended));

    assert_eq!(roster.ids(), ["a0", "a1"]);
    assert_eq!(roster.parents(), [None, Some("a0")]);
    assert_eq!(roster.ended(), [true, false]);

    roster.take(WorkerReport::new("a1", Ended));
    assert!(roster.workers.is_empty());
}

#[test]
fn a_stopped_worker_heard_from_again_is_out_again() {
    let mut roster = WorkerRoster::default();
    roster.take(WorkerReport::new("a0", Started));
    roster.take(under("a0", WorkerReport::new("a1", Working)));
    roster.take(WorkerReport::new("a0", Ended));
    roster.take(WorkerReport::new("a0", Working));

    assert_eq!(roster.ended(), [false, false]);
    assert_eq!(roster.worker_count(), 2);
}

#[test]
fn a_child_naming_a_parent_that_already_ended_brings_that_parent_back_above_it() {
    let mut roster = WorkerRoster::default();
    roster.take(WorkerReport {
        name: Some("Spawn five".to_owned()),
        ..WorkerReport::new("a0", Started)
    });
    roster.take(WorkerReport::new("a1", Started));
    roster.take(WorkerReport::new("a0", Ended));
    roster.take(under("a0", WorkerReport::new("a1", Working)));

    assert_eq!(roster.ids(), ["a0", "a1"]);
    assert_eq!(roster.parents(), [None, Some("a0")]);
    assert_eq!(roster.workers[0].name.as_deref(), Some("Spawn five"));
    assert!(roster.workers[0].has_ended);
}

#[test]
fn a_workers_stops_list_removes_only_workers_an_earlier_list_named() {
    let mut roster = WorkerRoster::default();
    roster.take(WorkerReport::new("a0", Started));
    roster.take(WorkerReport::new("f1", Started));
    roster.keep_only_listed_out(
        &[WorkerReport::new("a0", Working), shell("b1", Working)],
        ANOTHER,
    );
    roster.take(paused("a0"));
    assert_eq!(roster.ids(), ["a0", "f1", "b1"]);

    let gone = roster.keep_only_listed_out(&[], ANOTHER);
    assert_eq!(gone, ["a0", "b1"]);
    assert_eq!(roster.ids(), ["f1"]);
}

#[test]
fn a_launched_worker_that_leaves_the_list_without_its_own_stop_was_killed() {
    let mut roster = WorkerRoster::default();
    let listed = [
        WorkerReport::new("a0", Working),
        WorkerReport::new("a1", Working),
        WorkerReport::new("a2", Working),
        shell("b1", Working),
    ];
    roster.record_launch(&WorkerReport::new("a0", Started));
    roster.record_launch(&WorkerReport::new("a1", Started));
    roster.record_launch(&shell("b1", Started));
    roster.take(WorkerReport::new("a2", Started));
    roster.keep_only_listed_out(&listed, ANOTHER);
    roster.take(paused("a1"));
    roster.take(WorkerReport::new("a1", Working));
    roster.take(paused("a1"));

    roster.keep_only_listed_out(&[], ANOTHER);
    assert_eq!(roster.ids(), ["a0"]);
    assert_eq!(roster.failed(), [true]);
}

#[test]
fn a_paused_worker_whose_last_shell_ends_waits_one_list_for_its_resume() {
    let mut roster = WorkerRoster::default();
    let listed_shell = shell("b1", Working);
    roster.record_launch(&WorkerReport::new("a0", Started));
    roster.record_launch(&WorkerReport {
        parent_id: Some("a0".to_owned()),
        ..shell("b1", Started)
    });
    roster.take(paused("a0"));
    roster.keep_only_listed_out(std::slice::from_ref(&listed_shell), ANOTHER);
    assert_eq!(roster.ids(), ["a0", "b1"]);

    roster.keep_only_listed_out(&[], ANOTHER);
    assert_eq!(roster.ids(), ["a0"]);

    roster.keep_only_listed_out(&[], ANOTHER);
    assert!(roster.workers.is_empty());
}

#[test]
fn a_workers_own_stop_arriving_after_the_list_that_ended_it_ends_it() {
    let mut roster = WorkerRoster::default();
    roster.record_launch(&WorkerReport::new("a0", Started));
    roster.record_launch(&WorkerReport::new("a1", Started));
    roster.keep_only(&[], &[]);
    assert_eq!(roster.failed(), [true, true]);

    roster.take(paused("a0"));
    assert_eq!(roster.ids(), ["a1"]);
}

#[test]
fn a_workers_own_stop_never_puts_a_worker_back() {
    let mut roster = WorkerRoster::default();
    roster.take(WorkerReport::new("a0", Started));
    roster.take(WorkerReport::new("a0", Ended));
    roster.take(paused("a0"));
    assert!(roster.workers.is_empty());
}

#[test]
fn a_kill_turns_the_worker_and_everything_under_it_failed() {
    let mut roster = WorkerRoster::default();
    roster.record_launch(&WorkerReport::new("a0", Started));
    roster.record_launch(&under("a0", WorkerReport::new("a1", Started)));
    roster.record_launch(&WorkerReport {
        parent_id: Some("a1".to_owned()),
        ..shell("b1", Started)
    });
    roster.record_launch(&WorkerReport::new("a2", Started));
    assert_eq!(roster.record_kill("a0"), ["a0", "a1", "b1"]);
    assert_eq!(roster.failed(), [true, true, true, false]);
}

#[test]
fn a_stops_list_keeps_a_stopped_parent_above_a_listed_child() {
    let mut roster = WorkerRoster::default();
    roster.take(WorkerReport::new("a0", Started));
    roster.take(under("a0", WorkerReport::new("a1", Working)));
    roster.keep_only(&[WorkerReport::new("a1", Working)], &[]);

    assert_eq!(roster.ids(), ["a0", "a1"]);
    assert_eq!(roster.parents(), [None, Some("a0")]);
    assert_eq!(roster.ended(), [true, false]);
}

#[test]
fn a_shell_a_worker_launched_keeps_it_out_until_a_list_leaves_the_shell_out() {
    let mut roster = WorkerRoster::default();
    roster.take(WorkerReport::new("a0", Started));
    roster.record_launch(&WorkerReport {
        parent_id: Some("a0".to_owned()),
        ..shell("b1", Started)
    });
    roster.take(WorkerReport::new("a0", Ended));
    assert_eq!(roster.ids(), ["a0", "b1"]);

    roster.keep_only_listed_out(&[], ANOTHER);
    assert!(roster.workers.is_empty());
}

#[test]
fn a_worker_ending_as_failed_stays_listed_until_it_is_swept() {
    let mut roster = WorkerRoster::default();
    roster.take(WorkerReport::new("a0", Started));
    roster.take(WorkerReport::new("a1", Started));
    roster.keep_only_listed_out(
        &[
            WorkerReport::new("a0", Working),
            WorkerReport::new("a1", Working),
        ],
        ANOTHER,
    );
    roster.keep_only_listed_out(&[WorkerReport::new("a1", Working)], "a0");
    roster.take(WorkerReport {
        has_failed: true,
        ..WorkerReport::new("a0", Ended)
    });

    assert_eq!(roster.failed(), [true, false]);
    assert_eq!(roster.worker_count(), 1);
    assert!(roster.has_work_out());

    let failed_at = ContinuousInstant::now();
    roster.stamp_times(failed_at);
    assert!(roster.remove_failed(failed_at).is_empty());
    assert_eq!(
        roster.remove_failed(failed_at + Duration::from_secs(1)),
        ["a0"]
    );
    assert_eq!(roster.ids(), ["a1"]);
}

#[test]
fn a_failed_worker_alone_is_no_work_out_and_a_resume_clears_it() {
    let mut roster = WorkerRoster::default();
    roster.take(WorkerReport::new("a0", Started));
    roster.keep_only_listed_out(&[WorkerReport::new("a0", Working)], ANOTHER);
    roster.keep_only_listed_out(&[], "a0");
    roster.take(WorkerReport {
        has_failed: true,
        ..WorkerReport::new("a0", Ended)
    });
    assert!(!roster.has_work_out());
    assert!(!roster.workers.is_empty());
    roster.keep_only(&[], &[]);
    assert_eq!(roster.ids(), ["a0"]);

    roster.take(WorkerReport::new("a0", Working));
    assert_eq!(roster.failed(), [false]);
    assert_eq!(roster.worker_count(), 1);
}

#[test]
fn a_worker_first_heard_at_a_tool_call_arrives_under_its_parent() {
    let mut roster = WorkerRoster::default();
    roster.take(WorkerReport {
        name: Some("Reuse angle".to_owned()),
        ..under("a0", WorkerReport::new("a1", Working))
    });
    assert_eq!(roster.parents(), [Some("a0")]);
    assert_eq!(roster.workers[0].name.as_deref(), Some("Reuse angle"));
}
