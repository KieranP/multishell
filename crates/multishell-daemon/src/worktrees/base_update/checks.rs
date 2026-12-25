//! What refuses a merge or rebase from the base, or asks about it, read afresh
//! before the question and again after the fetch.

use std::path::Path;

use multishell_core::model::worktree::short_commit;
use multishell_git::{
    GitRefusal, UpdateMethod, current_branch_ref, head_commit, is_on_a_remote, is_picking_commits,
    scan_branches, short_local_branch, uncommitted_changes, unfinished_update_method,
};

use super::{BaseUpdateCheck, BaseUpdateRefusal, CheckedBaseUpdate};

/// A stop is read first: a rebase's detaches its branch, which would read as
/// moved, and its unmerged paths as uncommitted.
pub(crate) async fn check_base_update(
    git: &Path,
    asked: &BaseUpdateCheck,
) -> Result<Result<CheckedBaseUpdate, BaseUpdateRefusal>, GitRefusal> {
    let worktree = &asked.worktree;
    if let Some(method) = unfinished_update_method(worktree).await {
        return Ok(Err(BaseUpdateRefusal::UnfinishedUpdate(method)));
    }
    if is_picking_commits(git, worktree).await {
        return Ok(Err(BaseUpdateRefusal::PickingCommits));
    }
    let changes = uncommitted_changes(git, worktree).await?;
    if !changes.is_empty() {
        return Ok(Err(BaseUpdateRefusal::UncommittedChanges(changes)));
    }
    let current = current_branch(git, worktree).await?;
    if current.as_ref() != Ok(&asked.branch) {
        let to = current.unwrap_or_else(|commit| commit);
        return Ok(Err(BaseUpdateRefusal::BranchMoved { to }));
    }
    let scan = scan_branches(git, worktree, asked.default_branch_override.as_deref()).await;
    let base = scan
        .and_then(|scan| scan.default_branch)
        .filter(|base| base.name_without_remote != asked.branch);
    let base = match base {
        Some(base) if base.short_name == asked.base => base,
        other => {
            let to = other.map(|base| base.short_name);
            return Ok(Err(BaseUpdateRefusal::BaseChanged { to }));
        }
    };
    let rewrites_pushed_branch = match asked.method {
        UpdateMethod::Merge => false,
        // Asking about a branch never pushed costs a click, a rewrite unasked more.
        UpdateMethod::Rebase => is_on_a_remote(git, worktree, &asked.branch)
            .await
            .unwrap_or(true),
    };
    Ok(Ok(CheckedBaseUpdate {
        base_ref: base.full_name,
        rewrites_pushed_branch,
    }))
}

/// `Err` holds the short commit of a detached HEAD.
async fn current_branch(git: &Path, worktree: &Path) -> Result<Result<String, String>, GitRefusal> {
    if let Some(reference) = current_branch_ref(git, worktree).await? {
        return Ok(Ok(short_local_branch(&reference).to_owned()));
    }
    let head = head_commit(git, worktree).await?;
    Ok(Err(short_commit(&head.unwrap_or_default())))
}

#[cfg(test)]
mod tests {
    use multishell_git::test_repository::{
        commit_file, git_for_tests, git_in, logging_git, try_git,
    };

    use super::super::tests::{Behind, conflicting, feature_behind_origin, keeps_refs_in_reftable};
    use super::*;

    fn asked(behind: &Behind, method: UpdateMethod) -> BaseUpdateCheck {
        BaseUpdateCheck {
            worktree: behind.feature.clone(),
            branch: "feature".to_owned(),
            base: "origin/main".to_owned(),
            default_branch_override: None,
            method,
        }
    }

    async fn checked(asked: &BaseUpdateCheck) -> Result<CheckedBaseUpdate, BaseUpdateRefusal> {
        check_base_update(&git_for_tests(), asked).await.unwrap()
    }

    fn idle() -> Behind {
        feature_behind_origin("hello\n", "hello\n")
    }

