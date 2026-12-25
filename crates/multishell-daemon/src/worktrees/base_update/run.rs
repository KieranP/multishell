//! The base's remote fetched, and the merge or rebase itself.

use std::path::Path;

use multishell_git::{
    GitRefusal, REMOTE_PREFIX, UpdateMethod, UpdateStart, conflicted_paths, fetch, held_index_lock,
    is_stop_from, output_of, remote_of, run_with_variables, short_local_branch,
    uncommitted_changes, unfinished_update_method, update_start,
};

use super::{BaseUpdate, BaseUpdateOutcome};
use crate::protocol::RequestFailure;

/// No editor opens where nobody can type into it: a hook asking for one gets
/// the message git wrote.
const NO_EDITOR: [(&str, &str); 1] = [("GIT_EDITOR", "true")];

/// The base's remote alone, and nothing for a local base. A remote renamed or
/// removed leaves its refs, so a base no remote lists fails: it would be stale.
pub(crate) async fn fetch_base(
    git: &Path,
    worktree: &Path,
    base_ref: &str,
) -> Result<(), RequestFailure> {
    let Some(short_name) = base_ref.strip_prefix(REMOTE_PREFIX) else {
        return Ok(());
    };
    let remote = remote_of(git, worktree, short_name)
        .await?
        .ok_or_else(|| RequestFailure::BaseRemoteMissing(short_name.to_owned()))?;
    Ok(fetch(git, worktree, Some(&remote)).await?)
}

pub(crate) async fn update_from_base(
    git: &Path,
    update: &BaseUpdate,
) -> Result<BaseUpdateOutcome, RequestFailure> {
    let worktree = &update.worktree;
    let start = update_start(git, worktree, &update.base_ref).await;
    let arguments = update_arguments(update);
    let output = run_with_variables(git, worktree, &arguments, &NO_EDITOR)
        .await
        .map_err(|error| GitRefusal::unstarted(&error))?;
    if output.succeeded() {
        return Ok(BaseUpdateOutcome::Updated);
    }
    let refusal = GitRefusal::of(&output, &arguments);
    if !is_own_stop(git, update, start).await {
        return Err(locked_or_refused(refusal, worktree).await);
    }
    // A hook rejecting the merge commit stops it too, with nothing to resolve.
    match conflicted_paths(git, worktree).await {
        Ok(conflicted_paths) if !conflicted_paths.is_empty() => {
            Ok(BaseUpdateOutcome::Stopped { conflicted_paths })
        }
        _ if forgot_empty_merge(git, update).await => {
            Err(locked_or_refused(refusal, worktree).await)
        }
        _ => Err(refusal.into()),
    }
}

/// git 2.39 begins a merge and only then finds the index locked. Left there, the
/// next commit would call the base merged with none of its changes.
async fn forgot_empty_merge(git: &Path, update: &BaseUpdate) -> bool {
    let worktree = &update.worktree;
    update.method == UpdateMethod::Merge
        && uncommitted_changes(git, worktree)
            .await
            .is_ok_and(|changes| changes.is_empty())
        && output_of(git, worktree, &["merge", "--quit"]).await.is_ok()
}

/// Never autostashed: the stash stack is every worktree's. The rest stand
/// over `merge.ff`, `branch.*.mergeOptions` and `rebase.updateRefs`.
fn update_arguments(update: &BaseUpdate) -> Vec<String> {
    let message;
    let arguments: &[&str] = match update.method {
        UpdateMethod::Merge => {
            message = merge_message(&update.base_ref, &update.branch);
            &[
                update.method.subcommand(),
                "--no-edit",
                "--ff",
                "--commit",
                "--no-squash",
                "--no-autostash",
                "-m",
                &message,
                &update.base_ref,
            ]
        }
        UpdateMethod::Rebase => &[
            update.method.subcommand(),
            "--no-autostash",
            "--no-update-refs",
            &update.base_ref,
        ],
    };
    arguments.iter().map(|it| (*it).to_owned()).collect()
}

