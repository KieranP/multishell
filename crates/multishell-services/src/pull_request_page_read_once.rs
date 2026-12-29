//! What a pull request's page lists, read once wherever the panel is, for a Send
//! off the page. See docs/design/services/send-feedback.md.

use std::path::Path;

use super::github::{checks, review_threads};
use super::installed_tools::ToolSource;
use super::pull_request::PullRequest;
use super::pull_request_checks::{PullRequestCheck, PullRequestChecks};
use super::readings::{PullRequestPageReading, ServiceReadFailure};
use super::review_threads::ReviewThreads;
use super::tool_runner::InstalledTool;

/// A list a push has outdated costs one read, and a push during the next another.
const CHECKS_READ_AT_MOST: usize = 3;

/// Which of a pull request page's lists are meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PullRequestPageParts {
    pub checks: bool,
    pub threads: bool,
}

/// The checks come with the head they ran on, which a push since
/// `pull_request` was listed has moved.
pub(super) async fn read_pull_request_page(
    runs_in: &Path,
    pull_request: &PullRequest,
    parts: PullRequestPageParts,
    tools: ToolSource,
) -> PullRequestPageReading {
    let gh = tools.gh().await;
    let gh = gh.as_ref();
    let checks = async {
        if !parts.checks {
            return None;
        }
        let read = match gh {
            Ok(gh) => checks_and_head(gh, runs_in, pull_request).await,
            Err(failure) => Err(failure.clone()),
        };
        Some(checks_reading(pull_request, read))
    };
    let threads = async {
        if !parts.threads {
            return None;
        }
        let read = match gh {
            Ok(gh) => review_threads::unresolved_threads(gh, runs_in, pull_request).await,
            Err(failure) => Err(failure.clone()),
        };
        Some(ReviewThreads {
            pull_request: pull_request.number,
            threads: read.into(),
        })
    };
    let (checks, threads) = tokio::join!(checks, threads);
    PullRequestPageReading { checks, threads }
}

/// Read again until the head is the one before the read began, or the checks could be of a commit
/// a push has replaced.
async fn checks_and_head(
    gh: &InstalledTool,
    runs_in: &Path,
    pull_request: &PullRequest,
) -> Result<(Vec<PullRequestCheck>, String), ServiceReadFailure> {
    let mut head_before = pull_request.head_commit.clone();
    for _ in 0..CHECKS_READ_AT_MOST {
        let (checks, head) = checks::checks_then_head(gh, runs_in, pull_request).await?;
        if head == head_before {
            return Ok((checks, head));
        }
        head_before = head;
    }
    Err(ServiceReadFailure::TimedOut)
}

fn checks_reading(
    pull_request: &PullRequest,
    read: Result<(Vec<PullRequestCheck>, String), ServiceReadFailure>,
) -> PullRequestChecks {
    let (checks, head_commit) = match read {
        Ok((checks, head)) => (Ok(checks), head),
        Err(failure) => (Err(failure), pull_request.head_commit.clone()),
    };
    PullRequestChecks {
        pull_request: pull_request.number,
        head_commit,
        checks: checks.into(),
    }
}

#[cfg(test)]
mod tests;
