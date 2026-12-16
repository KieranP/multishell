//! The answers about the tools on a host's login shell PATH, and an editor's
//! run, off the connection's read loop: the shell takes its time.

use crate::daemon::Daemon;
use crate::editor_detection::editors_on_path;
use crate::editor_launch::run_editor;
use crate::login_environment::LoginEnvironment;
use crate::protocol::{ReplyBody, RequestBody};
use crate::service_tools::service_tools;
use crate::services::{find_web_page, read_merge_options, write_to_pull_request};
use crate::shell_detection::{host_shells, listed_shells};
use crate::worktree_requests::{Answering, git};

/// `None` for any other request.
pub(crate) fn answer_later(body: &RequestBody, daemon: &Daemon) -> Option<Answering> {
    match body {
        RequestBody::FindEditors => Some(Box::pin(async {
            Ok(ReplyBody::Editors(editors_on_path(
                LoginEnvironment::of_this_host().await,
            )))
        })),
        RequestBody::RunEditor(run) => {
            let run = run.clone();
            Some(Box::pin(async move {
                let login = LoginEnvironment::of_this_host().await;
                Ok(ReplyBody::EditorRan(run_editor(&run, login).await))
            }))
        }
        RequestBody::FindShells => Some(Box::pin(async {
            Ok(ReplyBody::Shells(host_shells(
                LoginEnvironment::of_this_host().await,
                &listed_shells(),
            )))
        })),
        RequestBody::ReadServiceTools => Some(Box::pin(async {
            let environment = LoginEnvironment::of_this_host().await;
            let has_git = git().await.is_ok();
            Ok(ReplyBody::ServiceTools(
                service_tools(environment, has_git).await,
            ))
        })),
        RequestBody::FindWebPage { folder, page } => {
            let (folder, page) = (folder.clone(), page.clone());
            Some(Box::pin(async move {
                let environment = LoginEnvironment::of_this_host().await;
                Ok(ReplyBody::WebPage(
                    find_web_page(&page, &folder, environment).await,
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
                let environment = daemon.service_environment().await;
                Ok(ReplyBody::MergeOptions(
                    read_merge_options(&project, &page, number, environment).await,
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
                let environment = daemon.service_environment().await;
                let writes = &daemon.pull_request_writes;
                Ok(ReplyBody::PullRequestWriteEnded(
                    write_to_pull_request(writes, &project, &page, &write, environment).await,
                ))
            }))
        }
        _ => None,
    }
}
