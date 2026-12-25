//! `git worktree add`, and putting back what a failed add left; see
//! docs/design/worktrees/creating.md.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use multishell_core::process_log::log_error;
use serde::{Deserialize, Serialize};

use multishell_git::{
    BranchDeletion, GitRefusal, common_git_directory, delete_branch, has_local_branch, is_listed,
    listed_on, listed_where, run, run_unless_stopped, start_point_ref,
};
use multishell_subprocess::process_group::KILL_AFTER_HANG_UP;
use multishell_subprocess::running_program::stop_sent;
use tokio::sync::oneshot;

use super::force_remove;
use super::index_settling::settle_index;
use crate::blocking_work::on_blocking_thread;

/// Past the kill of every process of a stopped git, so a lock still there is nobody's.
const STALE_LOCK_WAIT: Duration = KILL_AFTER_HANG_UP.saturating_add(Duration::from_millis(500));
const LOCK_LOOK_INTERVAL: Duration = Duration::from_millis(50);

/// Where a new branch starts, named short: `main`, `origin/main`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartPoint {
    /// The new branch tracks the default one where git's config says to.
    DefaultBranch(String),
    /// Never tracked; see docs/design/services/branch-matching.md.
    Named(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeAddition {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub project: PathBuf,
    #[serde(with = "multishell_core::shared::wire_path")]
    pub folder: PathBuf,
    pub branch: String,
    /// `None` checks out `branch`, which already exists.
    pub start_point: Option<StartPoint>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AddFailure {
    Refused(GitRefusal),
    /// The user's Cancel, everything the add had made taken back.
    Stopped,
}

pub(crate) async fn add_worktree(
    git: &Path,
    addition: &WorktreeAddition,
    mut stop: oneshot::Receiver<()>,
) -> Result<(), AddFailure> {
    let project = &addition.project;
    let made_from = highest_missing_ancestor(&addition.folder);
    let worktree_is_new = is_listed(git, project, &addition.folder).await == Some(false);
    let branch_is_new = addition.start_point.is_some()
        && has_local_branch(git, project, &addition.branch).await == Some(false);
    let mut arguments: Vec<OsString> = Vec::new();
    if !run(git, project, &["config", "--get", "checkout.workers"])
        .await
        .is_ok_and(|output| output.succeeded())
    {
        arguments.extend(["-c".into(), "checkout.workers=0".into()]);
    }
    arguments.extend(["worktree".into(), "add".into()]);
    let checked_out = match &addition.start_point {
        None => addition.branch.clone(),
        Some(start_point) => {
            arguments.extend(["-b".into(), addition.branch.clone().into()]);
            let name = match start_point {
                StartPoint::DefaultBranch(name) => name,
                StartPoint::Named(name) => {
                    arguments.push("--no-track".into());
                    name
                }
            };
            start_point_ref(git, project, name).await
        }
    };
    arguments.extend([
        "--".into(),
        addition.folder.clone().into_os_string(),
        checked_out.into(),
    ]);
    let ran = run_unless_stopped(git, project, &arguments, &mut stop)
        .await
        .map_err(|error| AddFailure::Refused(GitRefusal::unstarted(&error)))?;
    let made = MadeByAdd {
        from: made_from,
        branch_is_new,
        worktree_is_new,
    };
    let Some(output) = ran else {
        take_back(git, addition, &made).await;
        return Err(AddFailure::Stopped);
    };
    let listed = match output.succeeded() {
        true => Some(true),
        false => listed_on(git, project, &addition.folder, &addition.branch).await,
    };
    if output.succeeded() || (listed == Some(true) && worktree_is_new) {
        tokio::select! {
            () = settle_index(git, &addition.folder) => return Ok(()),
            () = stop_sent(&mut stop) => {
                take_back(git, addition, &made).await;
                return Err(AddFailure::Stopped);
            }
        }
    }
    delete_new_branch(git, addition, &made, listed).await;
    Err(AddFailure::Refused(GitRefusal::of(&output, &arguments)))
}

/// What an add may have made, for undoing it.
struct MadeByAdd {
    /// The outermost directory that was missing before git ran.
    from: Option<PathBuf>,
    branch_is_new: bool,
    /// git said it had none there before. Where it could not say, one there may
    /// be the user's, with work in it.
    worktree_is_new: bool,
}

/// All a stopped add made goes, so the name can be tried again.
async fn take_back(git: &Path, addition: &WorktreeAddition, made: &MadeByAdd) {
    let project = &addition.project;
    if made.worktree_is_new {
        take_back_worktree(git, addition).await;
    }
    let listed = listed_on(git, project, &addition.folder, &addition.branch).await;
    if made.branch_is_new && listed == Some(false) {
        clear_lock_of_stopped_git(git, addition).await;
    }
    delete_new_branch(git, addition, made, listed).await;
    if let Some(outermost) = made.from.clone() {
        let folder = addition.folder.clone();
        let removing = move || remove_empty_directories(&folder, &outermost);
        let _shutting_down = on_blocking_thread(removing).await;
    }
}

/// git locks a worktree while it adds it, so a stopped one needs both forces.
/// One there on another branch is another create's, which beat this add to the path.
async fn take_back_worktree(git: &Path, addition: &WorktreeAddition) {
    let (project, folder) = (&addition.project, &addition.folder);
    let own = addition.branch.clone();
    let is_this_adds = move |branch: Option<&str>| branch.is_none_or(|branch| branch == own);
    if listed_where(git, project, folder, is_this_adds).await == Some(true)
        && let Err(refusal) = force_remove(git, project, folder).await
    {
        log_error("removing the worktree a stopped add left", &refusal);
    }
}

/// The checkout a stopped git began can die holding its branch's lock, which then refuses
/// the branch's deletion for good. The branch is this add's own, so no one else writes it.
async fn clear_lock_of_stopped_git(git: &Path, addition: &WorktreeAddition) {
    let Ok(common) = common_git_directory(git, &addition.project).await else {
        return;
    };
    let lock = common
        .join("refs/heads")
        .join(format!("{}.lock", addition.branch));
    let let_go_by = tokio::time::Instant::now() + STALE_LOCK_WAIT;
    while lock.exists() {
        if tokio::time::Instant::now() >= let_go_by {
            if let Err(error) = std::fs::remove_file(&lock) {
                log_error("removing the lock a stopped add left", &error);
            }
            return;
        }
        tokio::time::sleep(LOCK_LOOK_INTERVAL).await;
    }
}

/// git makes the branch before it checks the path, and keeps it on refusing.
async fn delete_new_branch(
    git: &Path,
    addition: &WorktreeAddition,
    made: &MadeByAdd,
    listed: Option<bool>,
) {
    if !made.branch_is_new || listed != Some(false) {
        return;
    }
    let forced = BranchDeletion::Forced;
    if let Err(refusal) = delete_branch(git, &addition.project, &addition.branch, forced).await {
        log_error("deleting the branch of an add that failed", &refusal);
    }
}

/// Each directory from `folder` up to `outermost` holding nothing, another
/// create having perhaps checked out beside this one since.
fn remove_empty_directories(folder: &Path, outermost: &Path) {
    for directory in folder.ancestors() {
        let is_gone =
            std::fs::remove_dir(directory).is_ok() || directory.symlink_metadata().is_err();
        if !is_gone || directory == outermost {
            return;
        }
    }
}

/// The outermost directory of `folder`'s path that does not exist yet.
fn highest_missing_ancestor(folder: &Path) -> Option<PathBuf> {
    let mut missing = None;
    for ancestor in folder.ancestors() {
        if ancestor.symlink_metadata().is_ok() {
            break;
        }
        missing = Some(ancestor.to_path_buf());
    }
    missing
}

#[cfg(test)]
mod tests {
    use multishell_git::test_repository::{
        git_for_tests, git_in, logged_calls, logging_git, repository,
    };
    use multishell_test_support::scratch::{scratch_dir, write_script};
    use multishell_test_support::wait::poll_until_async;

    use super::*;

    async fn add(git: &Path, addition: &WorktreeAddition) -> Result<(), GitRefusal> {
        let (stop, stopped) = oneshot::channel();
        let added = add_worktree(git, addition, stopped).await;
        drop(stop);
        match added {
            Ok(()) => Ok(()),
            Err(AddFailure::Refused(refusal)) => Err(refusal),
            Err(AddFailure::Stopped) => panic!("stopped with no stop sent"),
        }
    }

    fn addition(project: &Path, folder: &Path, branch: &str) -> WorktreeAddition {
        WorktreeAddition {
            project: project.to_path_buf(),
            folder: folder.to_path_buf(),
            branch: branch.to_owned(),
            start_point: Some(StartPoint::DefaultBranch("main".to_owned())),
        }
    }

    /// APFS refuses such a name, so only what git is handed can be seen here.
    #[tokio::test]
    async fn a_folder_whose_name_is_not_utf8_reaches_git_byte_for_byte() {
        use std::os::unix::ffi::OsStrExt as _;
        let (scratch, top) = repository();
        let git = logging_git(scratch.path(), "exit 1");
        let mut name = scratch.path().as_os_str().as_bytes().to_vec();
        name.extend_from_slice(b"/feat-\xff");
        let folder = PathBuf::from(std::ffi::OsStr::from_bytes(&name));

        let _refused = add(&git, &addition(&top, &folder, "feat")).await;

        let calls = std::fs::read(scratch.path().join("calls")).unwrap();
        assert!(calls.windows(name.len()).any(|it| it == name), "{calls:?}");
    }

    #[tokio::test]
    async fn a_new_branch_is_made_at_the_default_branch_in_a_folder_of_its_own() {
        let (scratch, top) = repository();
        git_in(&top, &["checkout", "-q", "-b", "elsewhere"]);
        git_in(&top, &["commit", "-q", "--allow-empty", "-m", "off main"]);
        let folder = scratch.path().join("trees/feat");

        add(&git_for_tests(), &addition(&top, &folder, "feat"))
            .await
            .unwrap();

        assert_eq!(
            git_in(&folder, &["rev-parse", "--abbrev-ref", "HEAD"]),
            "feat"
        );
        assert_eq!(
            git_in(&folder, &["rev-parse", "HEAD"]),
            git_in(&top, &["rev-parse", "main"])
        );
        assert_eq!(
            git_in(
                &folder,
                &["for-each-ref", "--format=%(upstream)", "refs/heads/feat"]
            ),
            ""
        );
    }

    /// A clone of a repository with `main` and `release`, and the upstream its
    /// worktree for a new branch `feat` is left with.
    async fn upstream_of_a_branch_started_at(start_point: StartPoint) -> String {
        let (scratch, origin) = repository();
        git_in(&origin, &["branch", "release"]);
        let top = origin.with_file_name("clone");
        git_in(&origin, &["clone", "-q", ".", top.to_str().unwrap()]);
        let git = logging_git(
            scratch.path(),
            "GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 exec \"$GIT\" \"$@\"",
        );
        let folder = top.with_file_name("feat");
        let mut addition = addition(&top, &folder, "feat");
        addition.start_point = Some(start_point);

        add(&git, &addition).await.unwrap();

        git_in(
            &folder,
            &["for-each-ref", "--format=%(upstream)", "refs/heads/feat"],
        )
    }

    #[tokio::test]
    async fn a_branch_started_at_the_default_branchs_remote_copy_tracks_it() {
        let default_branch = StartPoint::DefaultBranch("origin/main".to_owned());

        assert_eq!(
            upstream_of_a_branch_started_at(default_branch).await,
            "refs/remotes/origin/main"
        );
    }

    #[tokio::test]
    async fn a_branch_started_at_another_remote_branch_tracks_nothing() {
        let release = StartPoint::Named("origin/release".to_owned());

        assert_eq!(upstream_of_a_branch_started_at(release).await, "");
    }

    #[tokio::test]
    async fn an_existing_branch_is_checked_out_rather_than_made() {
        let (scratch, top) = repository();
        git_in(&top, &["branch", "kept"]);
        let folder = scratch.path().join("kept");
        let mut existing = addition(&top, &folder, "kept");
        existing.start_point = None;

        add(&git_for_tests(), &existing).await.unwrap();

        assert_eq!(
            git_in(&folder, &["rev-parse", "--abbrev-ref", "HEAD"]),
            "kept"
        );
    }

    #[tokio::test]
    async fn a_branch_checked_out_elsewhere_is_refused_and_kept_with_no_folder_made() {
        let (scratch, top) = repository();
        let folder = scratch.path().join("again");
        let mut existing = addition(&top, &folder, "main");
        existing.start_point = None;
        let git = git_for_tests();

        let refused = add(&git, &existing).await;

        assert!(refused.is_err(), "{refused:?}");
        assert!(!folder.exists());
        assert_eq!(has_local_branch(&git, &top, "main").await, Some(true));
    }

    #[tokio::test]
    async fn a_refused_add_leaves_no_folders_or_branch_behind_and_says_why() {
        for start_point in ["no-such-start", "--lock"] {
            let (scratch, top) = repository();
            let folder = scratch.path().join("deep/trees/bad");
            let mut bad = addition(&top, &folder, "bad");
            bad.start_point = Some(StartPoint::Named(start_point.to_owned()));
            let git = git_for_tests();

            let refusal = add(&git, &bad).await.unwrap_err();

            let named = start_point.trim_start_matches('-');
            assert!(refusal.to_string().contains(named), "{refusal}");
            assert!(!scratch.path().join("deep").exists());
            assert_eq!(has_local_branch(&git, &top, "bad").await, Some(false));
        }
    }

    #[tokio::test]
    async fn an_add_into_a_folder_in_use_is_refused_with_its_files_kept_and_the_new_branch_gone() {
        let (_scratch, top) = repository();
        let folder = top.with_file_name("feat");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("notes.txt"), "work").unwrap();
        let git = git_for_tests();

        let refusal = add(&git, &addition(&top, &folder, "feat"))
            .await
            .unwrap_err();

        assert!(refusal.to_string().contains("already exists"), "{refusal}");
        assert!(folder.join("notes.txt").exists());
        assert_eq!(has_local_branch(&git, &top, "feat").await, Some(false));
    }

    #[tokio::test]
    async fn a_worktree_whose_post_checkout_hook_fails_is_still_made() {
        let (_scratch, top) = repository();
        let hook = top.join(".git/hooks/post-checkout");
        write_script("exit 3", &hook).unwrap();
        let folder = top.with_file_name("feat");
        let git = git_for_tests();

        let added = add(&git, &addition(&top, &folder, "feat")).await;

        assert_eq!(added, Ok(()));
        assert_eq!(listed_on(&git, &top, &folder, "feat").await, Some(true));
    }

    #[tokio::test]
    async fn an_add_uses_every_core_unless_told_how_many_and_ends_by_refreshing_the_index() {
        for (workers, passes_a_count) in [(None, true), (Some("3"), false)] {
            let (scratch, top) = repository();
            if let Some(workers) = workers {
                git_in(&top, &["config", "checkout.workers", workers]);
            }
            let git = logging_git(
                scratch.path(),
                "GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 exec \"$GIT\" \"$@\"",
            );

            add(&git, &addition(&top, &top.with_file_name("feat"), "feat"))
                .await
                .unwrap();

            let calls = logged_calls(scratch.path());
            let adding = calls.iter().find(|it| it.contains("worktree add")).unwrap();
            assert_eq!(adding.contains("checkout.workers=0"), passes_a_count);
            let last = calls.last().unwrap();
            assert!(last.contains("update-index -q --refresh"), "{last}");
        }
    }

    #[tokio::test]
    async fn an_add_in_a_repository_with_no_commits_is_refused_over_head() {
        let scratch = scratch_dir("unborn");
        let top = scratch.path().join("empty");
        std::fs::create_dir(&top).unwrap();
        git_in(&top, &["init", "-q"]);
        let folder = scratch.path().join("feat");

        let mut unborn = addition(&top, &folder, "feat");
        unborn.start_point = Some(StartPoint::Named("HEAD".to_owned()));

        let refusal = add(&git_for_tests(), &unborn).await.unwrap_err();

        let wordings = ["invalid reference: HEAD", "not a valid object name: 'HEAD'"];
        assert!(
            wordings
                .iter()
                .any(|words| refusal.to_string().contains(words)),
            "{refusal}"
        );
    }

    #[tokio::test]
    async fn a_branch_that_exists_is_refused_and_kept() {
        let (scratch, top) = repository();
        git_in(&top, &["branch", "taken"]);
        let folder = scratch.path().join("taken");
        let git = git_for_tests();

        let refusal = add(&git, &addition(&top, &folder, "taken"))
            .await
            .unwrap_err();

        assert!(refusal.to_string().contains("already exists"), "{refusal}");
        assert_eq!(has_local_branch(&git, &top, "taken").await, Some(true));
        assert!(!folder.exists());
    }

    #[tokio::test]
    async fn a_branch_git_could_not_say_was_there_is_kept_by_a_refused_add() {
        let (scratch, top) = repository();
        git_in(&top, &["branch", "taken"]);
        let body = "case \"$*\" in *'rev-parse --verify'*) exit 128;; esac\nexec \"$GIT\" \"$@\"";
        let git = logging_git(scratch.path(), body);

        let refused = add(&git, &addition(&top, &top.with_file_name("taken"), "taken")).await;

        assert!(refused.is_err(), "{refused:?}");
        assert_eq!(
            git_in(
                &top,
                &["branch", "--format=%(refname:short)", "--list", "taken"]
            ),
            "taken"
        );
    }

    #[tokio::test]
    async fn adding_a_worktree_that_is_already_there_is_refused_and_leaves_it_whole() {
        let (scratch, top) = repository();
        let folder = scratch.path().join("feat");
        let git = git_for_tests();
        add(&git, &addition(&top, &folder, "feat")).await.unwrap();

        let again = add(&git, &addition(&top, &folder, "feat")).await;

        assert!(again.is_err(), "{again:?}");
        assert!(folder.join(".git").exists());
        assert_eq!(listed_on(&git, &top, &folder, "feat").await, Some(true));
    }

    #[tokio::test]
    async fn a_stopped_add_takes_back_the_worktree_folder_and_branch_it_was_making() {
        let (scratch, top) = repository();
        let root = scratch.path();
        let (folder, ready) = (root.join("slow/feat"), root.join("ready"));
        let hook = top.join(".git/hooks/post-checkout");
        let script = format!("touch '{}'\nsleep 30", ready.display());
        write_script(&script, &hook).unwrap();
        let git = git_for_tests();

        stop_once_there(&git, &addition(&top, &folder, "feat"), &ready).await;

        assert_eq!(is_listed(&git, &top, &folder).await, Some(false));
        assert_eq!(has_local_branch(&git, &top, "feat").await, Some(false));
        assert!(!root.join("slow").exists());
    }

    /// A git whose `worktree add` first runs `before`, another create's work.
    fn git_overtaken_by(scratch: &Path, before: &str, then: &str) -> PathBuf {
        let body = format!(
            "case \"$*\" in *'worktree add'*) {before}; {then};; esac\nexec \"$GIT\" \"$@\""
        );
        logging_git(scratch, &body)
    }

    #[tokio::test]
    async fn a_refused_add_leaves_the_worktree_another_made_in_the_folder_both_found_missing() {
        let (scratch, top) = repository();
        let trees = scratch.path().join("trees");
        let other = trees.join("other");
        let before = format!("\"$GIT\" worktree add -q -b other '{}'", other.display());
        let git = git_overtaken_by(scratch.path(), &before, "exit 1");

        let refused = add(&git, &addition(&top, &trees.join("feat"), "feat")).await;

        assert!(refused.is_err(), "{refused:?}");
        assert!(other.join(".git").exists());
    }

    #[tokio::test]
    async fn a_stopped_add_deletes_its_branch_though_the_git_it_ended_left_the_branch_locked() {
        let (scratch, top) = repository();
        let root = scratch.path();
        let (folder, ready) = (root.join("trees/feat"), root.join("ready"));
        let lock = top.join(".git/refs/heads/feat.lock");
        let before = format!(
            "\"$GIT\" branch feat; touch '{}' '{}'",
            lock.display(),
            ready.display()
        );
        let git = git_overtaken_by(scratch.path(), &before, "exec sleep 30");

        stop_once_there(&git, &addition(&top, &folder, "feat"), &ready).await;

        let git = git_for_tests();
        assert_eq!(has_local_branch(&git, &top, "feat").await, Some(false));
        assert!(!lock.exists());
    }

    async fn stop_once_there(git: &Path, addition: &WorktreeAddition, made: &Path) {
        let (stop, stopped) = oneshot::channel();
        let adding = {
            let (git, addition) = (git.to_path_buf(), addition.clone());
            tokio::spawn(async move { add_worktree(&git, &addition, stopped).await })
        };
        assert!(poll_until_async(Duration::from_secs(10), || made.exists()).await);
        stop.send(()).unwrap();
        let added = tokio::time::timeout(Duration::from_secs(10), adding).await;
        assert_eq!(added.unwrap().unwrap(), Err(AddFailure::Stopped));
    }

    #[tokio::test]
    async fn a_stopped_add_leaves_the_worktree_another_made_in_the_folder_both_found_missing() {
        let (scratch, top) = repository();
        let root = scratch.path();
        let (trees, ready) = (root.join("trees"), root.join("ready"));
        let other = trees.join("other");
        let before = format!(
            "\"$GIT\" worktree add -q -b other '{}'; touch '{}'",
            other.display(),
            ready.display()
        );
        let git = git_overtaken_by(scratch.path(), &before, "exec sleep 30");

        stop_once_there(&git, &addition(&top, &trees.join("feat"), "feat"), &ready).await;

        assert!(other.join(".git").exists());
    }

    #[tokio::test]
    async fn a_stopped_add_leaves_the_worktree_another_made_at_its_own_path_on_another_branch() {
        let (scratch, top) = repository();
        let root = scratch.path();
        let (folder, ready) = (root.join("trees/feat-x"), root.join("ready"));
        let before = format!(
            "\"$GIT\" worktree add -q -b feat-x '{0}'; echo work > '{0}/notes.txt'; touch '{1}'",
            folder.display(),
            ready.display()
        );
        let git = git_overtaken_by(scratch.path(), &before, "exec sleep 30");

        stop_once_there(&git, &addition(&top, &folder, "feat/x"), &ready).await;

        assert!(folder.join("notes.txt").exists());
        assert_eq!(
            listed_on(&git_for_tests(), &top, &folder, "feat-x").await,
            Some(true)
        );
    }

    #[tokio::test]
    async fn a_stopped_add_that_filled_an_empty_folder_already_there_is_taken_back() {
        let (scratch, top) = repository();
        let (folder, ready) = (top.with_file_name("feat"), top.with_file_name("ready"));
        std::fs::create_dir(&folder).unwrap();
        let before = format!(
            "\"$GIT\" worktree add -q -b feat '{}'; touch '{}'",
            folder.display(),
            ready.display()
        );
        let git = git_overtaken_by(scratch.path(), &before, "exec sleep 30");

        stop_once_there(&git, &addition(&top, &folder, "feat"), &ready).await;

        let git = git_for_tests();
        assert_eq!(is_listed(&git, &top, &folder).await, Some(false));
        assert_eq!(has_local_branch(&git, &top, "feat").await, Some(false));
    }

    #[tokio::test]
    async fn a_stopped_add_removes_nothing_where_git_could_not_say_what_was_listed() {
        let elsewhere = "printf 'worktree /elsewhere\\0HEAD 1\\0\\0'; exit 0";
        for no_answer in ["exit 128", "exit 0", elsewhere] {
            leaves_a_worktree_there_after(no_answer).await;
        }
    }

    async fn leaves_a_worktree_there_after(first_listing: &str) {
        let (scratch, top) = repository();
        let root = scratch.path();
        let (folder, asked, ready) = (root.join("feat"), root.join("asked"), root.join("ready"));
        let path = folder.to_str().unwrap();
        git_in(&top, &["worktree", "add", "-q", "-b", "feat", path]);
        std::fs::write(folder.join("notes.txt"), "work").unwrap();
        let body = format!(
            "case \"$*\" in\n\
             *'worktree list'*) [ -e '{0}' ] || {{ touch '{0}'; {first_listing}; }};;\n\
             *'worktree add'*) touch '{1}'; exec sleep 30;;\n\
             esac\nexec \"$GIT\" \"$@\"",
            asked.display(),
            ready.display()
        );
        let git = logging_git(scratch.path(), &body);

        stop_once_there(&git, &addition(&top, &folder, "feat"), &ready).await;

        assert!(folder.join("notes.txt").exists(), "{first_listing}");
        assert_eq!(
            listed_on(&git_for_tests(), &top, &folder, "feat").await,
            Some(true)
        );
    }

    #[tokio::test]
    async fn a_stop_while_the_new_index_settles_takes_the_worktree_back() {
        let (scratch, top) = repository();
        let folder = scratch.path().join("feat");
        let ready = scratch.path().join("settling");
        let body = format!(
            "case \"$*\" in *update-index*) touch '{}'; exec sleep 30;; esac\nexec \"$GIT\" \"$@\"",
            ready.display()
        );
        let git = logging_git(scratch.path(), &body);

        stop_once_there(&git, &addition(&top, &folder, "feat"), &ready).await;

        assert_eq!(is_listed(&git, &top, &folder).await, Some(false));
        assert_eq!(has_local_branch(&git, &top, "feat").await, Some(false));
        assert!(!folder.exists());
    }
}
