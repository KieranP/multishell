//! The merge or rebase stopped in a worktree, and the abort that puts its
//! branch back where it was.

use std::path::Path;

use multishell_git::{conflicted_paths, output_of, unfinished_update};

use super::run::locked_or_refused;
use super::{UpdateAbort, UpdateAbortOutcome, UpdateConflicts};
use crate::protocol::RequestFailure;

pub(crate) async fn read_update_conflicts(
    git: &Path,
    worktree: &Path,
) -> Result<Option<UpdateConflicts>, RequestFailure> {
    let Some(stop) = unfinished_update(worktree).await else {
        return Ok(None);
    };
    let paths = conflicted_paths(git, worktree).await?;
    Ok(Some(UpdateConflicts { stop, paths }))
}

/// The stop is read again, as an agent may have finished it and begun another
/// the user never agreed to abort while the question stood.
pub(crate) async fn abort_update(
    git: &Path,
    abort: &UpdateAbort,
) -> Result<UpdateAbortOutcome, RequestFailure> {
    let Some(stop) = unfinished_update(&abort.worktree).await else {
        return Ok(UpdateAbortOutcome::NothingStopped);
    };
    if (stop.method, &stop.mark) != (abort.method, &abort.mark) {
        return Ok(UpdateAbortOutcome::AnotherStopped {
            rebased_branch: stop.rebased_branch,
        });
    }
    let arguments = [abort.method.subcommand(), "--abort"];
    match output_of(git, &abort.worktree, &arguments).await {
        Ok(_) => Ok(UpdateAbortOutcome::Aborted),
        Err(refusal) => Err(locked_or_refused(refusal, &abort.worktree).await),
    }
}

#[cfg(test)]
mod tests {
    use multishell_git::test_repository::{commit_file, git_for_tests, git_in, try_git};
    use multishell_git::{UpdateMethod, record_directory_from_git_file, unfinished_update_method};

    use super::super::tests::{Behind, conflicting};
    use super::*;

    const METHODS: [UpdateMethod; 2] = [UpdateMethod::Merge, UpdateMethod::Rebase];

    async fn conflicts(behind: &Behind) -> Option<UpdateConflicts> {
        read_update_conflicts(&git_for_tests(), &behind.feature)
            .await
            .unwrap()
    }

    async fn stopped(method: UpdateMethod) -> (Behind, UpdateAbort) {
        let behind = conflicting();
        try_git(&behind.feature, &[method.subcommand(), "main"]);
        let mark = unfinished_update(&behind.feature).await.unwrap().mark;
        let abort = UpdateAbort {
            worktree: behind.feature.clone(),
            method,
            mark,
        };
        (behind, abort)
    }

    async fn aborted(abort: &UpdateAbort) -> Result<UpdateAbortOutcome, RequestFailure> {
        abort_update(&git_for_tests(), abort).await
    }

    #[tokio::test]
    async fn a_stop_names_its_paths_once_each_and_the_branch_a_rebase_will_put_back() {
        for (method, rebased_branch) in [
            (UpdateMethod::Merge, None),
            (UpdateMethod::Rebase, Some("feature")),
        ] {
            let behind = conflicting();
            assert_eq!(conflicts(&behind).await, None);
            try_git(&behind.feature, &[method.subcommand(), "main"]);

            let UpdateConflicts { stop, paths } = conflicts(&behind).await.unwrap();

            assert_eq!(stop.method, method);
            assert_eq!(stop.rebased_branch.as_deref(), rebased_branch);
            assert_eq!(paths, ["readme.txt"]);
        }
    }

    #[tokio::test]
    async fn a_rebase_begun_detached_names_no_branch_to_put_back() {
        let behind = conflicting();
        git_in(&behind.feature, &["checkout", "-q", "--detach"]);
        try_git(&behind.feature, &["rebase", "main"]);

        let stop = unfinished_update(&behind.feature).await.unwrap();

        assert_eq!(stop.method, UpdateMethod::Rebase);
        assert_eq!(stop.rebased_branch, None);
    }

