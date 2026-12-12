//! When and at what cost each branch's merge verdict was last read, and how
//! much re-asking one round may start across its projects; see
//! Docs/design/merged-branch.md.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A branch never read is taken to cost this against the round.
const UNMEASURED_COST: Duration = Duration::from_millis(250);

/// A round starts re-asks until their last costs add up to this, and always one
/// a project: `git cherry` took 0.6 to 1.3 s a branch on a 7,700-commit repository.
pub(crate) const MERGE_READ_BUDGET: Duration = Duration::from_secs(2);

/// A branch of a project, which one verdict answers.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct MergeReadKey {
    project: PathBuf,
    branch: String,
}

impl MergeReadKey {
    pub(crate) fn new(project: &Path, branch: &str) -> MergeReadKey {
        MergeReadKey {
            project: project.to_path_buf(),
            branch: branch.to_owned(),
        }
    }

    pub(crate) fn branch(&self) -> &str {
        &self.branch
    }
}

#[derive(Clone, Copy, Debug)]
struct LastRead {
    at: Instant,
    cost: Duration,
}

#[derive(Debug)]
pub(crate) struct MergeReadLog {
    budget: Duration,
    reads: HashMap<MergeReadKey, LastRead>,
    spent: Duration,
    has_reads_left_over: bool,
}

impl MergeReadLog {
    pub(crate) fn new(budget: Duration) -> MergeReadLog {
        MergeReadLog {
            budget,
            reads: HashMap::new(),
            spent: Duration::ZERO,
            has_reads_left_over: false,
        }
    }

    /// The round asks every project; each project's re-asks draw on what the
    /// ones before left, and a lone scan meanwhile leaves it alone.
    pub(crate) fn begin_round(&mut self) {
        self.spent = Duration::ZERO;
        self.has_reads_left_over = false;
    }

    /// Whether an admit since the round began left a read out for the budget.
    pub(crate) fn has_reads_left_over(&self) -> bool {
        self.has_reads_left_over
    }

    /// The reads that fit: every branch never read, having no badge to wait
    /// behind, then the longest since answered. Alone, a budget of its own.
    pub(crate) fn admit(
        &mut self,
        keys: &[MergeReadKey],
        is_sharing_round: bool,
    ) -> HashSet<MergeReadKey> {
        let mut used = if is_sharing_round {
            self.spent
        } else {
            Duration::ZERO
        };
        let mut admitted: HashSet<MergeReadKey> = keys
            .iter()
            .filter(|key| !self.reads.contains_key(*key))
            .cloned()
            .collect();
        used += UNMEASURED_COST * admitted.len() as u32;
        let mut answered: Vec<(usize, &MergeReadKey, LastRead)> = keys
            .iter()
            .enumerate()
            .filter_map(|(offset, key)| Some((offset, key, *self.reads.get(key)?)))
            .collect();
        answered.sort_by_key(|(offset, _, read)| (read.at, *offset));
        for (_, key, read) in answered {
            if !admitted.is_empty() && used + read.cost > self.budget {
                break;
            }
            admitted.insert(key.clone());
            used += read.cost;
        }
        if is_sharing_round {
            self.spent = used;
        }
        let asked: HashSet<&MergeReadKey> = keys.iter().collect();
        if admitted.len() < asked.len() {
            self.has_reads_left_over = true;
        }
        admitted
    }

    /// A failed read too, or it stays never read and goes unpaced each round.
    pub(crate) fn remember(&mut self, key: MergeReadKey, cost: Duration, at: Instant) {
        self.reads.insert(key, LastRead { at, cost });
    }

    pub(crate) fn forget(&mut self, key: &MergeReadKey) {
        self.reads.remove(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(branch: &str) -> MergeReadKey {
        MergeReadKey::new(Path::new("/code/widgets"), branch)
    }

    fn keys(branches: &[&str]) -> Vec<MergeReadKey> {
        branches.iter().map(|branch| key(branch)).collect()
    }

    fn costing(log: &mut MergeReadLog, branches: &[&str], cost: Duration) {
        for branch in branches {
            log.remember(key(branch), cost, Instant::now());
        }
    }

    #[test]
    fn a_round_takes_reads_until_their_last_costs_fill_the_budget() {
        let mut log = MergeReadLog::new(Duration::from_secs(2));
        costing(&mut log, &["a", "b", "c"], Duration::from_secs(1));

        assert_eq!(log.admit(&keys(&["a", "b", "c"]), false).len(), 2);
    }

    #[test]
    fn a_round_that_leaves_reads_unasked_says_so_until_the_next_begins() {
        let mut log = MergeReadLog::new(Duration::from_secs(1));
        costing(&mut log, &["a", "b"], Duration::from_secs(1));
        log.begin_round();

        log.admit(&keys(&["a", "b"]), true);
        assert!(log.has_reads_left_over());

        log.begin_round();
        assert!(!log.has_reads_left_over());
    }

    #[test]
    fn every_branch_never_read_is_admitted_whatever_the_budget() {
        let mut log = MergeReadLog::new(Duration::ZERO);

        assert_eq!(log.admit(&keys(&["a", "b", "c"]), false).len(), 3);
    }

    #[test]
    fn the_projects_of_one_round_share_the_budget_and_each_still_gets_one() {
        let mut log = MergeReadLog::new(Duration::from_secs(2));
        costing(&mut log, &["a", "b", "c", "d"], Duration::from_secs(1));

        assert_eq!(log.admit(&keys(&["a", "b"]), true).len(), 2);
        assert_eq!(log.admit(&keys(&["c", "d"]), true).len(), 1);
    }

    #[test]
    fn one_read_costing_more_than_the_budget_still_runs() {
        let mut log = MergeReadLog::new(Duration::from_secs(1));
        costing(&mut log, &["slow"], Duration::from_secs(5));

        assert_eq!(
            log.admit(&keys(&["slow"]), false),
            HashSet::from([key("slow")])
        );
    }

    #[test]
    fn a_branch_never_read_goes_first_then_the_longest_since_answered() {
        let mut log = MergeReadLog::new(Duration::ZERO);
        let earlier = Instant::now();
        log.remember(key("old"), Duration::from_secs(1), earlier);
        log.remember(
            key("new"),
            Duration::from_secs(1),
            earlier + Duration::from_secs(1),
        );

        assert_eq!(
            log.admit(&keys(&["new", "old", "unread"]), false),
            HashSet::from([key("unread")])
        );
        assert_eq!(
            log.admit(&keys(&["new", "old"]), false),
            HashSet::from([key("old")])
        );
    }

    #[test]
    fn a_forgotten_branch_counts_as_never_read() {
        let mut log = MergeReadLog::new(Duration::ZERO);
        costing(&mut log, &["a", "b"], Duration::from_secs(1));
        log.forget(&key("b"));

        assert_eq!(
            log.admit(&keys(&["a", "b"]), false),
            HashSet::from([key("b")])
        );
    }
}
