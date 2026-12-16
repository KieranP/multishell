//! The base's remote fetched, and the merge or rebase itself.

use std::path::Path;

use super::{BaseUpdate, BaseUpdateOutcome};
use crate::git::{
    GitRefusal, LOCAL_PREFIX, REMOTE_PREFIX, UpdateMethod, fetch, held_index_lock, is_stop_from,
    lines, output_of, run_with_variables, uncommitted_changes, unfinished_update,
};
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
    let listed = output_of(git, worktree, &["remote"])
        .await
        .map_err(git_failure)?;
    let remotes = lines(&listed.standard_output);
    let Some(remote) = remote_holding(short_name, &remotes) else {
        return Err(RequestFailure::BaseRemoteMissing(short_name.to_owned()));
    };
    Ok(fetch(git, worktree, Some(remote)).await?)
}

/// The longest, as a remote's name may hold a slash: `team/fork` beside `team`.
fn remote_holding<'a>(short_name: &str, remotes: &'a [String]) -> Option<&'a str> {
    remotes
        .iter()
        .map(String::as_str)
        .filter(|remote| {
            short_name
                .strip_prefix(remote)
                .is_some_and(|rest| rest.starts_with('/'))
        })
        .max_by_key(|remote| remote.len())
}

pub(crate) async fn update_from_base(
    git: &Path,
    update: &BaseUpdate,
) -> Result<BaseUpdateOutcome, RequestFailure> {
    let worktree = &update.worktree;
    let start = starting_point(git, update).await;
    let arguments = update_arguments(update);
    let output = run_with_variables(git, worktree, &arguments, &NO_EDITOR)
        .await
        .map_err(|error| git_failure(GitRefusal::unstarted(&error)))?;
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
        _ => Err(git_failure(refusal)),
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
        None => (
            "branch",
            base_ref.strip_prefix(LOCAL_PREFIX).unwrap_or(base_ref),
        ),
    };
    format!("Merge {kind} '{short_name}' into {branch}")
}

/// The commits HEAD and the base are at; `None` where git could not say.
async fn starting_point(git: &Path, update: &BaseUpdate) -> Option<(String, String)> {
    let arguments = ["rev-parse", "HEAD", &update.base_ref];
    let read = output_of(git, &update.worktree, &arguments).await.ok()?;
    let mut commits = lines(&read.standard_output).into_iter();
    Some((commits.next()?, commits.next()?))
}

/// With no starting point read, any stop of its kind is taken as its own.
async fn is_own_stop(git: &Path, update: &BaseUpdate, start: Option<(String, String)>) -> bool {
    if unfinished_update(&update.worktree).await != Some(update.method) {
        return false;
    }
    match start {
        Some((head, tip)) => is_stop_from(git, &update.worktree, update.method, &head, &tip).await,
        None => true,
    }
}

/// Each once: git lists a path at every stage it has. `ls-files` writes no index.
pub(super) async fn conflicted_paths(
    git: &Path,
    worktree: &Path,
) -> Result<Vec<String>, GitRefusal> {
    let listed = output_of(git, worktree, &["ls-files", "--unmerged", "-z"]).await?;
    let mut paths: Vec<String> = String::from_utf8_lossy(&listed.standard_output)
        .split('\0')
        .filter_map(|record| record.split_once('\t'))
        .map(|(_, path)| path.to_owned())
        .collect();
    paths.dedup();
    Ok(paths)
}

/// By the lock file's name, as git's sentence around it may be translated, or
/// by the file itself, which git 2.39's merge does not name.
pub(super) async fn locked_or_refused(refusal: GitRefusal, worktree: &Path) -> RequestFailure {
    if refusal.0.contains("index.lock") {
        return RequestFailure::IndexLocked(refusal.0);
    }
    match held_index_lock(worktree).await {
        Some(lock) => RequestFailure::IndexLocked(format!("{}\n{}", refusal.0, lock.display())),
        None => git_failure(refusal),
    }
}

pub(super) fn git_failure(refusal: GitRefusal) -> RequestFailure {
    RequestFailure::Git(refusal.0)
}

#[cfg(test)]
mod tests {
    use super::super::tests::{
        Behind, commit_file, conflicting, feature_behind_origin, set_identity, update,
    };
    use super::*;
    use crate::git::record_directory_from_git_file;
    use crate::git::test_repository::{git_for_tests, git_in, logging_git, repository, try_git};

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
            assert_eq!(unfinished_update(&behind.feature).await, None);
        }
    }

    #[tokio::test]
    async fn a_conflict_stops_the_update_and_leaves_it_in_progress() {
        for method in METHODS {
            let behind = conflicting();

            let outcome = fetch_then_update(&behind, method).await;

            assert_eq!(outcome, Ok(stopped_on_the_readme()));
            assert_eq!(unfinished_update(&behind.feature).await, Some(method));
        }
    }

    #[tokio::test]
    async fn a_stop_somebody_else_began_just_before_is_gits_failure_not_its_conflicts() {
        for method in METHODS {
            let behind = conflicting();
            let scratch = behind.top.with_file_name("racing");
            std::fs::create_dir(&scratch).unwrap();
            let word = method.subcommand();
            let racing = logging_git(
                &scratch,
                &format!(
                    "[ \"$1\" = {word} ] && \"$GIT\" {word} main >/dev/null 2>&1\n\
                     exec \"$GIT\" \"$@\""
                ),
            );

            let failure = update_from_base(&racing, &update(&behind, method)).await;

            assert!(
                matches!(failure, Err(RequestFailure::Git(_))),
                "{failure:?}"
            );
            assert_eq!(unfinished_update(&behind.feature).await, Some(method));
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
            matches!(&failure, Err(RequestFailure::Git(words))
                if words.contains("no merges on Fridays")),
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
            assert_eq!(unfinished_update(&behind.feature).await, None);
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
        assert_eq!(unfinished_update(&behind.feature).await, None);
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
        assert_eq!(unfinished_update(&behind.feature).await, None);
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
        try_git(
            &behind.top,
            &["worktree", "remove", "--force", "../feature"],
        );
        try_git(&behind.top, &["refs", "migrate", "--ref-format=reftable"]);
        if !behind.top.join(".git/reftable").exists() {
            return;
        }
        let folder = behind.feature.to_str().unwrap();
        git_in(&behind.top, &["worktree", "add", "-q", folder, "feature"]);

        let outcome = fetch_then_update(&behind, UpdateMethod::Merge).await;

        assert_eq!(outcome, Ok(stopped_on_the_readme()));
    }

    #[test]
    fn the_longest_remote_a_base_starts_with_holds_it() {
        let remotes = ["team".to_owned(), "team/fork".to_owned()];

        assert_eq!(
            remote_holding("team/fork/main", &remotes),
            Some("team/fork")
        );
        assert_eq!(remote_holding("team/main", &remotes), Some("team"));
        assert_eq!(remote_holding("teamwork/main", &remotes), None);
    }
}
