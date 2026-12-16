//! What a pull request's page lists, read once wherever the panel is, for a Send
//! off the page. See Docs/design/services/send-feedback.md.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::github::{checks, review_threads};
use super::installed_tools::ToolSource;
use super::pull_request::PullRequest;
use super::pull_request_checks::{PullRequestCheck, PullRequestChecks};
use super::readings::{PullRequestPageReading, ServiceReadFailure};
use super::review_threads::ReviewThreads;
use super::tool_runner::InstalledTool;

/// Which of a pull request page's lists are meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestPageParts {
    pub checks: bool,
    pub threads: bool,
}

/// The checks come with the head they ran on, which a push since
/// `pull_request` was listed has moved.
pub(crate) async fn read_pull_request_page(
    worktree: &Path,
    pull_request: &PullRequest,
    parts: PullRequestPageParts,
    tools: ToolSource,
) -> PullRequestPageReading {
    let gh = match tools.tools().await {
        Ok(tools) => tools.gh().ok_or(ServiceReadFailure::NotRun),
        Err(failure) => Err(failure),
    };
    let gh = gh.as_ref();
    let checks = async {
        if !parts.checks {
            return None;
        }
        let read = match gh {
            Ok(gh) => checks_and_head(gh, worktree, pull_request).await,
            Err(failure) => Err(failure.clone()),
        };
        Some(checks_reading(pull_request, read))
    };
    let threads = async {
        if !parts.threads {
            return None;
        }
        let read = match gh {
            Ok(gh) => review_threads::unresolved_threads(gh, worktree, pull_request).await,
            Err(failure) => Err(failure.clone()),
        };
        let (threads, failure) = answer_or_failure(read);
        Some(ReviewThreads {
            pull_request: pull_request.number,
            threads,
            failure,
        })
    };
    let (checks, threads) = tokio::join!(checks, threads);
    PullRequestPageReading { checks, threads }
}

async fn checks_and_head(
    gh: &InstalledTool,
    worktree: &Path,
    pull_request: &PullRequest,
) -> Result<(Vec<PullRequestCheck>, String), ServiceReadFailure> {
    tokio::try_join!(
        checks::checks(gh, worktree, pull_request),
        checks::head_commit(gh, worktree, pull_request),
    )
}

fn checks_reading(
    pull_request: &PullRequest,
    read: Result<(Vec<PullRequestCheck>, String), ServiceReadFailure>,
) -> PullRequestChecks {
    let (answer, failure) = answer_or_failure(read);
    let (checks, head_commit) = answer.unzip();
    PullRequestChecks {
        pull_request: pull_request.number,
        head_commit: head_commit.unwrap_or_else(|| pull_request.head_commit.clone()),
        checks,
        failure,
    }
}

fn answer_or_failure<T>(
    read: Result<T, ServiceReadFailure>,
) -> (Option<T>, Option<ServiceReadFailure>) {
    match read {
        Ok(answer) => (Some(answer), None),
        Err(failure) => (None, Some(failure)),
    }
}

#[cfg(test)]
mod tests;
