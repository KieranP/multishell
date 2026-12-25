//! When and at what cost each worktree's status was last read, and which reads are under way. See
//! docs/design/worktrees/watching-and-status-reads.md.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use multishell_core::shared::continuous_instant::ContinuousInstant;

/// How often a worktree's status may be read: never twice within the minimum
/// gap, and a slow read holds the next back ten times what it cost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StatusReadPace {
    /// File events come in bursts while a build writes, each would spawn git.
    minimum_gap: Duration,
    /// The disk spends at most one part in this many on a worktree's status.
    cost_multiple: u32,
}

impl StatusReadPace {
    pub(crate) const STANDARD: StatusReadPace = StatusReadPace {
        minimum_gap: Duration::from_secs(1),
        cost_multiple: 10,
    };

    /// `None` for a worktree never read, which is due now.
    fn next_due(self, last: Option<&LastRead>) -> Option<ContinuousInstant> {
        let last = last?;
        Some(last.at + self.minimum_gap.max(last.cost * self.cost_multiple))
    }
}

#[derive(Clone, Copy, Debug)]
struct LastRead {
    at: ContinuousInstant,
    cost: Duration,
}

/// A read under way, which `finish` hands back.
#[derive(Debug)]
pub(crate) struct ReadTicket {
    generation: u64,
    serial: u64,
    worktree: PathBuf,
}

#[derive(Debug)]
pub(crate) struct StatusReadLog {
    pace: StatusReadPace,
    last_reads: HashMap<PathBuf, LastRead>,
    generation: u64,
    serial: u64,
    reading_serial: HashMap<PathBuf, u64>,
    landed_serial: HashMap<PathBuf, u64>,
    /// A forgotten worktree's reads still running count for nothing: one made
    /// again at the path is another checkout.
    forgotten_while_reading: HashMap<PathBuf, u64>,
}

impl StatusReadLog {
    pub(crate) fn new(pace: StatusReadPace) -> StatusReadLog {
        StatusReadLog {
            pace,
            last_reads: HashMap::new(),
            generation: 0,
            serial: 0,
            reading_serial: HashMap::new(),
            landed_serial: HashMap::new(),
            forgotten_while_reading: HashMap::new(),
        }
    }

    pub(crate) fn is_due(&self, worktree: &Path, now: ContinuousInstant) -> bool {
        self.next_due(worktree).is_none_or(|due| now >= due)
    }

    /// When this worktree may next be read, which may have passed.
    pub(crate) fn next_due(&self, worktree: &Path) -> Option<ContinuousInstant> {
        self.pace.next_due(self.last_reads.get(worktree))
    }

    /// Only a read that badged a row: one thrown away paces nothing.
    pub(crate) fn remember(&mut self, worktree: &Path, cost: Duration, at: ContinuousInstant) {
        self.last_reads
            .insert(worktree.to_path_buf(), LastRead { at, cost });
    }

    pub(crate) fn forget(&mut self, worktree: &Path) {
        self.last_reads.remove(worktree);
        self.landed_serial.remove(worktree);
        if self.reading_serial.contains_key(worktree) {
            self.forgotten_while_reading
                .insert(worktree.to_path_buf(), self.serial);
        }
    }

    pub(crate) fn is_reading(&self, worktree: &Path) -> bool {
        self.reading_serial.contains_key(worktree)
    }

    pub(crate) fn begin(&mut self, worktree: &Path) -> ReadTicket {
        self.serial += 1;
        self.reading_serial
            .insert(worktree.to_path_buf(), self.serial);
        ReadTicket {
            generation: self.generation,
            serial: self.serial,
            worktree: worktree.to_path_buf(),
        }
    }

    /// The row goes free unless a later read took it. Whether git's answer
    /// counts: none from before an invalidation, or beneath a later read's.
    pub(crate) fn finish(&mut self, ticket: &ReadTicket, is_answered: bool) -> bool {
        let worktree = &ticket.worktree;
        if self.reading_serial.get(worktree) == Some(&ticket.serial) {
            self.reading_serial.remove(worktree);
        }
        if ticket.generation != self.generation {
            return false;
        }
        let landed = self.landed_serial.get(worktree).copied().unwrap_or(0);
        let forgotten = self
            .forgotten_while_reading
            .get(worktree)
            .copied()
            .unwrap_or(0);
        let counts = is_answered && ticket.serial > landed.max(forgotten);
        // The mark outlives a later read that failed, since an older read
        // may still be running; one that counts sits above it for good.
        if counts {
            self.landed_serial.insert(worktree.clone(), ticket.serial);
            self.forgotten_while_reading.remove(worktree);
        }
        counts
    }

