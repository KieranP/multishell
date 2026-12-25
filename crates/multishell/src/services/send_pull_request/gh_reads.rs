//! This machine's `gh`, behind which a test puts a fake.

use gpui::AsyncApp;
use multishell_services::{
    CheckLog, MachineFolder, PullRequest, PullRequestCheck, PullRequestPageParts,
    PullRequestPageReading, ServiceReadFailure,
};

use crate::hosts::Hosts;

pub(super) async fn read_check_logs(
    worktree: MachineFolder,
    page: String,
    checks: Vec<PullRequestCheck>,
    cx: &mut AsyncApp,
) -> Vec<CheckLog> {
    match cx.update(|cx| Hosts::services(cx)) {
        Some(services) => services.read_check_logs(worktree, page, checks).await,
        None => vec![CheckLog::Failed(ServiceReadFailure::NotRun); checks.len()],
    }
}

pub(super) async fn read_pull_request_page(
    worktree: MachineFolder,
    pull_request: PullRequest,
    parts: PullRequestPageParts,
    cx: &mut AsyncApp,
) -> Result<PullRequestPageReading, ServiceReadFailure> {
    let services = cx.update(|cx| Hosts::services(cx));
    let services = services.ok_or(ServiceReadFailure::NotRun)?;
    let reading = services.read_pull_request_page(worktree, pull_request, parts);
    reading.await
}
