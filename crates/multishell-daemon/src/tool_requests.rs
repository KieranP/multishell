//! The answers about the tools on a host's login shell PATH, and an editor's
//! run, off the connection's read loop: the shell takes its time.

use crate::editor_detection::editors_on_path;
use crate::editor_launch::run_editor;
use crate::login_environment::LoginEnvironment;
use crate::protocol::{ReplyBody, RequestBody};
use crate::service_tools::service_tools;
use crate::services::find_web_page;
use crate::shell_detection::{host_shells, listed_shells};
use crate::worktree_requests::{Answering, git};

/// `None` for any other request.
pub(crate) fn answer_later(body: &RequestBody) -> Option<Answering> {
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
        _ => None,
    }
}
