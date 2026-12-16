//! Each project's pull requests and CI runs, read through the host's own `gh`
//! and `circleci` and matched to its branches. See Docs/design/services/reads.md.

mod branch_matching;
mod check_logs;
mod ci_failure_report;
mod ci_run;
mod ci_run_history;
mod ci_run_reads;
pub(crate) mod circleci;
pub(crate) mod github;
mod installed_tools;
mod merged_heads;
mod own_upstreams;
mod project_read;
mod pull_request;
mod pull_request_checks;
mod pull_request_merge;
mod pull_request_page_read;
mod pull_request_reads;
mod pull_request_writes;
mod readings;
mod remote_repository;
mod review_threads;
mod stand_in;
mod tool_runner;
mod watch;
mod web_page;

use std::time::{Duration, SystemTime};

use tokio::task::spawn_blocking;

use crate::git::GitRemote;

pub use check_logs::CheckLog;
pub(crate) use check_logs::read_check_logs;
pub use ci_failure_report::{CiFailureExcerpt, CiFailureReport};
pub use ci_run::{CiJob, CiRun, CiRunDetails, CiRunStatus, CiWorkflow};
pub use ci_run_history::CiRunHistory;
pub(crate) use installed_tools::ToolSource;
pub use pull_request::{PullRequest, PullRequestBlocker, PullRequestReview, PullRequestState};
pub use pull_request_checks::{MergeBlocker, PullRequestCheck, PullRequestChecks, merge_blockers};
pub use pull_request_merge::{
    MergeMessage, MergeMethod, MergeOptions, PullRequestMerge, PullRequestWrite,
    PullRequestWriteEnd, WriteNumber,
};
pub use pull_request_page_read::PullRequestPageParts;
pub(crate) use pull_request_page_read::read_pull_request_page;
pub(crate) use pull_request_writes::{
    PullRequestWrites, read_merge_options, write_to_pull_request,
};
pub use readings::{
    BranchServices, CiPageReading, ProjectServices, PullRequestPageReading, ServiceReadFailure,
    ServiceReadProblem, ServiceReadSource, ServiceReading, ServiceStanding,
};
pub use remote_repository::RemoteRepository;
pub use review_threads::{ReviewThread, ReviewThreads, ThreadComment};
pub(crate) use stand_in::STAND_IN_VERSION;
pub use stand_in::{ServiceStandIn, ServiceStandInUnreadable};
pub(crate) use tool_runner::{READ_TIMEOUT, ToolAnswer, first_line, run_tool};
pub(crate) use watch::{
    ScannedBranches, ServiceWatchHandle, ServiceWatchSetup, environment_finding_no_tool,
};
pub use web_page::ServiceWebPage;
pub(crate) use web_page::find_web_page;

/// How long a refusal stands with the remotes unchanged: an Enterprise host is
/// not ours until `gh auth login` names it, and a GitLab mirror never resolves.
const REFUSAL_RECHECK: Duration = Duration::from_secs(600);

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, ServiceReadFailure> {
    spawn_blocking(work)
        .await
        .map_err(|_| ServiceReadFailure::NotRun)
}

/// Both tools find the repository from its remotes, so one whose remotes name
/// none is on neither service, and is not worth a run to hear it.
fn has_hosted_remote(remotes: &[GitRemote]) -> bool {
    remotes.iter().any(|remote| {
        RemoteRepository::from_remote_url(&remote.url)
            .or_else(|| RemoteRepository::pushed_by(remote))
            .is_some()
    })
}

fn refusal_stands(since: Option<SystemTime>, now: SystemTime) -> bool {
    since.is_some_and(|since| has_not_passed(REFUSAL_RECHECK, since, now))
}

/// A clock set back reads as passed, or a wait could last until it caught up.
fn has_not_passed(wait: Duration, since: SystemTime, now: SystemTime) -> bool {
    now.duration_since(since).is_ok_and(|gone| gone < wait)
}
