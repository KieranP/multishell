//! Who launched whom, through the parents still on the roster, and the
//! memory of workers taken off so a child named late still finds its parent.

use std::collections::{HashMap, HashSet};

use super::WorkerRoster;
use crate::control::ROSTER_CAPACITY;
use crate::sessions::agent_states::worker::{OVERFLOW_ID, Worker};

/// Far more parents than a fan-out names; the oldest is forgotten past it.
const RETIRED_LIMIT: usize = 64;

impl WorkerRoster {
    /// Every worker above one of the ids.
    pub(super) fn ancestors(&self, ids: &HashSet<String>) -> HashSet<String> {
        let mut parents: HashMap<&str, Option<&str>> = HashMap::new();
        for worker in &self.workers {
            parents
                .entry(worker.id.as_str())
                .or_insert(worker.parent_id.as_deref());
        }
        let mut found = HashSet::new();
        for id in ids {
            let mut next = parents.get(id.as_str()).copied().flatten();
            while let Some(parent_id) = next {
                if !parents.contains_key(parent_id) || !found.insert(parent_id.to_owned()) {
                    break;
                }
                next = parents.get(parent_id).copied().flatten();
            }
        }
        found
    }

    /// The ids and every worker under one of them. Claude's Stop lists only
    /// background work, so a foreground worker is out while its parent is.
    pub(super) fn with_descendants(&self, ids: &HashSet<String>) -> HashSet<String> {
        let mut found = ids.clone();
        let mut is_growing = true;
        while is_growing {
            is_growing = false;
            for worker in &self.workers {
                let is_under_found = worker
                    .parent_id
                    .as_ref()
                    .is_some_and(|parent_id| found.contains(parent_id));
                if is_under_found && found.insert(worker.id.clone()) {
                    is_growing = true;
                }
            }
        }
        found
    }

    pub(super) fn remember_retired(&mut self, worker: Worker) {
        if worker.pid.is_some() || worker.id == OVERFLOW_ID {
            return;
        }
        self.retired.retain(|retired| retired.id != worker.id);
        self.retired.push(worker);
        let excess = self.retired.len().saturating_sub(RETIRED_LIMIT);
        self.retired.drain(..excess);
    }

    /// A parent named after it retired goes back on above its child, stopped,
    /// and so does its own, so the child is drawn where it belongs.
    pub(super) fn bring_back_retired_parents(&mut self, id: &str) {
        let mut child_id = id.to_owned();
        while let Some(child_index) = self.position(&child_id) {
            let child = self.workers.get(child_index);
            let Some(parent_id) = child.and_then(|child| child.parent_id.clone()) else {
                return;
            };
            if self.is_on_roster(&parent_id) || self.workers.len() >= ROSTER_CAPACITY {
                return;
            }
            let Some(retired_index) = self
                .retired
                .iter()
                .rposition(|retired| retired.id == parent_id)
            else {
                return;
            };
            let mut parent = self.retired.remove(retired_index);
            parent.has_ended = true;
            parent.occurrences = 1;
            self.workers.insert(child_index, parent);
            child_id = parent_id;
        }
    }
}