    #[tokio::test]
    async fn a_clean_worktree_is_updated_from_its_base_by_the_bases_full_name() {
        let behind = idle();

        for method in [UpdateMethod::Merge, UpdateMethod::Rebase] {
            assert_eq!(
                checked(&asked(&behind, method)).await,
                Ok(CheckedBaseUpdate {
                    base_ref: "refs/remotes/origin/main".to_owned(),
                    rewrites_pushed_branch: false,
                })
            );
        }
    }

    #[tokio::test]
    async fn uncommitted_changes_refuse_it_each_listed_as_status_prints_it() {
        let behind = idle();
        std::fs::write(behind.feature.join("readme.txt"), "edited\n").unwrap();
        std::fs::write(behind.feature.join("notes.md"), "new\n").unwrap();

        assert_eq!(
            checked(&asked(&behind, UpdateMethod::Merge)).await,
            Err(BaseUpdateRefusal::UncommittedChanges(vec![
                "M readme.txt".to_owned(),
                "? notes.md".to_owned()
            ]))
        );
    }

    #[tokio::test]
    async fn a_merge_or_rebase_stopped_there_is_named_not_called_uncommitted_changes() {
        for method in [UpdateMethod::Merge, UpdateMethod::Rebase] {
            let behind = conflicting();
            try_git(&behind.feature, &[method.subcommand(), "main"]);

            assert_eq!(
                checked(&asked(&behind, UpdateMethod::Merge)).await,
                Err(BaseUpdateRefusal::UnfinishedUpdate(method))
            );
        }
    }

    #[tokio::test]
    async fn a_cherry_pick_revert_or_git_am_stopped_there_is_picking_commits() {
        let picking = conflicting();
        try_git(&picking.feature, &["cherry-pick", "main"]);

        let reverting = conflicting();
        commit_file(&reverting.feature, "readme.txt", "once more\n");
        try_git(&reverting.feature, &["revert", "--no-edit", "HEAD~1"]);

        let applying = conflicting();
        let patch = applying.top.with_file_name("landed.patch");
        let text = git_in(&applying.top, &["format-patch", "-1", "--stdout", "main"]);
        std::fs::write(&patch, text + "\n").unwrap();
        try_git(&applying.feature, &["am", patch.to_str().unwrap()]);

        for stopped in [picking, reverting, applying] {
            assert_eq!(
                checked(&asked(&stopped, UpdateMethod::Merge)).await,
                Err(BaseUpdateRefusal::PickingCommits)
            );
        }
    }

    #[tokio::test]
    async fn a_pick_list_whose_stop_was_committed_by_hand_is_still_picking_commits() {
        let behind = conflicting();
        commit_file(&behind.top, "after.txt", "after\n");
        try_git(&behind.feature, &["cherry-pick", "main~1", "main"]);
        std::fs::write(behind.feature.join("readme.txt"), "settled\n").unwrap();
        git_in(&behind.feature, &["add", "readme.txt"]);
        git_in(&behind.feature, &["commit", "-q", "--no-edit"]);

        assert_eq!(
            checked(&asked(&behind, UpdateMethod::Merge)).await,
            Err(BaseUpdateRefusal::PickingCommits)
        );
    }

    #[tokio::test]
    async fn a_pick_stopped_where_refs_are_in_reftable_is_seen_and_a_tag_posing_as_one_is_not() {
        let behind = conflicting();
        if !keeps_refs_in_reftable(&behind) {
            return;
        }
        git_in(&behind.feature, &["tag", "REVERT_HEAD"]);
        let update = asked(&behind, UpdateMethod::Merge);

        let beside_a_tag = checked(&update).await;
        try_git(&behind.feature, &["cherry-pick", "main"]);
        let stopped = checked(&update).await;

        assert!(beside_a_tag.is_ok(), "{beside_a_tag:?}");
        assert_eq!(stopped, Err(BaseUpdateRefusal::PickingCommits));
    }

