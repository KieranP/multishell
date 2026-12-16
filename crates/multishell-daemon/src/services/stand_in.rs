//! Pull requests and CI runs `debug services stand-in` hands the app, answered in
//! place of `gh` and `circleci`. See Docs/design/services/debug-stand-in.md.

mod circleci_output;
mod json;

use serde::{Deserialize, Serialize};

use super::ci_run::{CiRun, CiWorkflow};
use super::pull_request::PullRequest;
use super::pull_request_checks::PullRequestCheck;
use super::review_threads::ReviewThread;

/// What the Integrations page names as either tool's version.
pub(crate) const STAND_IN_VERSION: &str = "stand-in";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceStandIn {
    /// Newest first, as `gh` lists them, undated ones last, ties in the order given.
    pull_requests: Vec<StandInPullRequest>,
    /// In the same order.
    runs: Vec<StandInRun>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct StandInPullRequest {
    pull_request: PullRequest,
    checks: Vec<StandInCheck>,
    threads: Vec<ReviewThread>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct StandInCheck {
    check: PullRequestCheck,
    log: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct StandInRun {
    run: CiRun,
    workflows: Vec<CiWorkflow>,
    failures: Vec<StandInFailure>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct StandInFailure {
    workflow: Option<String>,
    job: Option<String>,
    text: String,
}

/// A stand-in's JSON this build cannot read: where it stopped and why.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ServiceStandInUnreadable(String);

impl ServiceStandIn {
    pub fn parse(json: &str) -> Result<ServiceStandIn, ServiceStandInUnreadable> {
        json::stand_in_of(json)
    }

    pub(super) fn pull_requests(&self) -> Vec<PullRequest> {
        let listed = self.pull_requests.iter();
        listed.map(|it| it.pull_request.clone()).collect()
    }

    pub(super) fn checks_of(&self, pull_request: &PullRequest) -> Vec<PullRequestCheck> {
        self.record_of(pull_request).map_or(Vec::new(), |it| {
            it.checks.iter().map(|it| it.check.clone()).collect()
        })
    }

    /// Of `check` on the pull request at `page`.
    pub(super) fn log_of(&self, page: &str, check: &PullRequestCheck) -> Option<&str> {
        let records = self.pull_requests.iter();
        let mut checks = records
            .filter(|it| it.pull_request.url == page)
            .flat_map(|it| &it.checks);
        checks.find(|it| it.check == *check)?.log.as_deref()
    }

    pub(super) fn threads_of(&self, pull_request: &PullRequest) -> Vec<ReviewThread> {
        self.record_of(pull_request)
            .map_or(Vec::new(), |it| it.threads.clone())
    }

    fn record_of(&self, pull_request: &PullRequest) -> Option<&StandInPullRequest> {
        let mut records = self.pull_requests.iter();
        records.find(|it| are_one(&it.pull_request, pull_request))
    }
}

/// Numbers are a base repository's, which a stand-in does not name, so the head's
/// repository and the base branch tell two of one number apart.
fn are_one(a: &PullRequest, b: &PullRequest) -> bool {
    a.number == b.number
        && a.base_branch == b.base_branch
        && a.head_repository.is_same_as(&b.head_repository)
}

#[cfg(test)]
mod tests;
