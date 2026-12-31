//! The answers to requests, run off a connection's read loop, and what they share.

pub(crate) mod agents;
pub(crate) mod files;
pub(crate) mod text_search;
pub(crate) mod tools;
pub(crate) mod worktrees;

use std::path::PathBuf;
use std::pin::Pin;

use crate::installed_git::git_executable;
use crate::protocol::requests::Request;
use crate::protocol::{ReplyBody, RequestFailure};

pub(crate) type Answering = Pin<Box<dyn Future<Output = Result<ReplyBody, RequestFailure>> + Send>>;

/// `answer` is called at once, before the read loop reads on, and what it returns awaited off it.
pub(crate) fn answering<R, Answer>(request: R, answer: impl FnOnce(R) -> Answer) -> Answering
where
    R: Request + 'static,
    Answer: Future<Output = Result<R::Answer, RequestFailure>> + Send + 'static,
{
    let answer = answer(request);
    Box::pin(async move { answer.await.map(R::reply) })
}

async fn git() -> Result<PathBuf, RequestFailure> {
    git_executable().await.ok_or(RequestFailure::NoGit)
}