/// git's own wording with the short name, as it would write the full refname.
fn merge_message(base_ref: &str, branch: &str) -> String {
    let (kind, short_name) = match base_ref.strip_prefix(REMOTE_PREFIX) {
        Some(short_name) => ("remote-tracking branch", short_name),
        None => ("branch", short_local_branch(base_ref)),
    };
    format!("Merge {kind} '{short_name}' into {branch}")
}

/// With no starting point read, any stop of its kind is taken as its own.
async fn is_own_stop(git: &Path, update: &BaseUpdate, start: Option<UpdateStart>) -> bool {
    if unfinished_update_method(&update.worktree).await != Some(update.method) {
        return false;
    }
    match start {
        Some(start) => is_stop_from(git, &update.worktree, update.method, &start).await,
        None => true,
    }
}

/// By the lock file's name, as git's sentence around it may be translated, or
/// by the file itself, which git 2.39's merge does not name.
pub(super) async fn locked_or_refused(refusal: GitRefusal, worktree: &Path) -> RequestFailure {
    let said = refusal.to_string();
    if said.contains("index.lock") {
        return RequestFailure::IndexLocked(said);
    }
    match held_index_lock(worktree).await {
        Some(lock) => RequestFailure::IndexLocked(format!("{said}\n{}", lock.display())),
        None => refusal.into(),
    }
}

#[cfg(test)]
mod tests {
    use multishell_git::record_directory_from_git_file;
    use multishell_git::test_repository::{
        commit_file, git_for_tests, git_in, logging_git, repository,
    };

    use super::super::tests::{
        Behind, conflicting, feature_behind_origin, keeps_refs_in_reftable, set_identity, update,
    };
    use super::*;

    const METHODS: [UpdateMethod; 2] = [UpdateMethod::Merge, UpdateMethod::Rebase];

    async fn fetch_then_update(
        behind: &Behind,
        method: UpdateMethod,
    ) -> Result<BaseUpdateOutcome, RequestFailure> {
        let update = update(behind, method);
        fetch_base(&git_for_tests(), &update.worktree, &update.base_ref).await?;
        update_from_base(&git_for_tests(), &update).await
    }

    fn has_landed(behind: &Behind) -> bool {
        let merged = git_in(
            &behind.feature,
            &["rev-list", "--count", &format!("HEAD..{}", behind.landed)],
        );
        merged == "0"
    }

    fn idle() -> Behind {
        feature_behind_origin("hello\n", "hello\n")
    }

    fn stopped_on_the_readme() -> BaseUpdateOutcome {
        BaseUpdateOutcome::Stopped {
            conflicted_paths: vec!["readme.txt".to_owned()],
        }
    }

    #[tokio::test]
    async fn an_update_fetches_the_base_first_and_takes_in_what_landed() {
        for method in METHODS {
            let behind = idle();

            let outcome = fetch_then_update(&behind, method).await;

            assert_eq!(outcome, Ok(BaseUpdateOutcome::Updated));
            assert!(has_landed(&behind));
            assert_eq!(unfinished_update_method(&behind.feature).await, None);
        }
    }

    #[tokio::test]
    async fn a_conflict_stops_the_update_and_leaves_it_in_progress() {
        for method in METHODS {
            let behind = conflicting();

            let outcome = fetch_then_update(&behind, method).await;

            assert_eq!(outcome, Ok(stopped_on_the_readme()));
            assert_eq!(
                unfinished_update_method(&behind.feature).await,
                Some(method)
            );
        }
    }

