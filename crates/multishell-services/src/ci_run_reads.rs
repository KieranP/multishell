//! A project's CI runs: the recent ones in one call, and alone each shown
//! pushed branch they left out.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, SystemTime};

use multishell_git::{BranchUpstream, GitRemote};

use super::ci_run::{CiRun, CiRunStatus};
use super::circleci;
use super::readings::ServiceReadFailure;
use super::repository_address::CircleCiAddress;
use super::tool_runner::{BRANCH_LOOKUP_WIDTH, InstalledTool, ask_each};
use super::{has_hosted_remote, has_not_passed, refusal_stands};

/// A tip CircleCI never runs, a `[skip ci]` commit say, stands after this on
/// the run before it.
const TIP_RUN_WAIT: Duration = Duration::from_secs(600);

/// What the provider last answered: the newest run of each branch, by its name
/// on the remote, each kept through a failed read after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CiRunReading {
    /// Without the provider's file nothing is asked and no row shows a run.
    pub(super) is_configured: bool,
    pub(super) remotes: Vec<GitRemote>,
    pub(super) runs_by_branch: HashMap<String, CiRun>,
    lookups: HashMap<String, RunLookup>,
    pub(super) answered_at: Option<SystemTime>,
    /// When each followed branch's own answer came.
    pub(super) branches_answered_at: HashMap<String, SystemTime>,
    pub(super) failure: Option<ServiceReadFailure>,
    /// Branches asked alone that did not answer, said on their rows alone.
    pub(super) branch_failures: HashMap<String, ServiceReadFailure>,
    not_hosted_since: Option<SystemTime>,
}

impl CiRunReading {
    fn configured(is_configured: bool) -> CiRunReading {
        CiRunReading {
            is_configured,
            remotes: Vec::new(),
            runs_by_branch: HashMap::new(),
            lookups: HashMap::new(),
            answered_at: None,
            branches_answered_at: HashMap::new(),
            failure: None,
            branch_failures: HashMap::new(),
            not_hosted_since: None,
        }
    }

    #[cfg(test)]
    pub(super) fn showing(run: CiRun, remotes: Vec<GitRemote>) -> CiRunReading {
        CiRunReading {
            remotes,
            runs_by_branch: HashMap::from([(run.branch.clone(), run)]),
            ..CiRunReading::configured(true)
        }
    }

    fn fail(&mut self, failure: ServiceReadFailure) {
        if failure == ServiceReadFailure::NotHosted {
            self.not_hosted_since = Some(SystemTime::now());
            self.runs_by_branch.clear();
            self.lookups.clear();
            self.branch_failures.clear();
        }
        self.failure = Some(failure);
    }
}

/// A branch the recent runs left out, asked about alone.
#[derive(Clone, Debug, PartialEq, Eq)]
struct RunLookup {
    upstream_tip: String,
    /// `None` where the branch has never run.
    run: Option<CiRun>,
    /// Kept through the asks after the first at this tip.
    tip_asked_since: SystemTime,
}

impl RunLookup {
    /// Asked again once the branch is pushed to, until its run ends, on hold
    /// included, and until the tip's own run appears.
    fn still_answers(&self, tip: &str, now: SystemTime) -> bool {
        let is_settled = self
            .run
            .as_ref()
            .is_none_or(|run| run.is_finished && run.status != CiRunStatus::Unknown);
        tip == self.upstream_tip
            && is_settled
            && (self.run.as_ref().is_some_and(|run| run.ran(tip))
                || !has_not_passed(TIP_RUN_WAIT, self.tip_asked_since, now))
    }
}

/// A project's branches as a read of its runs needs them.
pub(super) struct FollowedBranches<'a> {
    pub(super) upstreams: &'a [BranchUpstream],
    /// Those whose row is in view: only these are asked alone.
    pub(super) shown: &'a [BranchUpstream],
}

pub(super) async fn read_ci_runs(
    circleci: &InstalledTool,
    repository: &CircleCiAddress,
    is_configured: bool,
    branches: FollowedBranches<'_>,
    remotes: Option<Vec<GitRemote>>,
    previous: Option<CiRunReading>,
) -> CiRunReading {
    if !is_configured {
        return CiRunReading::configured(false);
    }
    let mut reading = previous.unwrap_or_else(|| CiRunReading::configured(true));
    reading.is_configured = true;
    if reading.failure == Some(ServiceReadFailure::NotHosted)
        && remotes.as_ref().is_none_or(|it| *it == reading.remotes)
        && refusal_stands(reading.not_hosted_since, SystemTime::now())
    {
        return reading;
    }
    // A failed git read keeps the remotes before it, and says nothing of the service.
    if let Some(remotes) = remotes {
        reading.remotes = remotes;
        if !has_hosted_remote(&reading.remotes) {
            reading.fail(ServiceReadFailure::NotHosted);
            return reading;
        }
    }
    match circleci::recent_runs(circleci, repository).await {
        Ok(recent) => take_recent_runs(&mut reading, recent, circleci, repository, branches).await,
        Err(failure) => reading.fail(failure),
    }
    reading
}

