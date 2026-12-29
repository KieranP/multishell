//! When states next want looking at with no report coming: the pid poll and
//! the failed workers' sweep. See docs/design/agents/background-work.md.

use std::time::{Duration, Instant};

use multishell_core::shared::continuous_instant::ContinuousInstant;

/// An interrupt sends no stop, so a tracked process is checked this often.
const PID_POLL_INTERVAL: Duration = Duration::from_secs(2);
/// Past the due time, so the row stamped then is strictly before the cutoff.
const SWEEP_MARGIN: Duration = Duration::from_millis(100);

#[derive(Debug, Default)]
pub(super) struct StateWakes {
    poll_due: Option<ContinuousInstant>,
    sweep_due: Option<ContinuousInstant>,
}

/// Which of the two a wake is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DueWork {
    pub(super) polls: bool,
    pub(super) sweeps: bool,
}

impl StateWakes {
    /// After any change: the poll starts with the first tracked process and
    /// stops with the last, and the sweep follows the next failed worker due.
    pub(super) fn plan(
        &mut self,
        is_tracking: bool,
        failed_sweep: Option<ContinuousInstant>,
        now: ContinuousInstant,
    ) {
        if !is_tracking {
            self.poll_due = None;
        } else if self.poll_due.is_none() {
            self.poll_due = Some(now + PID_POLL_INTERVAL);
        }
        self.sweep_due = failed_sweep.map(|due| due + SWEEP_MARGIN);
    }

    fn next(&self) -> Option<ContinuousInstant> {
        [self.poll_due, self.sweep_due].into_iter().flatten().min()
    }

    pub(super) fn timer_deadline(&self) -> Option<Instant> {
        Some(self.next()?.timer_deadline(ContinuousInstant::now()))
    }

    /// What is due at `now`; a due poll is spent, for `plan` to set the next.
    pub(super) fn take_due(&mut self, now: ContinuousInstant) -> DueWork {
        let polls = self.poll_due.is_some_and(|due| due <= now);
        if polls {
            self.poll_due = None;
        }
        DueWork {
            polls,
            sweeps: self.sweep_due.is_some_and(|due| due <= now),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_poll_runs_only_while_a_process_is_tracked_and_keeps_its_pace() {
        let start = ContinuousInstant::now();
        let mut wakes = StateWakes::default();
        wakes.plan(false, None, start);
        assert_eq!(wakes.next(), None);
        wakes.plan(true, None, start);
        assert_eq!(wakes.next(), Some(start + PID_POLL_INTERVAL));
        wakes.plan(true, None, start + Duration::from_secs(1));
        assert_eq!(wakes.next(), Some(start + PID_POLL_INTERVAL));
        let due = wakes.take_due(start + PID_POLL_INTERVAL);
        assert_eq!(
            due,
            DueWork {
                polls: true,
                sweeps: false
            }
        );
        wakes.plan(false, None, start + PID_POLL_INTERVAL);
        assert_eq!(wakes.next(), None);
    }

    #[test]
    fn the_sweep_wakes_just_past_the_next_failed_worker_due() {
        let start = ContinuousInstant::now();
        let mut wakes = StateWakes::default();
        wakes.plan(false, Some(start), start);
        assert_eq!(wakes.next(), Some(start + SWEEP_MARGIN));
        assert!(!wakes.take_due(start).sweeps);
        assert!(wakes.take_due(start + SWEEP_MARGIN).sweeps);
    }
}
