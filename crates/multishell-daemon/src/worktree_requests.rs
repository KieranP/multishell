//! The answers to the app's worktree requests, each run off the connection's
//! read loop since git and hooks take as long as they take.

use std::collections::HashMap;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use multishell_core::on_disk::is_known_absent;
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::git::{self, GitRefusal, git_executable, list_worktrees, update_stop};
use crate::git_watch::SharedSettingsReading;
use crate::protocol::{ReplyBody, RequestBody, RequestFailure};
use crate::worktrees::{
    AddFailure, abort_update, add_worktree, check_base_update, check_branch_push, fetch_base,
    hook_shell, judge_removal, place_files, read_update_conflicts, removal_facts, remove_branch,
    remove_worktree, run_hook, update_from_base,
};
use multishell_core::store::write_shared_settings_text;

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
            Box::pin(async move {
                let kind = git::folder_kind(&git().await?, &directory).await;
                Ok(ReplyBody::FolderKind(kind))
            })
        }
        RequestBody::HasFolder { folder } => {
            let folder = folder.clone();
            Box::pin(async move {
                tokio::task::spawn_blocking(move || !is_known_absent(&folder))
                    .await
                    .map(ReplyBody::HasFolder)
                    .map_err(|_| RequestFailure::Unanswerable)
            })
        }
        RequestBody::ListWorktrees { project } => {
            let project = project.clone();
            Box::pin(async move {
                list_worktrees(&git().await?, &project)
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
                let added = match git().await {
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
        RequestBody::Fetch { project } => {
            let project = project.clone();
            Box::pin(async move {
                git::fetch(&git().await?, &project, None).await?;
                Ok(ReplyBody::Done)
            })
        }
        RequestBody::CheckBranchPush(check) => {
            let check = check.clone();
            Box::pin(async move {
                Ok(ReplyBody::BranchPushChecked(
                    check_branch_push(&git().await?, &check).await,
                ))
            })
        }
        RequestBody::PushBranch(push) => {
            let push = push.clone();
            Box::pin(async move {
                let (git, folder) = (git().await?, push.worktree);
                let (branch, remote) = (&push.branch, &push.remote);
                git::push_branch(&git, &folder, branch, remote, &push.remote_branch).await?;
                Ok(ReplyBody::Done)
            })
        }
        RequestBody::NewWorktreeBranches {
            project,
            default_branch_override,
        } => {
            let (project, named) = (project.clone(), default_branch_override.clone());
            Box::pin(async move {
                Ok(ReplyBody::NewWorktreeBranches(
                    git::new_worktree_branches(&git().await?, &project, named.as_deref()).await,
                ))
            })
        }
        RequestBody::BlockingBranch { project, branch } => {
            let (project, branch) = (project.clone(), branch.clone());
            Box::pin(async move {
                Ok(ReplyBody::BlockingBranch(
                    git::branch_blocking(&git().await?, &project, &branch).await,
                ))
            })
        }
        RequestBody::CheckBaseUpdate(asked) => {
            let asked = asked.clone();
            Box::pin(async move {
                check_base_update(&git().await?, &asked)
                    .await
                    .map(ReplyBody::BaseUpdateChecked)
                    .map_err(refused)
            })
        }
        RequestBody::FetchBase { worktree, base_ref } => {
            let (worktree, base_ref) = (worktree.clone(), base_ref.clone());
            Box::pin(async move {
                fetch_base(&git().await?, &worktree, &base_ref).await?;
                Ok(ReplyBody::Done)
            })
        }
        RequestBody::UpdateFromBase(update) => {
            let update = update.clone();
            Box::pin(async move {
                update_from_base(&git().await?, &update)
                    .await
                    .map(ReplyBody::BaseUpdateRan)
            })
        }
        RequestBody::ReadUnfinishedUpdate { worktree } => {
            let worktree = worktree.clone();
            Box::pin(async move {
                // The helper says by this refusal that the host has no git.
                git().await?;
                Ok(ReplyBody::UnfinishedUpdate(update_stop(&worktree).await))
            })
        }
        RequestBody::ReadUpdateConflicts { worktree } => {
            let worktree = worktree.clone();
            Box::pin(async move {
                read_update_conflicts(&git().await?, &worktree)
                    .await
                    .map(ReplyBody::UpdateConflicts)
            })
        }
        RequestBody::AbortUpdate(abort) => {
            let abort = abort.clone();
            Box::pin(async move {
                abort_update(&git().await?, &abort)
                    .await
                    .map(ReplyBody::UpdateAbortRan)
            })
        }
        RequestBody::RemovalFacts {
            folder,
            is_detached,
        } => {
            let (folder, is_detached) = (folder.clone(), *is_detached);
            Box::pin(async move {
                Ok(ReplyBody::RemovalFacts(
                    removal_facts(&git().await?, &folder, is_detached).await,
                ))
            })
        }
        RequestBody::JudgeRemoval { project, folder } => {
            let (project, folder) = (project.clone(), folder.clone());
            Box::pin(async move {
                judge_removal(&git().await?, &project, &folder)
                    .await
                    .map(ReplyBody::FoundAtPath)
                    .map_err(RequestFailure::NotRemoved)
            })
        }
        RequestBody::RemoveWorktree(removal) => {
            let removal = removal.clone();
            Box::pin(async move {
                remove_worktree(&git().await?, &removal)
                    .await
                    .map(ReplyBody::FoundAtPath)
                    .map_err(RequestFailure::NotRemoved)
            })
        }
        RequestBody::RemoveBranch(removal) => {
            let removal = removal.clone();
            Box::pin(async move {
                Ok(ReplyBody::BranchRemoved(
                    remove_branch(&git().await?, &removal).await,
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
        RequestBody::PlaceFiles { operation, placing } => {
            let (operation, placing) = (*operation, placing.clone());
            let stopped = operations.start(operation);
            Box::pin(async move {
                let is_stopped = Arc::new(AtomicBool::new(false));
                let watch = tokio::spawn({
                    let is_stopped = is_stopped.clone();
                    async move {
                        if stopped.await.is_ok() {
                            is_stopped.store(true, Ordering::Relaxed);
                        }
                    }
                });
                // A large copy is plain file work, off the runtime's threads.
                let placed = tokio::task::spawn_blocking(move || {
                    place_files(&placing, &|| is_stopped.load(Ordering::Relaxed))
                })
                .await;
                operations.finish(operation);
                watch.abort();
                match placed {
                    Ok(Ok(skipped)) => Ok(ReplyBody::FilesPlaced { skipped }),
                    Ok(Err(not_placed)) => Err(RequestFailure::Files(not_placed)),
                    Err(error) => Err(RequestFailure::LaunchFailed(error.to_string())),
                }
            })
        }
        RequestBody::ReadSharedSettings { project } => {
            let project = project.clone();
            Box::pin(async move {
                tokio::task::spawn_blocking(move || {
                    SharedSettingsReading::of(&project, dirs::home_dir().as_deref())
                })
                .await
                .map(ReplyBody::SharedSettings)
                .map_err(|error| RequestFailure::LaunchFailed(error.to_string()))
            })
        }
        RequestBody::WriteSharedSettings { project, text } => {
            let (project, text) = (project.clone(), text.clone());
            Box::pin(async move {
                tokio::task::spawn_blocking(move || {
                    write_shared_settings_text(&project, &text)
                        .map_err(|error| RequestFailure::FileNotWritten(error.to_string()))?;
                    let reading = SharedSettingsReading::of(&project, dirs::home_dir().as_deref());
                    Ok(ReplyBody::SharedSettings(reading))
                })
                .await
                .unwrap_or_else(|error| Err(RequestFailure::LaunchFailed(error.to_string())))
            })
        }
        _ => return None,
    };
    Some(answering)
}

pub(crate) async fn git() -> Result<PathBuf, RequestFailure> {
    git_executable().await.ok_or(RequestFailure::NoGit)
}

pub(crate) fn refused(refusal: GitRefusal) -> RequestFailure {
    RequestFailure::Git(refusal.0)
}

#[cfg(test)]
mod tests {
    use crate::worktrees::{FilePlacement, FilePlacing};

    use super::*;

    #[tokio::test]
    async fn a_file_list_is_placed_off_the_read_loop_and_answers_what_it_skipped() {
        let scratch = tempfile::tempdir().unwrap();
        let (repository, worktree) = (scratch.path().join("repo"), scratch.path().join("tree"));
        std::fs::create_dir_all(&repository).unwrap();
        std::fs::create_dir_all(&worktree).unwrap();
        std::fs::write(repository.join(".env"), "").unwrap();
        let body = RequestBody::PlaceFiles {
            operation: Uuid::new_v4(),
            placing: FilePlacing {
                repository,
                worktree: worktree.clone(),
                placement: FilePlacement::Copy,
                list: ".env\n~/.aws".to_owned(),
                is_repository_list: false,
            },
        };

        let answer = answer_later(&body, &RunningOperations::default())
            .unwrap()
            .await;

        assert_eq!(
            answer,
            Ok(ReplyBody::FilesPlaced {
                skipped: vec!["~/.aws".to_owned()]
            })
        );
        assert!(worktree.join(".env").exists());
    }

    #[tokio::test]
    async fn a_projects_file_is_read_and_held_to_the_checkout_afresh_each_time_it_is_asked_for() {
        let scratch = tempfile::tempdir().unwrap();
        let (project, elsewhere) = (
            scratch.path().join("repo"),
            scratch.path().join("elsewhere"),
        );
        std::fs::create_dir_all(&project).unwrap();
        std::fs::create_dir_all(&elsewhere).unwrap();
        let text = r#"{ "worktreeDirectory": "trees" }"#;
        std::fs::write(project.join(".multishell.json"), text).unwrap();
        let body = RequestBody::ReadSharedSettings {
            project: project.clone(),
        };
        let read = async || match answer_later(&body, &RunningOperations::default())
            .unwrap()
            .await
        {
            Ok(ReplyBody::SharedSettings(SharedSettingsReading::File {
                confined_paths, ..
            })) => confined_paths.worktree_directory,
            other => panic!("{other:?}"),
        };

        assert_eq!(read().await.as_deref(), Some("trees"));
        std::os::unix::fs::symlink(&elsewhere, project.join("trees")).unwrap();
        assert_eq!(read().await, None);
    }
}