    /// What a badge counts has changed, so every reading is worthless and
    /// every worktree is due again, a read under way included.
    pub(crate) fn invalidate(&mut self) {
        self.generation += 1;
        self.last_reads.clear();
        self.reading_serial.clear();
        self.forgotten_while_reading.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNPACED: StatusReadPace = StatusReadPace {
        minimum_gap: Duration::ZERO,
        cost_multiple: 0,
    };

    fn first() -> PathBuf {
        PathBuf::from("/trees/a")
    }

    fn second() -> PathBuf {
        PathBuf::from("/trees/b")
    }

    fn log() -> StatusReadLog {
        StatusReadLog::new(StatusReadPace::STANDARD)
    }

    #[test]
    fn a_worktree_never_read_is_due() {
        assert!(log().is_due(&first(), ContinuousInstant::now()));
        assert_eq!(log().next_due(&first()), None);
    }

    #[test]
    fn a_slow_read_holds_the_next_one_back_and_a_quick_one_does_not() {
        let mut log = log();
        let now = ContinuousInstant::now();
        log.remember(&first(), Duration::from_secs(2), now);
        log.remember(&second(), Duration::from_millis(10), now);
        let just_after = now + Duration::from_secs(1);

        assert!(!log.is_due(&first(), just_after));
        assert!(log.is_due(&second(), just_after));
        assert!(log.is_due(&first(), now + Duration::from_secs(21)));
    }

    #[test]
    fn a_quick_read_is_not_asked_again_within_the_minimum_gap() {
        let mut log = log();
        let now = ContinuousInstant::now();
        log.remember(&first(), Duration::from_millis(20), now);

        assert!(!log.is_due(&first(), now + Duration::from_millis(400)));
        assert_eq!(log.next_due(&first()), Some(now + Duration::from_secs(1)));
    }

    #[test]
    fn a_slow_read_is_next_due_at_ten_times_its_cost() {
        let mut log = log();
        let now = ContinuousInstant::now();
        log.remember(&first(), Duration::from_secs(3), now);

        assert_eq!(log.next_due(&first()), Some(now + Duration::from_secs(30)));
    }

    #[test]
    fn an_unpaced_log_asks_again_whatever_the_read_cost() {
        let mut log = StatusReadLog::new(UNPACED);
        let now = ContinuousInstant::now();
        log.remember(&first(), Duration::from_secs(30), now);

        assert!(log.is_due(&first(), now));
    }

    #[test]
    fn a_worktree_that_went_paces_nothing() {
        let mut log = log();
        let now = ContinuousInstant::now();
        log.remember(&first(), Duration::from_secs(2), now);
        log.remember(&second(), Duration::from_secs(2), now);
        log.forget(&first());

        assert!(log.is_due(&first(), now));
        assert!(!log.is_due(&second(), now));
    }

    #[test]
    fn a_read_under_way_when_the_indicator_changed_no_longer_counts() {
        let mut log = log();
        let stale = log.begin(&first());
        log.remember(&first(), Duration::from_secs(2), ContinuousInstant::now());
        log.invalidate();

        assert!(!log.is_reading(&first()));
        assert!(log.is_due(&first(), ContinuousInstant::now()));
        assert!(!log.finish(&stale, true));
    }

    #[test]
    fn a_row_is_held_until_the_read_that_took_it_last_finishes() {
        let mut log = log();
        let older = log.begin(&first());
        let newer = log.begin(&first());

        log.finish(&older, true);
        assert!(log.is_reading(&first()));

        log.finish(&newer, true);
        assert!(!log.is_reading(&first()));
    }

    #[test]
    fn a_stale_read_finishing_lets_go_of_nothing_the_new_one_holds() {
        let mut log = log();
        let stale = log.begin(&first());
        log.invalidate();
        let fresh = log.begin(&first());

        assert!(!log.finish(&stale, true));
        assert!(log.is_reading(&first()));
        assert!(log.finish(&fresh, true));
    }

    #[test]
    fn a_later_read_that_got_no_answer_leaves_the_earlier_ones_answer_counting() {
        let mut log = log();
        let older = log.begin(&first());
        let newer = log.begin(&first());

        assert!(!log.finish(&newer, false));
        assert!(log.finish(&older, true));
    }

    #[test]
    fn a_read_begun_before_its_worktree_was_forgotten_counts_for_nothing() {
        let mut log = log();
        let read = log.begin(&first());
        log.forget(&first());

        assert!(!log.finish(&read, true));
        let again = log.begin(&first());
        assert!(log.finish(&again, true));
    }

    #[test]
    fn an_older_read_landing_first_still_counts_while_the_later_one_runs() {
        let mut log = log();
        let older = log.begin(&first());
        let newer = log.begin(&first());

        assert!(log.finish(&older, true));
        assert!(log.finish(&newer, true));
    }

    #[test]
    fn an_older_read_landing_last_never_counts_beneath_the_later_one() {
        let mut log = log();
        let older = log.begin(&first());
        let other = log.begin(&second());
        let newer = log.begin(&first());

        assert!(log.finish(&newer, true));
        assert!(!log.finish(&older, true));
        assert!(log.finish(&other, true));
    }

    #[test]
    fn a_read_begun_before_a_forget_never_counts_after_a_later_read_fails() {
        let mut log = StatusReadLog::new(StatusReadPace::STANDARD);
        let worktree = PathBuf::from("/trees/a");
        let old_checkout = log.begin(&worktree);
        log.forget(&worktree);
        let forced = log.begin(&worktree);
        assert!(!log.finish(&forced, false));
        assert!(!log.finish(&old_checkout, true));
    }
}
