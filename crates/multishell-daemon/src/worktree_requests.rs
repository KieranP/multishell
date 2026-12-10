//! The answers to the app's worktree requests, each run off the connection's
//! read loop since git and hooks take as long as they take.

use std::collections::HashMap;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::oneshot;
use uuid::Uuid;

use crate::git::{self, GitRefusal, git_on_path, list_worktrees};
use crate::protocol::{ReplyBody, RequestBody, RequestFailure};
use crate::worktrees::{
    AddFailure, add_worktree, hook_shell, removal_facts, remove_branch, remove_worktree, run_hook,
};

/// The hooks and adds under way, by the id the app gave each, so a Cancel
/// reaches one.
#[derive(Clone, Default)]
pub(crate) struct RunningOperations(Arc<Mutex<HashMap<Uuid, oneshot::Sender<()>>>>);

impl RunningOperations {
    pub(crate) fn start(&self, operation: Uuid) -> oneshot::Receiver<()> {
        let (stop, stopped) = oneshot::channel();
        self.entries().insert(operation, stop);
        stopped
    }

    pub(crate) fn finish(&self, operation: Uuid) {
        self.entries().remove(&operation);
    }

    /// Nothing for one that has already ended.
    pub(crate) fn stop(&self, operation: Uuid) {
        if let Some(stop) = self.entries().remove(&operation) {
            let _ = stop.send(());
        }
    }

    fn entries(&self) -> std::sync::MutexGuard<'_, HashMap<Uuid, oneshot::Sender<()>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub(crate) type Answering = Pin<Box<dyn Future<Output = Result<ReplyBody, RequestFailure>> + Send>>;

/// The answer to a request about git or a worktree, to await off the read
/// loop; `None` for any other request, which is answered in line.
pub(crate) fn answer_later(
    body: &RequestBody,
    operations: &RunningOperations,
) -> Option<Answering> {
    let operations = operations.clone();
    let answering: Answering = match body {
        RequestBody::FolderKind { directory } => {
            let directory = directory.clone();
            Box::pin(async move { Ok(ReplyBody::FolderKind(git::folder_kind(&directory).await)) })
        }
        RequestBody::ListWorktrees { project } => {
            let project = project.clone();
            Box::pin(async move {
                list_worktrees(&git()?, &project)
                    .await
                    .map(ReplyBody::Worktrees)
                    .map_err(refused)
            })
        }
        RequestBody::AddWorktree {
            operation,
            addition,
        } => {
            let (operation, addition) = (*operation, addition.clone());
            let stopped = operations.start(operation);
            Box::pin(async move {
                let added = match git() {
                    Ok(git) => add_worktree(&git, &addition, stopped)
                        .await
                        .map_err(|failure| match failure {
                            AddFailure::Refused(refusal) => refused(refusal),
                            AddFailure::Stopped => RequestFailure::Stopped,
                        }),
                    Err(failure) => Err(failure),
                };
                operations.finish(operation);
                added.map(|()| ReplyBody::Done)
            })
        }
        RequestBody::BlockingBranch { project, branch } => {
            let (project, branch) = (project.clone(), branch.clone());
            Box::pin(async move {
                Ok(ReplyBody::BlockingBranch(
                    git::branch_blocking(&git()?, &project, &branch).await,
                ))
            })
        }
        RequestBody::RemovalFacts {
            folder,
            is_detached,
        } => {
            let (folder, is_detached) = (folder.clone(), *is_detached);
            Box::pin(async move {
                Ok(ReplyBody::RemovalFacts(
                    removal_facts(&git()?, &folder, is_detached).await,
                ))
            })
        }
        RequestBody::RemoveWorktree(removal) => {
            let removal = removal.clone();
            Box::pin(async move {
                remove_worktree(&git()?, &removal)
                    .await
                    .map(|()| ReplyBody::Done)
                    .map_err(refused)
            })
        }
        RequestBody::RemoveBranch(removal) => {
            let removal = removal.clone();
            Box::pin(async move {
                Ok(ReplyBody::BranchRemoved(
                    remove_branch(&git()?, &removal).await,
                ))
            })
        }
        RequestBody::RunHook { operation, run } => {
            let (operation, run) = (*operation, run.clone());
            // Registered before the read loop reads on, so a Cancel right behind it finds it.
            let stopped = operations.start(operation);
            Box::pin(async move {
                let ran = run_hook(&run, &hook_shell(), stopped).await;
                operations.finish(operation);
                ran.map(|()| ReplyBody::Done).map_err(RequestFailure::Hook)
            })
        }
        _ => return None,
    };
    Some(answering)
}

pub(crate) fn git() -> Result<PathBuf, RequestFailure> {
    git_on_path().ok_or_else(|| RequestFailure::Git("git is not on the PATH".to_owned()))
}

fn refused(refusal: GitRefusal) -> RequestFailure {
    RequestFailure::Git(refusal.0)
}
