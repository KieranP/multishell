//! The answers about the tools on a host's login shell PATH, and an editor's
//! run, off the connection's read loop: the shell takes its time.

use std::sync::Arc;

use crate::daemon::Daemon;
use crate::editor_detection::editors_on_path;
use crate::editor_launch::run_editor;
use crate::login_environment::LoginEnvironment;
use crate::protocol::{ReplyBody, RequestBody, RequestFailure};
use crate::service_tools::{service_tools, stood_in_for};
use crate::services::{
    ServiceStandIn, find_web_page, read_check_logs, read_merge_options, read_pull_request_page,
    write_to_pull_request,
};
use crate::shell_detection::{host_shells, listed_shells};
use crate::worktree_requests::{Answering, git};

/// A look along the PATH, on a blocking thread: a directory on a mount that has
/// gone would otherwise hold its runtime thread, and every request served there.
pub(crate) async fn looked_up(
    look: impl FnOnce() -> ReplyBody + Send + 'static,
) -> Result<ReplyBody, RequestFailure> {
    // Only a runtime shutting down cancels a blocking task; nothing here panics.
    tokio::task::spawn_blocking(look)
        .await
        .map_err(|_| RequestFailure::ShuttingDown)
}

/// `None` for any other request. `stand_in` is the connection's, past which no
/// request starts `gh` or `circleci`.
pub(crate) fn answer_later(
    body: &RequestBody,
    daemon: &Daemon,
    stand_in: Option<&Arc<ServiceStandIn>>,
) -> Option<Answering> {
    let stand_in = stand_in.cloned();
    match body {
        RequestBody::FindEditors => Some(Box::pin(async {
            let login = LoginEnvironment::of_this_host().await;
            looked_up(move || ReplyBody::Editors(editors_on_path(&login))).await
        })),
        RequestBody::RunEditor(run) => {
            let run = run.clone();
            Some(Box::pin(async move {
                let login = LoginEnvironment::of_this_host().await;
                Ok(ReplyBody::EditorRan(run_editor(&run, &login).await))
            }))
        }
        RequestBody::FindShells => Some(Box::pin(async {
            let login = LoginEnvironment::of_this_host().await;
            looked_up(move || ReplyBody::Shells(host_shells(&login, &listed_shells()))).await
        })),
        RequestBody::AskLoginShellAgain => {
            let daemon = daemon.clone();
            Some(Box::pin(async move {
                daemon.ask_login_shell_again().await;
                Ok(ReplyBody::Done)
            }))
        }
        RequestBody::ReadServiceTools if stand_in.is_some() => Some(Box::pin(async {
            Ok(ReplyBody::ServiceTools(stood_in_for()))
        })),
        RequestBody::ReadServiceTools => Some(Box::pin(async {
            let environment = LoginEnvironment::of_this_host().await;
            let has_git = git().await.is_ok();
            Ok(ReplyBody::ServiceTools(
                service_tools(&environment, has_git).await,
            ))
        })),
        RequestBody::FindWebPage { folder, page } => {
            let (folder, page) = (folder.clone(), page.clone());
            let daemon = daemon.clone();
            Some(Box::pin(async move {
                let tools = daemon.service_tools(stand_in).await;
                Ok(ReplyBody::WebPage(
                    find_web_page(&page, &folder, tools).await,
                ))
            }))
        }
        RequestBody::ReadMergeOptions {
            project,
            page,
            number,
        } => {
            let (project, page, number) = (project.clone(), page.clone(), *number);
            let daemon = daemon.clone();
            Some(Box::pin(async move {
                let tools = daemon.service_tools(stand_in).await;
                Ok(ReplyBody::MergeOptions(
                    read_merge_options(&project, &page, number, tools).await,
                ))
            }))
        }
        RequestBody::ReadPullRequestPage {
            worktree,
            pull_request,
            parts,
        } => {
            let (worktree, pull_request, parts) = (worktree.clone(), pull_request.clone(), *parts);
            let daemon = daemon.clone();
            Some(Box::pin(async move {
                let tools = daemon.service_tools(stand_in).await;
                let reading = read_pull_request_page(&worktree, &pull_request, parts, tools).await;
                Ok(ReplyBody::PullRequestPage(Box::new(reading)))
            }))
        }
        RequestBody::ReadCheckLogs {
            worktree,
            page,
            checks,
        } => {
            let (worktree, page, checks) = (worktree.clone(), page.clone(), checks.clone());
            let daemon = daemon.clone();
            Some(Box::pin(async move {
                let tools = daemon.service_tools(stand_in).await;
                Ok(ReplyBody::CheckLogs(
                    read_check_logs(&worktree, &page, checks, tools).await,
                ))
            }))
        }
        RequestBody::WriteToPullRequest {
            project,
            page,
            write,
        } => {
            let (project, page, write) = (project.clone(), page.clone(), write.clone());
            let daemon = daemon.clone();
            Some(Box::pin(async move {
                let tools = daemon.service_tools(stand_in).await;
                let writes = &daemon.pull_request_writes;
                Ok(ReplyBody::PullRequestWriteEnded(
                    write_to_pull_request(writes, &project, &page, &write, tools).await,
                ))
            }))
        }
        _ => None,
    }
}
