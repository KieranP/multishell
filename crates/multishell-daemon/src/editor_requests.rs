//! The answer to the app's editor request, run off the connection's read
//! loop: the login shell takes as long as it takes.

use crate::editor_detection::editors_on_path;
use crate::login_environment::LoginEnvironment;
use crate::protocol::{ReplyBody, RequestBody};
use crate::worktree_requests::Answering;

/// `None` for any other request.
pub(crate) fn answer_later(body: &RequestBody) -> Option<Answering> {
    match body {
        RequestBody::FindEditors => Some(Box::pin(async {
            Ok(ReplyBody::Editors(editors_on_path(
                LoginEnvironment::of_this_host().await,
            )))
        })),
        _ => None,
    }
}
