//! How soon a file tab reads its file again, and All changes and the Files panel their
//! lists, after a change; see docs/design/files/file-tabs.md.

use std::time::Duration;

use multishell_core::shared::continuous_instant::ContinuousInstant;
use multishell_daemon::ClientError;

/// A change shows in about a quarter second, its read waiting this long for
/// the rest of a burst.
const SETTLE: Duration = Duration::from_millis(75);
/// An agent writing in bursts costs at most a tenth of a core.
const PACE_FACTOR: u32 = 10;

/// What the last read cost and when it ended.
#[derive(Default)]
pub(crate) struct ReadPace {
    pub(super) last_cost: Duration,
    last_end: Option<ContinuousInstant>,
}

impl ReadPace {
    pub(crate) fn note_read(&mut self, cost: Duration) {
        self.last_cost = cost;
        self.last_end = Some(ContinuousInstant::now());
    }

    /// `note_read`, but for one the connection cut off.
    pub(crate) fn note_answered<T>(&mut self, cost: Duration, read: &Result<T, ClientError>) {
        if !is_cut_off(read) {
            self.note_read(cost);
        }
    }

    /// What a read led to, so the next waits for the whole of it.
    pub(super) fn note_further_cost(&mut self, cost: Duration) {
        self.note_read(self.last_cost + cost);
    }

    pub(crate) fn wait(&self) -> Duration {
        self.rest().max(SETTLE)
    }

    /// The same for changes told of no faster than git's status is read, with no burst to settle.
    pub(crate) fn rest(&self) -> Duration {
        let since_last = self.last_end.map_or(Duration::MAX, |end| end.elapsed());
        rest_after(self.last_cost, since_last)
    }
}

/// A host gone takes up to a minute to notice, which is not what a read of its files costs.
pub(super) fn is_cut_off<T>(read: &Result<T, ClientError>) -> bool {
    matches!(read, Err(ClientError::Disconnected))
}

fn rest_after(cost: Duration, since_last: Duration) -> Duration {
    (cost * PACE_FACTOR).saturating_sub(since_last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_first_read_waits_out_the_settle_alone() {
        assert_eq!(ReadPace::default().wait(), SETTLE);
        assert_eq!(ReadPace::default().rest(), Duration::ZERO);
    }

    #[test]
    fn a_reads_further_costs_are_waited_for_until_the_next_read() {
        let (listed, read) = (Duration::from_secs(1), Duration::from_secs(2));
        let mut pace = ReadPace::default();

        pace.note_read(listed);
        pace.note_further_cost(read);
        assert_eq!(pace.last_cost, listed + read);

        pace.note_read(listed);
        assert_eq!(pace.last_cost, listed);
    }

    #[test]
    fn a_read_waits_for_ten_times_the_last_ones_cost_less_the_time_since_it() {
        let cost = Duration::from_millis(100);

        for (since_last, rest) in [(0, 1000), (400, 600), (950, 50), (5000, 0)] {
            let rested = rest_after(cost, Duration::from_millis(since_last));
            assert_eq!(rested, Duration::from_millis(rest), "{since_last} ms on");
        }
    }
}
