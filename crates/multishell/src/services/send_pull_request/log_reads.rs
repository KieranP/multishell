//! The host's `gh` as its daemon runs it, behind which a test puts a fake.

use gpui::AsyncApp;
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::{CheckLog, Client, ClientError, PullRequestCheck};

pub(super) async fn read_check_logs(
    client: Option<Client>,
    worktree: WorktreeId,
    page: String,
    checks: Vec<PullRequestCheck>,
    _: &mut AsyncApp,
) -> Result<Vec<CheckLog>, ClientError> {
    let client = client.ok_or(ClientError::Disconnected)?;
    client.read_check_logs(worktree, page, checks).await
}
