//! The one place every worker past the roster limit shares.

use super::{Place, WorkerRoster};
use crate::control::WorkerReport;
use crate::sessions::agent_states::worker::{ANONYMOUS_PREFIX, OVERFLOW_ID, Worker};

/// How many ids the overflow place tells apart; a worker past that is dropped.
const OVERFLOW_LIMIT: usize = 1024;

impl WorkerRoster {
    pub(super) fn overflowed_anonymous_id(&self) -> Option<String> {
        self.overflowed
            .keys()
            .find(|id| id.starts_with(ANONYMOUS_PREFIX))
            .cloned()
    }

    pub(super) fn overflow_place(&self) -> Place {
        let overflow = self.workers.iter().find(|it| it.id == OVERFLOW_ID);
        overflow.map_or_else(|| Place::named(OVERFLOW_ID), Place::of)
    }

    /// The overflowed worker an end takes, in `ending_index`'s order: an unnamed end takes an
    /// unnamed one first, and any only where no named place is left.
    pub(super) fn overflowed_id_ended_by(&self, report: &WorkerReport) -> Option<String> {
        if !report.is_anonymous() {
            return self
                .overflowed
                .contains_key(&report.id)
                .then(|| report.id.clone());
        }
        if self.workers.iter().any(Worker::is_anonymous) {
            return None;
        }
        self.overflowed_anonymous_id().or_else(|| {
            self.first_named_index()
                .is_none()
                .then(|| self.overflowed.keys().next().cloned())
                .flatten()
        })
    }

    /// `false` for a new id once the overflow place holds the limit of them.
    pub(super) fn add_to_overflow(&mut self, id: &str) -> bool {
        if !self.overflowed.contains_key(id) && self.overflowed.len() >= OVERFLOW_LIMIT {
            return false;
        }
        *self.overflowed.entry(id.to_owned()).or_default() += 1;
        match self.worker_mut(OVERFLOW_ID) {
            Some(overflow) => overflow.occurrences += 1,
            None => self.workers.push(Worker::new(OVERFLOW_ID, None)),
        }
        true
    }

    pub(super) fn remove_from_overflow(&mut self, id: &str) -> Place {
        let place = self.overflow_place();
        match self.overflowed.get_mut(id) {
            Some(count) if *count > 1 => *count -= 1,
            _ => {
                self.overflowed.remove(id);
                self.overflowed_awaiting_start.remove(id);
            }
        }
        match self.worker_mut(OVERFLOW_ID) {
            Some(overflow) if overflow.occurrences > 1 => overflow.occurrences -= 1,
            _ => self.workers.retain(|it| it.id != OVERFLOW_ID),
        }
        place
    }
}
