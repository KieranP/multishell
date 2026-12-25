//! What a Stop's list of the work still out does to the roster.

use std::collections::HashSet;

use super::WorkerRoster;
use crate::control::WorkerReport;
use crate::sessions::agent_states::worker::{OVERFLOW_ID, Worker};

fn listed_ids(out: &[WorkerReport]) -> HashSet<String> {
    out.iter().map(|report| report.id.clone()).collect()
}

impl WorkerRoster {
    /// A Stop that lists what is out outranks the hooks: whatever it leaves
    /// out has ended, and whatever it names is out. Returns the ids taken off.
    pub(in crate::sessions::agent_states) fn keep_only(
        &mut self,
        out: &[WorkerReport],
        shells: &[i32],
    ) -> Vec<String> {
        let listed = listed_ids(out);
        let vouched = self.with_descendants(&listed);
        let holding = self.ancestors_beyond(&vouched);
        let gone: Vec<String> = self
            .workers
            .iter()
            .filter(|worker| match worker.pid {
                Some(pid) => !shells.contains(&pid),
                None => {
                    worker.id != OVERFLOW_ID
                        && !worker.has_failed
                        && !vouched.contains(&worker.id)
                        && !holding.contains(&worker.id)
                }
            })
            .map(|worker| worker.id.clone())
            .collect();
        self.end_unlisted(&gone);
        for worker in &mut self.workers {
            if vouched.contains(&worker.id) {
                worker.was_heard_since_stop = true;
            }
        }
        self.mark_ended(&holding);
        let overflowed_gone: Vec<String> = self
            .overflowed
            .keys()
            .filter(|id| !listed.contains(*id))
            .cloned()
            .collect();
        for id in &overflowed_gone {
            self.forget(id);
        }
        self.add_listed(out);
        self.record_shells(shells);
        gone.into_iter().chain(overflowed_gone).collect()
    }

    /// A worker's stop lists background work only, so it ends just what an
    /// earlier list named, the stopping worker left to its own report.
    pub(in crate::sessions::agent_states) fn keep_only_listed_out(
        &mut self,
        out: &[WorkerReport],
        stopping: Option<&str>,
    ) -> Vec<String> {
        let listed = listed_ids(out);
        let gone: Vec<String> = self
            .workers
            .iter()
            .filter(|worker| {
                worker.was_listed
                    && !worker.has_failed
                    && Some(worker.id.as_str()) != stopping
                    && !listed.contains(&worker.id)
            })
            .map(|worker| worker.id.clone())
            .collect();
        self.end_unlisted(&gone);
        self.add_listed(out);
        gone
    }

    /// A worker and all under it that the program said it ended, as a list
    /// leaving them out would. Returns the ids taken off or marked.
    pub(in crate::sessions::agent_states) fn end_cleared(&mut self, id: &str) -> Vec<String> {
        let cleared = self.with_descendants(&HashSet::from([id.to_owned()]));
        let mut gone: Vec<String> = self
            .workers
            .iter()
            .filter(|worker| cleared.contains(&worker.id) && !worker.has_failed)
            .map(|worker| worker.id.clone())
            .collect();
        self.end_unlisted(&gone);
        if self.overflowed.contains_key(id) {
            self.forget(id);
            gone.push(id.to_owned());
        }
        gone
    }

    /// Work a list leaves out has ended, and a launched worker that never sent
    /// its own stop first was killed, so it is drawn failed until swept.
    fn end_unlisted(&mut self, ids: &[String]) {
        let were_awaiting_resume: HashSet<String> = self
            .workers
            .iter()
            .filter(|worker| worker.awaits_resume)
            .map(|worker| worker.id.clone())
            .collect();
        for id in ids {
            let Some(index) = self.position(id) else {
                continue;
            };
            let worker = &self.workers[index];
            if worker.awaits_resume && !were_awaiting_resume.contains(id) {
                continue;
            }
            if worker.is_background_agent && !worker.last_report_was_its_stop {
                self.workers[index].mark_failed();
            } else {
                self.end(index, true);
            }
        }
    }

    /// Puts on what a list names that is not on the roster, and marks all it names.
    fn add_listed(&mut self, out: &[WorkerReport]) {
        for report in out {
            if !self.is_on_roster(&report.id) {
                let mut worker = Worker::new(&report.id, report.kind.clone());
                worker.mark_named_before_start(report.is_background_shell);
                self.add(worker);
            }
        }
        let listed = listed_ids(out);
        for worker in &mut self.workers {
            if listed.contains(&worker.id) {
                worker.was_listed = true;
            }
        }
    }

    /// Workers not in `ids` themselves, kept on the roster only for those under them.
    fn ancestors_beyond(&self, ids: &HashSet<String>) -> HashSet<String> {
        self.ancestors(ids).difference(ids).cloned().collect()
    }

    fn mark_ended(&mut self, ids: &HashSet<String>) {
        for worker in &mut self.workers {
            if ids.contains(&worker.id) {
                worker.has_ended = true;
            }
        }
    }

    /// A Stop vouches only for workers heard from since the last one.
    pub(in crate::sessions::agent_states) fn mark_out_at_stop(&mut self) {
        for worker in &mut self.workers {
            worker.was_out_at_stop = worker.was_heard_since_stop;
            worker.was_heard_since_stop = false;
        }
    }

    /// What a new turn leaves standing: what a Stop saw out, overflow included,
    /// and listed work, which is background work no interrupt ends.
    pub(in crate::sessions::agent_states) fn keeping_out_at_stop(&self) -> WorkerRoster {
        let out: HashSet<String> = self
            .workers
            .iter()
            .filter(|worker| worker.was_out_at_stop || worker.was_listed || worker.has_failed)
            .map(|worker| worker.id.clone())
            .collect();
        let holding = self.ancestors_beyond(&out);
        let mut kept = WorkerRoster {
            workers: self
                .workers
                .iter()
                .filter(|worker| out.contains(&worker.id) || holding.contains(&worker.id))
                .cloned()
                .collect(),
            retired: self.retired.clone(),
            ..WorkerRoster::default()
        };
        kept.mark_ended(&holding);
        if kept.workers.iter().any(|worker| worker.id == OVERFLOW_ID) {
            kept.overflowed = self.overflowed.clone();
            kept.overflowed_awaiting_start = self.overflowed_awaiting_start.clone();
        }
        let kept_ids: HashSet<String> = kept
            .workers
            .iter()
            .map(|worker| worker.id.clone())
            .collect();
        for worker in &self.workers {
            if !kept_ids.contains(&worker.id) {
                kept.remember_retired(worker.clone());
            }
        }
        kept
    }
}
