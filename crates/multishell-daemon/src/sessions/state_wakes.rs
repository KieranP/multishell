//! When states next want looking at with no report coming: the pid poll and
//! the failed workers' sweep. See Docs/design/agents/background-work.md.

use std::time::{Duration, Instant};

/// An interrupt sends no stop, so a tracked process is checked this often.
pub(super) const PID_POLL_INTERVAL: Duration = Duration::from_secs(2);
/// Past the due time, so the row stamped then is strictly before the cutoff.
const SWEEP_MARGIN: Duration = Duration::from_millis(100);

#[derive(Debug, Default)]
pub(super) struct StateWakes {
    poll_due: Option<Instant>,
    sweep_due: Option<Instant>,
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
    pub(super) fn plan(&mut self, is_tracking: bool, failed_sweep: Option<Instant>, now: Instant) {
        if !is_tracking {
            self.poll_due = None;
        } else if self.poll_due.is_none() {
            self.poll_due = Some(now + PID_POLL_INTERVAL);
        }
        self.sweep_due = failed_sweep.map(|due| due + SWEEP_MARGIN);
    }

    pub(super) fn next(&self) -> Option<Instant> {
        [self.poll_due, self.sweep_due].into_iter().flatten().min()
    }

    /// What is due at `now`; a due poll is spent, for `plan` to set the next.
    pub(super) fn take_due(&mut self, now: Instant) -> DueWork {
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

/// Never returns where nothing is due.
pub(super) async fn sleep_until(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline.into()).await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_poll_runs_only_while_a_process_is_tracked_and_keeps_its_pace() {
        let start = Instant::now();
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
        let start = Instant::now();
        let mut wakes = StateWakes::default();
        wakes.plan(false, Some(start), start);
        assert_eq!(wakes.next(), Some(start + SWEEP_MARGIN));
        assert!(!wakes.take_due(start).sweeps);
        assert!(wakes.take_due(start + SWEEP_MARGIN).sweeps);
    }
}
