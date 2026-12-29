//! The answers to the app's worktree requests, each run off the connection's
//! read loop since git and hooks take as long as they take.

use multishell_core::on_disk::is_known_absent;
use multishell_core::shared::system_words::system_sentence;
use multishell_core::store::write_shared_settings_text;
use multishell_git::{
    branch_blocking, fetch, folder_kind, has_changes_past_head, list_worktrees,
    new_worktree_branches, push_branch, unfinished_update,
};
use multishell_subprocess::login_shell::own_login_shell;

use super::{Answering, answering, git};
use crate::blocking_work::on_blocking_thread;
use crate::git_watch::{GitWatchHandle, SharedSettingsReading};
use crate::protocol::RequestFailure;
use crate::protocol::requests::WorktreeRequest;
use crate::running_operations::RunningOperations;
use crate::worktrees::{
    AddFailure, abort_update, add_worktree, check_base_update, check_branch_push, fetch_base,
    judge_removal, place_files, read_update_conflicts, removal_facts, remove_branch,
    remove_worktree, run_hook, update_from_base,
};

/// An operation is started as its answer is, so a Cancel right behind the request finds it.
/// `watch` is the asking connection's.
pub(crate) fn answer(
    request: WorktreeRequest,
    operations: &RunningOperations,
    watch: Option<&GitWatchHandle>,
) -> Answering {
    match request {
        WorktreeRequest::ReadFolderKind(asked) => answering(asked, |asked| async move {
            Ok(folder_kind(&git().await?, &asked.directory).await)
        }),
        WorktreeRequest::HasFolder(asked) => answering(asked, |asked| async move {
            Ok(on_blocking_thread(move || !is_known_absent(&asked.folder)).await?)
        }),
        WorktreeRequest::ListWorktrees(asked) => answering(asked, |asked| async move {
            Ok(list_worktrees(&git().await?, &asked.project).await?)
        }),
        WorktreeRequest::AddWorktree(asked) => answering(asked, |asked| {
            let (running, stopped) = operations.start(asked.operation);
            async move {
                let _running = running;
                add_worktree(&git().await?, &asked.addition, stopped)
                    .await
                    .map_err(|failure| match failure {
                        AddFailure::Refused(refusal) => RequestFailure::Git(refusal),
                        AddFailure::Stopped => RequestFailure::Stopped,
                    })
            }
        }),
        WorktreeRequest::FetchProject(asked) => answering(asked, |asked| {
            let note_fetch = watch.map(|watch| watch.fetch_noter(asked.project.clone()));
            async move {
                fetch(&git().await?, &asked.project, None).await?;
                if let Some(note_fetch) = note_fetch {
                    note_fetch();
                }
                Ok(())
            }
        }),
        WorktreeRequest::HasChangesPastHead(asked) => answering(asked, |asked| async move {
            Ok(has_changes_past_head(&git().await?, &asked.project, &asked.asked).await)
        }),
        WorktreeRequest::CheckBranchPush(check) => answering(check, |check| async move {
            Ok(check_branch_push(&git().await?, &check).await)
        }),
        WorktreeRequest::PushBranch(push) => answering(push, |push| async move {
            let (git, folder) = (git().await?, push.worktree);
            let (branch, remote) = (&push.branch, &push.remote);
            Ok(push_branch(&git, &folder, branch, remote, &push.remote_branch).await?)
        }),
        WorktreeRequest::ReadNewWorktreeBranches(asked) => answering(asked, |asked| async move {
            let named = asked.default_branch_override.as_deref();
            Ok(new_worktree_branches(&git().await?, &asked.project, named).await)
        }),
        WorktreeRequest::ReadBlockingBranch(asked) => answering(asked, |asked| async move {
            Ok(branch_blocking(&git().await?, &asked.project, &asked.branch).await)
        }),
        WorktreeRequest::CheckBaseUpdate(asked) => answering(asked, |asked| async move {
            Ok(check_base_update(&git().await?, &asked).await?)
        }),
        WorktreeRequest::FetchBase(asked) => answering(asked, |asked| async move {
            fetch_base(&git().await?, &asked.worktree, &asked.base_ref).await
        }),
        WorktreeRequest::UpdateFromBase(update) => answering(update, |update| async move {
            update_from_base(&git().await?, &update).await
        }),
        WorktreeRequest::ReadUnfinishedUpdate(asked) => answering(asked, |asked| async move {
            // The helper says by this refusal that the host has no git.
            git().await?;
            Ok(unfinished_update(&asked.worktree).await)
        }),
        WorktreeRequest::ReadUpdateConflicts(asked) => answering(asked, |asked| async move {
            read_update_conflicts(&git().await?, &asked.worktree).await
        }),
        WorktreeRequest::AbortUpdate(abort) => answering(abort, |abort| async move {
            abort_update(&git().await?, &abort).await
        }),
        WorktreeRequest::ReadRemovalFacts(asked) => answering(asked, |asked| async move {
            Ok(removal_facts(&git().await?, &asked.folder, asked.is_detached).await)
        }),
        WorktreeRequest::JudgeRemoval(asked) => answering(asked, |asked| async move {
            judge_removal(&git().await?, &asked.project, &asked.folder)
                .await
                .map_err(RequestFailure::NotRemoved)
        }),
        WorktreeRequest::RemoveWorktree(removal) => answering(removal, |removal| async move {
            remove_worktree(&git().await?, &removal)
                .await
                .map_err(RequestFailure::NotRemoved)
        }),
        WorktreeRequest::RemoveBranch(removal) => answering(removal, |removal| async move {
            Ok(remove_branch(&git().await?, &removal).await)
        }),
        WorktreeRequest::RunHook(asked) => answering(asked, |asked| {
            let (running, stopped) = operations.start(asked.operation);
            async move {
                let _running = running;
                run_hook(&asked.run, &own_login_shell(), stopped)
                    .await
                    .map_err(RequestFailure::Hook)
            }
        }),
        WorktreeRequest::PlaceFiles(asked) => answering(asked, |asked| {
            let (running, _stopped) = operations.start(asked.operation);
            async move {
                on_blocking_thread(move || place_files(&asked.placing, &|| running.is_stopped()))
                    .await?
                    .map_err(RequestFailure::Files)
            }
        }),
        WorktreeRequest::ReadSharedSettings(asked) => answering(asked, |asked| async move {
            Ok(on_blocking_thread(move || {
                SharedSettingsReading::of(&asked.project, dirs::home_dir().as_deref())
            })
            .await?)
        }),
        WorktreeRequest::WriteSharedSettings(asked) => answering(asked, |asked| async move {
            on_blocking_thread(move || {
                write_shared_settings_text(&asked.project, &asked.text)
                    .map_err(|error| RequestFailure::FileNotWritten(system_sentence(&error)))?;
                let home = dirs::home_dir();
                Ok(SharedSettingsReading::of(&asked.project, home.as_deref()))
            })
            .await?
        }),
    }
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::scratch_dir;
    use uuid::Uuid;

    use crate::protocol::ReplyBody;
    use crate::protocol::requests::{PlaceFiles, ReadSharedSettings};
    use crate::worktrees::{FilePlacement, FilePlacementOrder};

    use super::*;

    #[tokio::test]
    async fn a_file_list_is_placed_off_the_read_loop_and_answers_what_it_skipped() {
        let scratch = scratch_dir("worktree-requests");
        let (repository, worktree) = (scratch.path().join("repo"), scratch.path().join("tree"));
        std::fs::create_dir_all(&repository).unwrap();
        std::fs::create_dir_all(&worktree).unwrap();
        std::fs::write(repository.join(".env"), "").unwrap();
        let request = WorktreeRequest::PlaceFiles(PlaceFiles {
            operation: Uuid::new_v4(),
            placing: FilePlacementOrder {
                repository,
                worktree: worktree.clone(),
                placement: FilePlacement::Copy,
                list: ".env\n~/.aws".to_owned(),
                is_repository_list: false,
            },
        });

        let answer = answer(request, &RunningOperations::default(), None).await;

        assert_eq!(
            answer,
            Ok(ReplyBody::FilesPlaced(vec!["~/.aws".to_owned()]))
        );
        assert!(worktree.join(".env").exists());
    }

    #[tokio::test]
    async fn a_projects_file_is_read_and_held_to_the_checkout_afresh_each_time_it_is_asked_for() {
        let scratch = scratch_dir("worktree-requests");
        let (project, elsewhere) = (
            scratch.path().join("repo"),
            scratch.path().join("elsewhere"),
        );
        std::fs::create_dir_all(&project).unwrap();
        std::fs::create_dir_all(&elsewhere).unwrap();
        let text = r#"{ "worktreeDirectory": "trees" }"#;
        std::fs::write(project.join(".multishell.json"), text).unwrap();
        let request = WorktreeRequest::ReadSharedSettings(ReadSharedSettings {
            project: project.clone(),
        });
        let read = async || match answer(request.clone(), &RunningOperations::default(), None).await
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