    #[tokio::test]
    async fn a_worktree_that_switched_branch_or_detached_names_what_it_is_on() {
        let behind = idle();
        git_in(&behind.feature, &["checkout", "-q", "-b", "other"]);
        assert_eq!(
            checked(&asked(&behind, UpdateMethod::Rebase)).await,
            Err(BaseUpdateRefusal::BranchMoved {
                to: "other".to_owned()
            })
        );

        git_in(&behind.feature, &["checkout", "-q", "--detach"]);
        let head = git_in(&behind.feature, &["rev-parse", "HEAD"]);
        assert_eq!(
            checked(&asked(&behind, UpdateMethod::Rebase)).await,
            Err(BaseUpdateRefusal::BranchMoved {
                to: head[..7].to_owned()
            })
        );
    }

    #[tokio::test]
    async fn a_base_the_project_changed_or_lost_is_named() {
        let behind = idle();
        git_in(&behind.top, &["branch", "develop"]);
        let with_override = |name: &str| BaseUpdateCheck {
            default_branch_override: Some(name.to_owned()),
            ..asked(&behind, UpdateMethod::Merge)
        };

        assert_eq!(
            checked(&with_override("develop")).await,
            Err(BaseUpdateRefusal::BaseChanged {
                to: Some("develop".to_owned())
            })
        );
        for gone in ["nope", "feature"] {
            assert_eq!(
                checked(&with_override(gone)).await,
                Err(BaseUpdateRefusal::BaseChanged { to: None })
            );
        }
    }

    #[tokio::test]
    async fn a_rebase_of_a_branch_on_any_remote_rewrites_what_was_pushed_and_a_merge_never_does() {
        let behind = idle();
        let origin = behind.top.with_file_name("origin.git");
        git_in(
            &behind.top,
            &["remote", "add", "team/fork", origin.to_str().unwrap()],
        );
        git_in(&behind.feature, &["push", "-q", "team/fork", "feature"]);

        let rebase = checked(&asked(&behind, UpdateMethod::Rebase))
            .await
            .unwrap();
        let merge = checked(&asked(&behind, UpdateMethod::Merge)).await.unwrap();

        assert!(rebase.rewrites_pushed_branch);
        assert!(!merge.rewrites_pushed_branch);
    }

    #[tokio::test]
    async fn a_remote_branch_below_the_branchs_name_is_not_the_branch_pushed() {
        let behind = idle();
        git_in(
            &behind.top,
            &["update-ref", "refs/remotes/origin/feature/part", "main"],
        );

        let rebase = checked(&asked(&behind, UpdateMethod::Rebase))
            .await
            .unwrap();

        assert!(!rebase.rewrites_pushed_branch);
    }

    #[tokio::test]
    async fn a_branch_tracking_the_remote_branch_it_was_cut_from_is_not_pushed() {
        for cut_from in ["main", "release-2"] {
            let behind = idle();
            git_in(&behind.top, &["push", "-q", "origin", "main:release-2"]);
            git_in(&behind.top, &["fetch", "-q", "origin"]);
            let upstream = format!("--set-upstream-to=origin/{cut_from}");
            git_in(&behind.feature, &["branch", "-q", &upstream]);

            let rebase = checked(&asked(&behind, UpdateMethod::Rebase))
                .await
                .unwrap();

            assert!(!rebase.rewrites_pushed_branch, "{cut_from}");
        }
    }

    #[tokio::test]
    async fn a_branch_git_cannot_say_was_pushed_is_asked_about_as_though_it_was() {
        for unread in ["remote)", "for-each-ref*refs/remotes/origin/feature)"] {
            let behind = idle();
            let scratch = behind.top.with_file_name("failing");
            std::fs::create_dir(&scratch).unwrap();
            let body = format!("case \"$*\" in {unread} exit 1;; esac\nexec \"$GIT\" \"$@\"");
            let git = logging_git(&scratch, &body);

            let rebase = check_base_update(&git, &asked(&behind, UpdateMethod::Rebase)).await;

            assert!(rebase.unwrap().unwrap().rewrites_pushed_branch, "{unread}");
        }
    }
}
