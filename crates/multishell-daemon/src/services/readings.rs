//! What the app hears of a project's services: each branch's pull request,
//! run and the reason its answer is old. See Docs/design/services/branch-matching.md.

use std::collections::HashMap;
use std::time::Duration;

use multishell_core::model::settings::ServiceIntegration;
use serde::{Deserialize, Serialize};

use super::ci_run::{CiRun, CiRunDetails};
use super::ci_run_history::CiRunHistory;
use super::pull_request::PullRequest;
use super::pull_request_checks::PullRequestChecks;
use super::pull_request_merge::WriteNumber;
use super::review_threads::ReviewThreads;
use crate::git::BranchUpstream;

/// Why a read gave no answer, worded by the app.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceReadFailure {
    LoggedOut,
    /// The repository is not on the service.
    NotHosted,
    /// The first line of what the tool said.
    Said(String),
    NotRun,
    TimedOut,
    /// It failed and said nothing.
    Exited(i32),
    UnreadableAnswer,
    /// The address of a pull request's page, which says no repository to ask.
    PageNamesNoRepository(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceStanding {
    /// On the service, or not yet known otherwise.
    Read,
    NotHosted,
    /// No checkout holds the service's configuration, so nothing is asked.
    NotConfigured,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceReading {
    pub integration: ServiceIntegration,
    pub has_answered: bool,
    pub standing: ServiceStanding,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceReadSource {
    PullRequests,
    CiRuns,
}

/// Why a branch's answer is old or missing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceReadProblem {
    pub source: ServiceReadSource,
    pub integration: ServiceIntegration,
    pub failure: ServiceReadFailure,
    /// Since the answer still shown, `None` where none ever came: an age, as
    /// the host's clock need not be the app's.
    pub answer_age: Option<Duration>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchServices {
    /// `None` for a branch nobody pushed.
    pub upstream: Option<BranchUpstream>,
    pub local_tip: Option<String>,
    pub pull_request: Option<PullRequest>,
    /// Merged before the branch's last commits, so no proof that it landed.
    pub is_pull_request_outgrown: bool,
    pub ci_run: Option<CiRun>,
    pub read_problem: Option<ServiceReadProblem>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectServices {
    /// Whether a pull request host's tool is on this host, turned on for the
    /// project or not.
    pub is_pull_request_host_installed: bool,
    /// Whether a CI service's tool is on this host and new enough to read runs,
    /// turned on for the project or not.
    pub can_read_ci_runs: bool,
    /// `None` where no pull request host is turned on and installed, or none
    /// has been asked yet.
    pub pull_requests: Option<ServiceReading>,
    pub ci_runs: Option<ServiceReading>,
    /// Whose repository each remote's pushes land in, by the remote's name:
    /// its owner today, where the host moved it.
    pub pushed_owners: HashMap<String, String>,
    /// The last merge or auto-merge called off that the list is sure to show,
    /// its read having begun after that write ended.
    pub writes_read_through: WriteNumber,
    /// By the local name of each branch a worktree has out.
    pub branches: HashMap<String, BranchServices>,
}

/// What the panel's pull request page read past the list, each part `None`
/// until asked.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestPageReading {
    pub checks: Option<PullRequestChecks>,
    /// Of the panel's own worktree alone, and an open pull request.
    pub threads: Option<ReviewThreads>,
}

/// What the panel's CI page read past the list.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CiPageReading {
    /// `None` until read, and where the branch has no runs to ask for.
    pub history: Option<CiRunHistory>,
    /// One for each run read, of the panel's own worktree alone.
    pub details: Vec<CiRunDetails>,
}

impl CiPageReading {
    pub fn details_of(&self, run: &str) -> Option<&CiRunDetails> {
        self.details.iter().find(|it| it.run == run)
    }
}