    #[tokio::test]
    async fn a_stop_somebody_else_began_just_before_is_gits_failure_not_its_conflicts() {
        let merge_from_a_new_commit =
            "\"$GIT\" commit -q --allow-empty -m theirs && \"$GIT\" merge origin/main";
        let (merge, rebase) = (UpdateMethod::Merge, UpdateMethod::Rebase);
        for (method, theirs, left_stopped, is_base_fetched) in [
            (merge, "\"$GIT\" merge main", merge, false),
            (merge, merge_from_a_new_commit, merge, true),
            (rebase, "\"$GIT\" rebase main", rebase, false),
            (rebase, "\"$GIT\" merge main", merge, false),
        ] {
            let behind = conflicting();
            if is_base_fetched {
                git_in(&behind.top, &["fetch", "-q", "origin"]);
            }
            let scratch = behind.top.with_file_name("racing");
            std::fs::create_dir(&scratch).unwrap();
            let racing = logging_git(
                &scratch,
                &format!(
                    "[ \"$1\" = {} ] && {{ {theirs}; }} >/dev/null 2>&1\nexec \"$GIT\" \"$@\"",
                    method.subcommand()
                ),
            );

            let failure = update_from_base(&racing, &update(&behind, method)).await;

            assert!(
                matches!(failure, Err(RequestFailure::Git(_))),
                "{theirs}: {failure:?}"
            );
            assert_eq!(
                unfinished_update_method(&behind.feature).await,
                Some(left_stopped)
            );
        }
    }

    #[tokio::test]
    async fn a_merge_commit_a_hook_rejects_fails_in_the_hooks_words() {
        let behind = idle();
        let hooks = behind.top.with_file_name("hooks");
        std::fs::create_dir(&hooks).unwrap();
        multishell_test_support::scratch::write_script(
            "echo 'no merges on Fridays' >&2; exit 1",
            &hooks.join("commit-msg"),
        )
        .unwrap();
        git_in(
            &behind.top,
            &["config", "core.hooksPath", hooks.to_str().unwrap()],
        );

        let failure = fetch_then_update(&behind, UpdateMethod::Merge).await;

        assert!(
            matches!(&failure, Err(RequestFailure::Git(refusal))
                if refusal.to_string().contains("no merges on Fridays")),
            "{failure:?}"
        );
    }

    #[tokio::test]
    async fn an_index_locked_before_it_began_is_named_and_nothing_starts() {
        for method in METHODS {
            let behind = idle();
            let before = git_in(&behind.feature, &["rev-parse", "HEAD"]);
            let record = record_directory_from_git_file(&behind.feature).unwrap();
            std::fs::write(record.join("index.lock"), "").unwrap();

            let failure = fetch_then_update(&behind, method).await;

            assert!(
                matches!(&failure, Err(RequestFailure::IndexLocked(words))
                    if words.contains("index.lock")),
                "{failure:?}"
            );
            assert_eq!(git_in(&behind.feature, &["rev-parse", "HEAD"]), before);
            assert_eq!(unfinished_update_method(&behind.feature).await, None);
        }
    }

    #[tokio::test]
    async fn a_merge_begun_with_nothing_merged_in_is_forgotten_and_a_lock_named_by_its_file() {
        let behind = idle();
        let scratch = behind.top.with_file_name("older-git");
        std::fs::create_dir(&scratch).unwrap();
        let like_git_2_39_under_a_lock = logging_git(
            &scratch,
            "if [ \"$1\" = merge ] && [ \"$2\" != --quit ]; then\n\
             \"$GIT\" update-ref ORIG_HEAD HEAD\n\
             \"$GIT\" rev-parse refs/remotes/origin/main > \"$(\"$GIT\" rev-parse --git-dir)/MERGE_HEAD\"\n\
             echo 'error: Unable to write index.' >&2\n\
             exit 1\n\
             fi\n\
             exec \"$GIT\" \"$@\"",
        );
        let update = update(&behind, UpdateMethod::Merge);

        let unlocked = update_from_base(&like_git_2_39_under_a_lock, &update).await;
        assert_eq!(unfinished_update_method(&behind.feature).await, None);
        let record = record_directory_from_git_file(&behind.feature).unwrap();
        let lock = record.join("index.lock");
        std::fs::write(&lock, "").unwrap();
        let locked = update_from_base(&like_git_2_39_under_a_lock, &update).await;

        assert!(
            matches!(&unlocked, Err(RequestFailure::Git(_))),
            "{unlocked:?}"
        );
        let words = format!("error: Unable to write index.\n{}", lock.display());
        assert_eq!(locked, Err(RequestFailure::IndexLocked(words)));
        assert_eq!(unfinished_update_method(&behind.feature).await, None);
    }

