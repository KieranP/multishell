//! The host's `gh` as its daemon runs it, behind which a test puts a fake.

use gpui::AsyncApp;
use multishell_core::model::project::ProjectId;
use multishell_daemon::{
    Client, ClientError, MergeOptions, PullRequestWrite, PullRequestWriteEnd, ServiceReadFailure,
};

pub(super) async fn read_options(
    client: Option<Client>,
    project: ProjectId,
    page: String,
    number: u64,
    _: &mut AsyncApp,
) -> Result<MergeOptions, ServiceReadFailure> {
    let Some(client) = client else {
        return Err(ServiceReadFailure::Said(
            ClientError::Disconnected.to_string(),
        ));
    };
    match client.read_merge_options(project, page, number).await {
        Ok(answer) => answer,
        Err(error) => Err(ServiceReadFailure::Said(error.to_string())),
    }
}

pub(super) async fn send_write(
    client: Option<Client>,
    project: ProjectId,
    page: String,
    write: PullRequestWrite,
    _: &mut AsyncApp,
) -> Result<PullRequestWriteEnd, ClientError> {
    let Some(client) = client else {
        // Nothing was sent, which a lost answer would not say.
        let reason = ClientError::Disconnected.to_string();
        return Ok(PullRequestWriteEnd::Refused(ServiceReadFailure::Said(
            reason,
        )));
    };
    client.write_to_pull_request(project, page, write).await
}