async fn take_recent_runs(
    reading: &mut CiRunReading,
    recent: Vec<CiRun>,
    circleci: &InstalledTool,
    repository: &CircleCiAddress,
    branches: FollowedBranches<'_>,
) {
    let mut runs_by_branch: HashMap<String, CiRun> = HashMap::new();
    for run in recent {
        // Newest first, so the first of each branch is its latest.
        runs_by_branch.entry(run.branch.clone()).or_insert(run);
    }
    let listed: HashSet<String> = runs_by_branch.keys().cloned().collect();
    let left_out: HashMap<&str, &str> = branches
        .shown
        .iter()
        .filter(|it| !listed.contains(&it.branch))
        .filter_map(|it| Some((it.branch.as_str(), it.tip.as_deref()?)))
        .collect();
    let LookedUp {
        lookups,
        failures,
        answered,
    } = look_up(&left_out, circleci, repository, &reading.lookups).await;
    for branch in left_out.keys() {
        let run = match lookups.get(*branch) {
            Some(lookup) => lookup.run.clone(),
            None => reading.runs_by_branch.get(*branch).cloned(),
        };
        if let Some(run) = run {
            runs_by_branch.insert((*branch).to_owned(), run);
        }
    }
    // A branch hidden this round keeps its answer, or its return would ask again.
    // One the remote deleted is never asked again, so its run would stand for good.
    let still_pushed: HashSet<&str> = branches
        .upstreams
        .iter()
        .filter(|it| it.tip.is_some())
        .map(|it| it.branch.as_str())
        .collect();
    reading
        .lookups
        .retain(|branch, _| still_pushed.contains(branch.as_str()) && !listed.contains(branch));
    reading.lookups.extend(lookups);
    for (branch, lookup) in &reading.lookups {
        if let (Some(run), false) = (&lookup.run, runs_by_branch.contains_key(branch)) {
            runs_by_branch.insert(branch.clone(), run.clone());
        }
    }
    reading.runs_by_branch = runs_by_branch;
    reading.failure = None;
    reading.branch_failures = failures;
    reading.not_hosted_since = None;
    let now = SystemTime::now();
    reading.answered_at = Some(now);
    let followed: HashSet<&str> = branches
        .upstreams
        .iter()
        .map(|it| it.branch.as_str())
        .collect();
    reading
        .branches_answered_at
        .retain(|branch, _| followed.contains(branch.as_str()));
    let answering = listed.union(&answered);
    reading.branches_answered_at.extend(
        answering
            .filter(|branch| followed.contains(branch.as_str()))
            .map(|branch| (branch.clone(), now)),
    );
}

struct LookedUp {
    lookups: HashMap<String, RunLookup>,
    failures: HashMap<String, ServiceReadFailure>,
    answered: HashSet<String>,
}

/// A branch that fails to answer is left out, keeping the run it showed and
/// asked again next round.
async fn look_up(
    branches: &HashMap<&str, &str>,
    circleci: &InstalledTool,
    repository: &CircleCiAddress,
    previous: &HashMap<String, RunLookup>,
) -> LookedUp {
    let now = SystemTime::now();
    let mut looked_up = LookedUp {
        lookups: HashMap::new(),
        failures: HashMap::new(),
        answered: HashSet::new(),
    };
    let mut asking = Vec::new();
    for (branch, tip) in branches {
        match previous.get(*branch) {
            Some(kept) if kept.still_answers(tip, now) => {
                looked_up.lookups.insert((*branch).to_owned(), kept.clone());
            }
            _ => asking.push(((*branch).to_owned(), (*tip).to_owned())),
        }
    }
    let answers = ask_each(asking, BRANCH_LOOKUP_WIDTH, |(branch, tip)| {
        let (circleci, repository) = (circleci.clone(), repository.clone());
        async move {
            let answer = circleci::newest_run_on(&circleci, &repository, &branch).await;
            (branch, tip, answer)
        }
    })
    .await;
    for (branch, upstream_tip, answer) in answers {
        match answer {
            Ok(run) => {
                let asked_before = previous
                    .get(&branch)
                    .filter(|it| it.upstream_tip == upstream_tip);
                let lookup = RunLookup {
                    tip_asked_since: asked_before.map_or(now, |it| it.tip_asked_since),
                    upstream_tip,
                    run,
                };
                looked_up.answered.insert(branch.clone());
                looked_up.lookups.insert(branch, lookup);
            }
            Err(failure) => {
                looked_up.failures.insert(branch, failure);
            }
        }
    }
    looked_up
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIP: &str = "abc1234000000000000000000000000000000000";

    fn run(commit: &str, status: CiRunStatus, is_finished: bool) -> CiRun {
        CiRun {
            id: "a".to_owned(),
            branch: "feat".to_owned(),
            commit: commit.to_owned(),
            subject: None,
            status,
            is_finished,
            created_at: None,
            repository: None,
        }
    }

    fn still_answers(run: Option<CiRun>, tip: &str, waited: Duration) -> bool {
        let asked = SystemTime::now();
        RunLookup {
            upstream_tip: TIP.to_owned(),
            run,
            tip_asked_since: asked,
        }
        .still_answers(tip, asked + waited)
    }

    #[test]
    fn a_settled_run_of_the_tip_stands_until_the_branch_is_pushed_to() {
        let ran = Some(run("abc1234", CiRunStatus::Failed, true));
        assert!(still_answers(ran.clone(), TIP, Duration::ZERO));
        assert!(!still_answers(ran, "def5678", TIP_RUN_WAIT));
    }

    #[test]
    fn an_earlier_run_or_none_stands_once_the_tip_has_had_time_to_run() {
        for earlier in [Some(run("eee9999", CiRunStatus::Passed, true)), None] {
            assert!(!still_answers(
                earlier.clone(),
                TIP,
                Duration::from_secs(599)
            ));
            assert!(still_answers(earlier, TIP, TIP_RUN_WAIT));
        }
    }

    #[test]
    fn a_run_that_may_still_change_is_asked_again_every_round() {
        for (status, is_finished) in [
            (CiRunStatus::Running, false),
            (CiRunStatus::Failed, false),
            (CiRunStatus::OnHold, false),
            (CiRunStatus::Unknown, true),
        ] {
            let ran = Some(run("abc1234", status, is_finished));
            assert!(!still_answers(ran, TIP, TIP_RUN_WAIT), "{status:?}");
        }
    }
}
