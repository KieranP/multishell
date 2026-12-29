//! What the app hears of a project's services: each branch's pull request,
//! run and the reason its answer is old. See docs/design/services/branch-matching.md.

use std::collections::HashMap;
use std::time::SystemTime;

use multishell_core::model::settings::ServiceIntegration;
use multishell_daemon::CircleCiSlugFailure;
use multishell_git::BranchUpstream;

use super::ci_run::{CiRun, CiRunDetails};
use super::ci_run_history::CiRunHistory;
use super::pull_request::PullRequest;
use super::pull_request_checks::PullRequestChecks;
use super::pull_request_merge::WriteNumber;
use super::review_threads::ReviewThreads;

/// Why a read gave no answer, worded by the app.
#[derive(Clone, Debug, PartialEq, Eq)]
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
    /// As `Exited`, by the signal's number.
    EndedBySignal(i32),
    UnreadableAnswer,
    /// The address of a pull request's page, which says no repository to ask.
    PageNamesNoRepository(String),
}

impl From<CircleCiSlugFailure> for ServiceReadFailure {
    fn from(failure: CircleCiSlugFailure) -> ServiceReadFailure {
        match failure {
            CircleCiSlugFailure::Said(said) => ServiceReadFailure::Said(said),
            CircleCiSlugFailure::NotRun => ServiceReadFailure::NotRun,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceStanding {
    /// On the service, or not yet known otherwise.
    Read,
    NotHosted,
    /// No checkout holds the service's configuration, so nothing is asked.
    NotConfigured,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServiceState {
    pub has_answered: bool,
    pub standing: ServiceStanding,
}

/// What a service last answered, kept through a failed read after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastRead<Answer> {
    /// `None` until one answers.
    pub answer: Option<Answer>,
    /// Why the last read failed; `None` where it did not.
    pub failure: Option<ServiceReadFailure>,
}

impl<Answer> LastRead<Answer> {
    pub(crate) fn take(&mut self, read: Result<Answer, ServiceReadFailure>) {
        match read {
            Ok(answer) => *self = Ok(answer).into(),
            Err(failure) => self.failure = Some(failure),
        }
    }

    pub(crate) fn has_current_answer(&self) -> bool {
        self.answer.is_some() && self.failure.is_none()
    }
}

/// Never read, which needs no default of the answer's own.
impl<Answer> Default for LastRead<Answer> {
    fn default() -> LastRead<Answer> {
        LastRead {
            answer: None,
            failure: None,
        }
    }
}

impl<Answer> From<Result<Answer, ServiceReadFailure>> for LastRead<Answer> {
    fn from(first_read: Result<Answer, ServiceReadFailure>) -> LastRead<Answer> {
        LastRead {
            failure: first_read.as_ref().err().cloned(),
            answer: first_read.ok(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceReadSource {
    PullRequests,
    CiRuns,
}

impl ServiceReadSource {
    pub fn integration(self) -> ServiceIntegration {
        match self {
            ServiceReadSource::PullRequests => ServiceIntegration::GitHub,
            ServiceReadSource::CiRuns => ServiceIntegration::CircleCi,
        }
    }
}

/// Why a branch's answer is old or missing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceReadProblem {
    pub source: ServiceReadSource,
    pub failure: ServiceReadFailure,
    /// When the answer still shown came, `None` where none ever did.
    pub answered_at: Option<SystemTime>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BranchServices {
    /// `None` for a branch nobody pushed.
    pub upstream: Option<BranchUpstream>,
    pub local_tip: Option<String>,
    pub pull_request: Option<PullRequest>,
    /// Merged before the branch's last commits, so no proof that it landed.
    pub is_pull_request_outgrown: bool,
    pub ci_run: Option<CiRun>,
    /// The pull requests' where both reads failed.
    pub read_problem: Option<ServiceReadProblem>,
    /// The runs' own, whether or not the pull requests failed too.
    pub ci_run_problem: Option<ServiceReadProblem>,
}

/// What this machine's tools can do for any project, whatever it has turned on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ToolAbilities {
    pub is_pull_request_host_installed: bool,
    /// Whether a CI service's tool is installed and new enough to read runs.
    pub can_read_ci_runs: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectServices {
    /// `None` where no pull request host is turned on and installed, or none
    /// has been asked yet.
    pub pull_request_host: Option<ServiceState>,
    pub ci_service: Option<ServiceState>,
    /// Whose repository each remote's pushes land in, by the remote's name:
    /// its owner today, where GitHub moved it.
    pub pushed_owners: HashMap<String, String>,
    /// The last merge or auto-merge called off that the list is sure to show,
    /// its read having begun after that write ended.
    pub writes_read_through: WriteNumber,
    /// By the local name of each branch a worktree has out.
    pub branches: HashMap<String, BranchServices>,
}

/// What the panel's pull request page read past the list, each part `None`
/// until asked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PullRequestPageReading {
    pub checks: Option<PullRequestChecks>,
    /// Of the panel's own worktree alone, and an open pull request.
    pub threads: Option<ReviewThreads>,
}

/// What the panel's CI page read past the list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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
