//! The logs of failed checks, read when a Send asks for them. See
//! Docs/design/services/send-feedback.md.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::github::job_log::failed_log;
use super::installed_tools::ToolSource;
use super::pull_request_checks::PullRequestCheck;
use super::readings::ServiceReadFailure;
use super::tool_runner::ask_each;

const READ_WIDTH: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CheckLog {
    /// Its end, as plain lines.
    Read {
        text: String,
        /// How many lines of the whole log were left out, or not kept whole.
        cut_lines: usize,
    },
    /// Another CI's, which the host's tool has no log of.
    NotItsHosts,
    Failed(ServiceReadFailure),
}

/// Each of `checks`' logs, in their order, of the pull request at `page`.
pub(crate) async fn read_check_logs(
    worktree: &Path,
    page: &str,
    checks: Vec<PullRequestCheck>,
    tools: ToolSource,
) -> Vec<CheckLog> {
    let gh = match tools.tools().await {
        Ok(tools) => tools.gh().ok_or(ServiceReadFailure::NotRun),
        Err(failure) => Err(failure),
    };
    let gh = match gh {
        Ok(gh) => gh,
        Err(failure) => return vec![CheckLog::Failed(failure); checks.len()],
    };
    let reads = ask_each(
        checks.into_iter().enumerate(),
        READ_WIDTH,
        |(place, check)| {
            let (gh, worktree, page) = (gh.clone(), worktree.to_path_buf(), page.to_owned());
            async move { (place, failed_log(&gh, &worktree, &page, &check).await) }
        },
    );
    let mut logs = reads.await;
    logs.sort_by_key(|(place, _)| *place);
    logs.into_iter().map(|(_, log)| log).collect()
}

#[cfg(test)]
mod tests;
