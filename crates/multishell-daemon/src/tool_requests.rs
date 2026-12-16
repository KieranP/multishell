//! The answers to the app's questions about what a host has on its login
//! shell's PATH, run off the connection's read loop: the shell takes its time.

use crate::editor_detection::editors_on_path;
use crate::login_environment::LoginEnvironment;
use crate::protocol::{ReplyBody, RequestBody};
use crate::service_tools::service_tools;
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
        _ => None,
    }
}