    #[tokio::test]
    async fn no_update_autostashes_whatever_the_config_says() {
        for method in METHODS {
            let behind = feature_behind_origin("from main\n", "hello\n");
            git_in(&behind.top, &["config", "rebase.autoStash", "true"]);
            git_in(&behind.top, &["config", "merge.autoStash", "true"]);
            std::fs::write(behind.feature.join("readme.txt"), "dirty\n").unwrap();

            let failure = fetch_then_update(&behind, method).await;

            assert!(failure.is_err(), "{failure:?}");
            let stashed = behind.top.join(".git/refs/stash");
            assert!(!stashed.exists());
            let text = std::fs::read_to_string(behind.feature.join("readme.txt")).unwrap();
            assert_eq!(text, "dirty\n");
        }
    }

    #[tokio::test]
    async fn a_rebase_leaves_the_branches_stacked_on_it_whatever_the_config_says() {
        let behind = idle();
        git_in(&behind.top, &["config", "rebase.updateRefs", "true"]);
        git_in(&behind.feature, &["branch", "feature-part"]);
        let stacked = git_in(&behind.feature, &["rev-parse", "HEAD"]);

        let outcome = fetch_then_update(&behind, UpdateMethod::Rebase).await;

        assert_eq!(outcome, Ok(BaseUpdateOutcome::Updated));
        assert_eq!(
            git_in(&behind.feature, &["rev-parse", "feature-part"]),
            stacked
        );
    }

    #[tokio::test]
    async fn a_merge_commits_with_gits_own_subject_whatever_the_config_says() {
        for (key, value) in [
            ("merge.ff", "only"),
            ("branch.feature.mergeOptions", "--no-commit"),
            ("branch.feature.mergeOptions", "--squash"),
        ] {
            let behind = idle();
            git_in(&behind.top, &["config", key, value]);

            let outcome = fetch_then_update(&behind, UpdateMethod::Merge).await;

            assert_eq!(outcome, Ok(BaseUpdateOutcome::Updated));
            assert!(has_landed(&behind));
            assert_eq!(
                git_in(&behind.feature, &["log", "-1", "--format=%s"]),
                "Merge remote-tracking branch 'origin/main' into feature"
            );
        }
    }

    #[tokio::test]
    async fn a_base_whose_remote_git_no_longer_lists_fails_unfetched() {
        let behind = idle();
        let base_ref = "refs/remotes/old/main";
        git_in(&behind.top, &["update-ref", base_ref, "main"]);

        let failure = fetch_base(&git_for_tests(), &behind.feature, base_ref).await;

        assert_eq!(
            failure,
            Err(RequestFailure::BaseRemoteMissing("old/main".to_owned()))
        );
    }

    #[tokio::test]
    async fn a_local_base_is_taken_as_it_is_with_no_remote_to_fetch() {
        let (_scratch, top) = repository();
        set_identity(&top);
        git_in(&top, &["checkout", "-q", "-b", "feature"]);
        commit_file(&top, "feature.txt", "feature\n");
        git_in(&top, &["checkout", "-q", "main"]);
        commit_file(&top, "landed.txt", "landed\n");
        git_in(&top, &["checkout", "-q", "feature"]);
        let update = BaseUpdate {
            worktree: top.clone(),
            branch: "feature".to_owned(),
            base_ref: "refs/heads/main".to_owned(),
            method: UpdateMethod::Merge,
        };

        assert_eq!(
            fetch_base(&git_for_tests(), &top, &update.base_ref).await,
            Ok(())
        );
        assert_eq!(
            update_from_base(&git_for_tests(), &update).await,
            Ok(BaseUpdateOutcome::Updated)
        );
        assert_eq!(
            git_in(&top, &["log", "-1", "--format=%s"]),
            "Merge branch 'main' into feature"
        );
    }

    #[tokio::test]
    async fn a_merge_stopped_where_refs_are_kept_in_reftable_is_its_own_stop() {
        let behind = conflicting();
        if !keeps_refs_in_reftable(&behind) {
            return;
        }

        let outcome = fetch_then_update(&behind, UpdateMethod::Merge).await;

        assert_eq!(outcome, Ok(stopped_on_the_readme()));
    }
}