    #[tokio::test]
    async fn an_abort_puts_the_branch_back_where_it_was() {
        for method in METHODS {
            let (behind, abort) = stopped(method).await;

            assert_eq!(aborted(&abort).await, Ok(UpdateAbortOutcome::Aborted));

            assert_eq!(unfinished_update_method(&behind.feature).await, None);
            let branch = git_in(&behind.feature, &["branch", "--show-current"]);
            assert_eq!(branch, "feature");
            assert_eq!(git_in(&behind.feature, &["status", "--porcelain"]), "");
            let text = std::fs::read_to_string(behind.feature.join("readme.txt")).unwrap();
            assert_eq!(text, "from feature\n");
        }
    }

    #[tokio::test]
    async fn an_abort_of_a_stop_that_ended_leaves_the_worktree_alone() {
        let (behind, abort) = stopped(UpdateMethod::Merge).await;
        git_in(&behind.feature, &["merge", "--abort"]);
        std::fs::write(behind.feature.join("readme.txt"), "edited\n").unwrap();

        let outcome = aborted(&abort).await;

        assert_eq!(outcome, Ok(UpdateAbortOutcome::NothingStopped));
        let text = std::fs::read_to_string(behind.feature.join("readme.txt")).unwrap();
        assert_eq!(text, "edited\n");
    }

    #[tokio::test]
    async fn an_abort_leaves_a_stop_that_took_its_place_even_one_of_its_kind() {
        for (method, rebased_branch) in [
            (UpdateMethod::Rebase, Some("feature".to_owned())),
            (UpdateMethod::Merge, None),
        ] {
            let (behind, abort) = stopped(UpdateMethod::Rebase).await;
            git_in(&behind.feature, &["rebase", "--abort"]);
            commit_file(&behind.feature, "more.txt", "more\n");
            try_git(&behind.feature, &[method.subcommand(), "main"]);

            let outcome = aborted(&abort).await;

            assert_eq!(
                outcome,
                Ok(UpdateAbortOutcome::AnotherStopped { rebased_branch })
            );
            assert_eq!(
                unfinished_update_method(&behind.feature).await,
                Some(method)
            );
        }
    }

    #[tokio::test]
    async fn a_rebase_stopped_again_at_a_later_commit_is_still_the_stop_asked_about() {
        let behind = conflicting();
        commit_file(&behind.feature, "readme.txt", "from feature again\n");
        try_git(&behind.feature, &["rebase", "main"]);
        let mark = unfinished_update(&behind.feature).await.unwrap().mark;
        std::fs::write(behind.feature.join("readme.txt"), "settled\n").unwrap();
        git_in(&behind.feature, &["add", "readme.txt"]);
        try_git(&behind.feature, &["rebase", "--continue"]);

        let again = conflicts(&behind).await.unwrap();

        assert_eq!(again.paths, ["readme.txt"]);
        assert_eq!(again.stop.mark, mark);
    }

    #[tokio::test]
    async fn a_rebase_stopped_on_a_merge_it_replays_is_still_the_stop_asked_about() {
        let (behind, abort) = stopped(UpdateMethod::Rebase).await;
        let record = record_directory_from_git_file(&behind.feature).unwrap();
        std::fs::write(record.join("MERGE_HEAD"), format!("{}\n", behind.landed)).unwrap();

        let stop = unfinished_update(&behind.feature).await.unwrap();

        assert_eq!((stop.method, stop.mark), (abort.method, abort.mark));
    }

    #[tokio::test]
    async fn an_abort_under_a_held_index_lock_is_named_and_the_stop_kept() {
        for method in METHODS {
            let (behind, abort) = stopped(method).await;
            let record = record_directory_from_git_file(&behind.feature).unwrap();
            std::fs::write(record.join("index.lock"), "").unwrap();

            let failure = aborted(&abort).await;

            assert!(
                matches!(&failure, Err(RequestFailure::IndexLocked(words))
                    if words.contains("index.lock")),
                "{failure:?}"
            );
            assert_eq!(
                unfinished_update_method(&behind.feature).await,
                Some(method)
            );
        }
    }
}
