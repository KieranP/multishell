//! When a session next compresses its history. See docs/design/terminals/reattaching.md.

use std::time::{Duration, Instant};

const WAIT_AFTER_OUTPUT: Duration = Duration::from_secs(1);
/// Lets the thread's other sessions have a turn between two steps.
const GAP_BETWEEN_STEPS: Duration = Duration::from_millis(5);

pub(super) struct HistoryCompression {
    is_on: bool,
    next_step: Option<Instant>,
}

impl HistoryCompression {
    pub(super) fn new(is_on: bool) -> HistoryCompression {
        HistoryCompression {
            is_on,
            next_step: None,
        }
    }

    /// What was compressed before it is turned off stays so.
    pub(super) fn turn(&mut self, is_on: bool, now: Instant) {
        self.is_on = is_on;
        match is_on {
            true => self.plan_after_output(now),
            false => self.next_step = None,
        }
    }

    /// Output puts no step off, or a program that never goes quiet would keep its history whole.
    pub(super) fn plan_after_output(&mut self, now: Instant) {
        if self.is_on {
            self.next_step.get_or_insert(now + WAIT_AFTER_OUTPUT);
        }
    }

    pub(super) fn next_step(&self) -> Option<Instant> {
        self.next_step
    }

    pub(super) fn plan_after_step(&mut self, has_more: bool, now: Instant) {
        self.next_step = has_more.then(|| now + GAP_BETWEEN_STEPS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_never_goes_quiet_puts_no_step_off() {
        let start = Instant::now();
        let mut compression = HistoryCompression::new(true);
        compression.plan_after_output(start);
        compression.plan_after_output(start + WAIT_AFTER_OUTPUT / 2);
        assert_eq!(compression.next_step(), Some(start + WAIT_AFTER_OUTPUT));
    }

    #[test]
    fn turned_off_it_plans_no_step_and_turned_on_again_it_plans_one() {
        let start = Instant::now();
        let mut compression = HistoryCompression::new(true);
        compression.plan_after_output(start);

        compression.turn(false, start);
        assert_eq!(compression.next_step(), None);
        compression.plan_after_output(start);
        assert_eq!(compression.next_step(), None);

        compression.turn(true, start);
        assert_eq!(compression.next_step(), Some(start + WAIT_AFTER_OUTPUT));
    }

    #[test]
    fn steps_follow_one_another_until_none_is_left_and_start_again_at_the_next_output() {
        let start = Instant::now();
        let mut compression = HistoryCompression::new(true);
        compression.plan_after_step(true, start);
        assert_eq!(compression.next_step(), Some(start + GAP_BETWEEN_STEPS));
        compression.plan_after_step(false, start);
        assert_eq!(compression.next_step(), None);
        compression.plan_after_output(start);
        assert_eq!(compression.next_step(), Some(start + WAIT_AFTER_OUTPUT));
    }
}
