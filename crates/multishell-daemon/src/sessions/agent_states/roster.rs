//! The workers one agent still has out, in the order they started; see
//! docs/design/agents/subagents.md.

mod lineage;
mod overflow;
mod stop_lists;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashSet};

use multishell_core::shared::continuous_instant::ContinuousInstant;

use super::worker::{OVERFLOW_ID, Worker};
use crate::control::{ROSTER_CAPACITY, WorkerPhase, WorkerReport};

/// A place a report touched, and whether more than one worker was under it:
/// a start repeated under one id makes which reported unknowable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Place {
    pub(super) id: String,
    pub(super) is_shared: bool,
}

impl Place {
    pub(super) fn named(id: &str) -> Place {
        Place {
            id: id.to_owned(),
            is_shared: false,
        }
    }

    fn of(worker: &Worker) -> Place {
        Place {
            id: worker.id.clone(),
            is_shared: worker.occurrences > 1,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct WorkerRoster {
    pub(super) workers: Vec<Worker>,
    /// Workers past the roster limit by id, all under the one overflow place,
    /// so a tool call is told from a new worker and a stray end from their own.
    overflowed: BTreeMap<String, u32>,
    /// Overflowed workers a launch or list named before their start, which is
    /// then theirs rather than a second worker's.
    overflowed_awaiting_start: HashSet<String>,
    /// Workers taken off, newest last, so a child whose parent is named only
    /// after that parent ended is still drawn under it.
    retired: Vec<Worker>,
}

impl WorkerRoster {
    pub(super) fn is_empty(&self) -> bool {
        self.workers.is_empty() && self.overflowed.is_empty()
    }

    /// A failed row is drawn until swept but holds no Working.
    pub(super) fn has_work_out(&self) -> bool {
        self.workers.iter().any(|worker| !worker.has_failed)
    }

    /// More than the places where an agent named two alike; a failed one is
    /// not out.
    pub(super) fn worker_count(&self) -> u32 {
        self.workers
            .iter()
            .filter(|worker| !worker.has_failed)
            .map(|worker| worker.occurrences)
            .sum()
    }

    fn position(&self, id: &str) -> Option<usize> {
        self.workers.iter().position(|worker| worker.id == id)
    }

    fn ids_where(&self, is_included: impl Fn(&Worker) -> bool) -> impl Iterator<Item = String> {
        self.workers
            .iter()
            .filter(move |worker| is_included(worker))
            .map(|worker| worker.id.clone())
    }

    fn worker_mut(&mut self, id: &str) -> Option<&mut Worker> {
        self.workers.iter_mut().find(|worker| worker.id == id)
    }

    /// A background shell's end is its exit, never a hook's.
    fn first_named_index(&self) -> Option<usize> {
        self.workers.iter().position(|worker| {
            !worker.is_anonymous()
                && !worker.is_background_shell()
                && !worker.has_ended
                && !worker.has_failed
                && worker.id != OVERFLOW_ID
        })
    }

    fn has_child(&self, parent_id: &str) -> bool {
        self.workers
            .iter()
            .any(|worker| worker.parent_id.as_deref() == Some(parent_id))
    }

    /// A start or a tool call puts a worker on, its end takes it off. Returns
    /// the place touched; `asking` are the workers with a prompt up.
    pub(super) fn record(&mut self, report: &WorkerReport, asking: &HashSet<String>) -> Place {
        let is_anonymous = report.is_anonymous();
        match report.phase {
            WorkerPhase::Ended => self.record_end(report, asking),
            // A tool call names no worker either, so it is one already out,
            // and only a start puts another unnamed place on the roster.
            WorkerPhase::Working if is_anonymous => {
                if let Some(worker) = self.workers.iter().rfind(|it| it.is_anonymous()) {
                    return Place::of(worker);
                }
                if self.overflowed_anonymous_id().is_some() {
                    return self.overflow_place();
                }
                self.add(Worker::new(&Worker::anonymous_id(), report.kind.clone()))
            }
            WorkerPhase::Working if report.is_paused => self.record_own_stop(report),
            WorkerPhase::Started | WorkerPhase::Working => {
                self.record_start_or_tool_call(report, is_anonymous)
            }
        }
    }

    fn record_end(&mut self, report: &WorkerReport, asking: &HashSet<String>) -> Place {
        if let Some(id) = self.overflowed_id_ended_by(report) {
            return self.remove_from_overflow(&id);
        }
        let index = self.ending_index(report, asking);
        let Some(worker) = index.and_then(|index| self.workers.get_mut(index)) else {
            return Place::named(&report.id);
        };
        let place = Place::of(worker);
        if report.has_failed {
            worker.mark_failed();
        } else {
            self.end(&place.id, false);
        }
        place
    }

    fn record_start_or_tool_call(&mut self, report: &WorkerReport, is_anonymous: bool) -> Place {
        let id = if is_anonymous {
            Worker::anonymous_id()
        } else {
            report.id.clone()
        };
        let Some(worker) = self.worker_mut(&id) else {
            if !self.overflowed.contains_key(&id) {
                let mut added = Worker::from_report(report, &id);
                added.last_report_was_its_stop = report.is_paused;
                let place = self.add(added);
                self.bring_back_retired_parents(&id);
                return place;
            }
            if report.phase == WorkerPhase::Started && !self.overflowed_awaiting_start.remove(&id) {
                self.add_to_overflow(&id);
            }
            if let Some(overflow) = self.worker_mut(OVERFLOW_ID) {
                overflow.was_heard_since_stop = true;
            }
            return self.overflow_place();
        };
        // A tool call from one already out says nothing; a second start under
        // its id is a second worker an agent named without an id.
        worker.was_heard_since_stop = true;
        worker.has_ended = false;
        worker.awaits_resume = false;
        worker.has_failed = false;
        worker.failed_at = None;
        worker.last_report_was_its_stop = report.is_paused;
        worker.adopt_details(report);
        if report.phase == WorkerPhase::Started && worker.awaits_start {
            worker.awaits_start = false;
            if report.kind.is_some() {
                worker.kind.clone_from(&report.kind);
            }
        } else if report.phase == WorkerPhase::Started {
            worker.occurrences += 1;
        }
        let place = Place::of(worker);
        self.bring_back_retired_parents(&id);
        place
    }

    /// A worker's own stop, which hooks may deliver after a list that already
    /// ended it: it then finished, so it is never put back or revived.
    fn record_own_stop(&mut self, report: &WorkerReport) -> Place {
        let Some(worker) = self.worker_mut(&report.id) else {
            return Place::named(&report.id);
        };
        if worker.has_failed {
            self.retire(&HashSet::from([report.id.clone()]));
            return Place::named(&report.id);
        }
        worker.was_heard_since_stop = true;
        worker.last_report_was_its_stop = true;
        worker.adopt_details(report);
        Place::of(worker)
    }

    /// Under its launcher from the start. Background work is in every list
    /// while it runs, so the first list to leave it out ends it.
    pub(super) fn record_launch(&mut self, report: &WorkerReport) {
        let is_background_agent = !report.is_background_shell;
        if let Some(worker) = self.worker_mut(&report.id) {
            worker.adopt_details(report);
            worker.was_listed = true;
            worker.is_background_agent = is_background_agent;
        } else if !self.is_on_roster(&report.id) {
            let mut launched = Worker::from_report(report, &report.id);
            launched.mark_named_before_start(!is_background_agent);
            launched.was_listed = true;
            launched.is_background_agent = is_background_agent;
            self.add(launched);
        }
        self.bring_back_retired_parents(&report.id);
    }

    /// A task the agent stopped, and everything under it, which Claude stops
    /// with it, drawn as failed until swept. Returns the ids it marked.
    pub(super) fn record_kill(&mut self, id: &str) -> Vec<String> {
        let killed = self.with_descendants(&HashSet::from([id.to_owned()]));
        for worker in &mut self.workers {
            if killed.contains(&worker.id) {
                worker.mark_failed();
            }
        }
        self.ids_where(|worker| killed.contains(&worker.id))
            .collect()
    }

    /// Which place an end takes: a named one its own, an unnamed one the last
    /// asking. Any place rather than none, or a leftover holds Done all turn.
    fn ending_index(&self, report: &WorkerReport, asking: &HashSet<String>) -> Option<usize> {
        if !report.is_anonymous() {
            return self.position(&report.id);
        }
        self.workers
            .iter()
            .rposition(|worker| worker.is_anonymous() && asking.contains(&worker.id))
            .or_else(|| self.workers.iter().rposition(Worker::is_anonymous))
            .or_else(|| self.first_named_index())
    }

    /// One place per pid, however many Stops name it.
    pub(super) fn record_shells(&mut self, pids: &[i32]) {
        // A Stop that finds one still running has heard from it.
        for worker in &mut self.workers {
            if worker.pid.is_some_and(|pid| pids.contains(&pid)) {
                worker.was_heard_since_stop = true;
            }
        }
        let mut kept: HashSet<i32> = self
            .workers
            .iter()
            .filter_map(|worker| worker.pid)
            .collect();
        for &pid in pids {
            if kept.insert(pid) {
                self.add(Worker::shell(pid));
            }
        }
    }

    fn is_on_roster(&self, id: &str) -> bool {
        self.overflowed.contains_key(id) || self.position(id).is_some()
    }

    /// Past the limit a worker shares one overflow place, so none still out is dropped until it
    /// holds the overflow limit of ids. A shell is dropped, its pid having nowhere to go there.
    fn add(&mut self, worker: Worker) -> Place {
        let placed = self.workers.len() - usize::from(self.position(OVERFLOW_ID).is_some());
        if placed < ROSTER_CAPACITY {
            let place = Place::named(&worker.id);
            self.workers.push(worker);
            return place;
        }
        if worker.pid.is_some() || !self.add_to_overflow(&worker.id) {
            return Place::named(&worker.id);
        }
        if worker.awaits_start {
            self.overflowed_awaiting_start.insert(worker.id);
        }
        self.overflow_place()
    }

    /// Takes a worker off wherever it is, every start under its id included.
    pub(super) fn forget(&mut self, id: &str) {
        self.workers.retain(|worker| worker.id != id);
        for _ in 0..self.overflowed.get(id).copied().unwrap_or(0) {
            self.remove_from_overflow(id);
        }
        self.retire_ended_with_nothing_under();
    }

    /// One of a place's occurrences, or with its last the worker itself, which
    /// stays stopped while a worker it launched is out.
    fn end(&mut self, id: &str, ends_every_start: bool) {
        let has_child = self.has_child(id);
        let Some(worker) = self.worker_mut(id) else {
            return;
        };
        if worker.occurrences > 1 && !ends_every_start {
            worker.occurrences -= 1;
        } else if has_child {
            worker.occurrences = 1;
            worker.has_ended = true;
        } else {
            self.retire(&HashSet::from([id.to_owned()]));
        }
    }

    /// Takes the workers off, remembered as retired, and any stopped parent
    /// left holding nothing.
    fn retire(&mut self, ids: &HashSet<String>) {
        let (gone, kept) = std::mem::take(&mut self.workers)
            .into_iter()
            .partition(|worker| ids.contains(&worker.id));
        self.workers = kept;
        for worker in gone {
            self.remember_retired(worker);
        }
        self.retire_ended_with_nothing_under();
    }

    /// One that paused is woken by the end of its own work, so it waits a list.
    fn retire_ended_with_nothing_under(&mut self) {
        while let Some(index) = self.workers.iter().position(|worker| {
            worker.has_ended && !worker.awaits_resume && !self.has_child(&worker.id)
        }) {
            match self.workers.get_mut(index) {
                Some(worker) if worker.last_report_was_its_stop => worker.awaits_resume = true,
                _ => {
                    let worker = self.workers.remove(index);
                    self.remember_retired(worker);
                }
            }
        }
    }

    /// When the longest-failed row failed, `None` with none stamped.
    pub(super) fn earliest_failure(&self) -> Option<ContinuousInstant> {
        self.workers
            .iter()
            .filter_map(|worker| worker.failed_at)
            .min()
    }

    /// Takes off the failed rows stamped before `cutoff`. Returns their ids.
    pub(super) fn remove_failed(&mut self, cutoff: ContinuousInstant) -> Vec<String> {
        let gone: Vec<String> = self
            .ids_where(|worker| worker.has_failed && worker.failed_at.is_some_and(|at| at < cutoff))
            .collect();
        self.retire(&gone.iter().cloned().collect());
        gone
    }

    pub(super) fn has_unstamped_times(&self) -> bool {
        self.workers.iter().any(|worker| {
            worker.started_at.is_none() || (worker.has_failed && worker.failed_at.is_none())
        })
    }

    /// A start's time, and a failure's, which the sweep counts from.
    pub(super) fn stamp_times(&mut self, now: ContinuousInstant) {
        for worker in &mut self.workers {
            worker.started_at.get_or_insert(now);
            if worker.has_failed {
                worker.failed_at.get_or_insert(now);
            }
        }
    }
}
