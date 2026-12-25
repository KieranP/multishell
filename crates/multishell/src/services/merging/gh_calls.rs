//! This machine's `gh`, behind which a test puts a fake.

use gpui::AsyncApp;
use multishell_services::{
    MachineFolder, MergeOptions, PullRequestWrite, PullRequestWriteEnd, ServiceReadFailure,
};

use crate::hosts::Hosts;

pub(super) async fn read_options(
    project: MachineFolder,
    page: String,
    cx: &mut AsyncApp,
) -> Result<MergeOptions, ServiceReadFailure> {
    match cx.update(|cx| Hosts::services(cx)) {
        Some(services) => services.read_merge_options(project, page).await,
        None => Err(ServiceReadFailure::NotRun),
    }
}

pub(super) async fn send_write(
    project: MachineFolder,
    page: String,
    write: PullRequestWrite,
    cx: &mut AsyncApp,
) -> PullRequestWriteEnd {
    match cx.update(|cx| Hosts::services(cx)) {
        Some(services) => services.write_to_pull_request(project, page, write).await,
        // Nothing was sent, which a lost answer would not say.
        None => PullRequestWriteEnd::NotSent(ServiceReadFailure::NotRun),
    }
}
