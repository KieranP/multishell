//! The logs of failed checks, read when a Send asks for them. See
//! docs/design/services/send-feedback.md.

use std::path::Path;

use super::github::job_log::{Job, failed_log, stood_in_log};
use super::installed_tools::ToolSource;
use super::pull_request_address::PullRequestAddress;
use super::pull_request_checks::PullRequestCheck;
use super::readings::ServiceReadFailure;
use super::tool_runner::ask_each;

const READ_WIDTH: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckLog {
    /// Its end, as plain lines.
    Read {
        text: String,
        /// How many lines of the whole log were left out, or not kept whole.
        cut_lines: usize,
    },
    /// Another CI's, which `gh` has no log of.
    NotItsHosts,
    Failed(ServiceReadFailure),
}

/// Each of `checks`' logs, in their order, of the pull request at `pull_request_url`.
pub(super) async fn read_check_logs(
    runs_in: &Path,
    pull_request_url: &str,
    checks: Vec<PullRequestCheck>,
    tools: ToolSource,
) -> Vec<CheckLog> {
    let gh = match tools.gh().await {
        Ok(gh) => gh,
        Err(failure) => return vec![CheckLog::Failed(failure); checks.len()],
    };
    if let Some(stand_in) = gh.stand_in() {
        let log_of = |it| stood_in_log(stand_in.log_of(pull_request_url, it));
        return checks.iter().map(log_of).collect();
    }
    let address = PullRequestAddress::parse(pull_request_url).ok();
    let jobs = checks.iter().map(|it| Job::of(it, address.as_ref()?));
    let reads = ask_each(jobs.enumerate(), READ_WIDTH, |(place, job)| {
        let (gh, runs_in) = (gh.clone(), runs_in.to_path_buf());
        async move {
            let log = match job {
                Some(job) => failed_log(&gh, &runs_in, &job).await,
                None => CheckLog::NotItsHosts,
            };
            (place, log)
        }
    });
    let mut logs = reads.await;
    logs.sort_by_key(|(place, _)| *place);
    logs.into_iter().map(|(_, log)| log).collect()
}

#[cfg(test)]
mod tests;
