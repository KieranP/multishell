//! `git worktree add`, and putting back what a failed add left; see
//! Docs/design/worktrees/creating-and-removing.md.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use tokio::sync::oneshot;

use crate::git::{
    BranchDeletion, GitRefusal, delete_branch, has_local_branch, listed_on, listed_where, run,
    run_unless_stopped, start_point_ref,
};

/// Past the second the index was written in, which git trusts no stat data from.
const INDEX_SETTLING_MARGIN: Duration = Duration::from_millis(10);

/// Where a new branch starts, named short: `main`, `origin/main`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartPoint {
    /// The new branch tracks the default one where git's config says to.
    DefaultBranch(String),
    /// Never tracked; see Docs/design/services/branch-matching.md.
    Named(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeAddition {
    #[serde(with = "crate::protocol::wire_path")]
    pub project: PathBuf,
    #[serde(with = "crate::protocol::wire_path")]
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
    let was_listed = listed_on(git, project, &addition.folder, None).await == Some(true);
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
        was_listed,
    };
    let Some(output) = ran else {
        take_back(git, addition, &made).await;
        return Err(AddFailure::Stopped);
    };
    let listed = match output.succeeded() {
        true => Some(true),
        false => listed_on(git, project, &addition.folder, Some(&addition.branch)).await,
    };
    if output.succeeded() || (listed == Some(true) && !was_listed) {
        tokio::select! {
            () = settle_index(git, &addition.folder) => return Ok(()),
            _ = stop => {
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
    /// A worktree listed before git ran was not made by this add.
    was_listed: bool,
}

/// Swift's Cancel took back all a stopped add made, so the name can be tried again.
async fn take_back(git: &Path, addition: &WorktreeAddition, made: &MadeByAdd) {
    let project = &addition.project;
    if !made.was_listed {
        take_back_worktree(git, addition).await;
    }
    let listed = listed_on(git, project, &addition.folder, Some(&addition.branch)).await;
    delete_new_branch(git, addition, made, listed).await;
    if let Some(outermost) = made.from.clone() {
        let folder = addition.folder.clone();
        let removing = move || remove_empty_directories(&folder, &outermost);
        let _ = tokio::task::spawn_blocking(removing).await;
    }
}

/// git locks a worktree while it adds it, so a stopped one needs both forces.
/// One there on another branch is another create's, which beat this add to the path.
async fn take_back_worktree(git: &Path, addition: &WorktreeAddition) {
    let (project, folder) = (&addition.project, &addition.folder);
    let own = addition.branch.clone();
    let is_this_adds = move |branch: Option<&str>| branch.is_none_or(|branch| branch == own);
    if listed_where(git, project, folder, is_this_adds).await == Some(true) {
        let arguments = ["worktree", "remove", "--force", "--force", "--"]
            .map(OsStr::new)
            .into_iter()
            .chain([folder.as_os_str()]);
        let _ = run(git, project, &arguments.collect::<Vec<_>>()).await;
    }
}

/// git makes the branch before it checks the path, and keeps it on refusing.
async fn delete_new_branch(
    git: &Path,
    addition: &WorktreeAddition,
    made: &MadeByAdd,
    listed: Option<bool>,
) {
    if made.branch_is_new && listed == Some(false) {
        let forced = BranchDeletion::Forced;
        let _ = delete_branch(git, &addition.project, &addition.branch, forced).await;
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

/// Written once, a second after the checkout, so the first status read of the
/// new worktree does not rehash every file.
async fn settle_index(git: &Path, folder: &Path) {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let next_second = Duration::from_secs(since_epoch.as_secs() + 1);
    tokio::time::sleep(next_second - since_epoch + INDEX_SETTLING_MARGIN).await;
    let _ = run(git, folder, &["update-index", "-q", "--refresh"]).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repository::{git_for_tests, git_in, logging_git, repository};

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
        let folder = scratch.path().canonicalize().unwrap().join("trees/feat");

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
        let folder = scratch.path().canonicalize().unwrap().join("kept");
        let mut existing = addition(&top, &folder, "kept");
        existing.start_point = None;

        add(&git_for_tests(), &existing).await.unwrap();

        assert_eq!(
            git_in(&folder, &["rev-parse", "--abbrev-ref", "HEAD"]),
            "kept"
        );
    }

    #[tokio::test]
    async fn a_refused_add_leaves_no_folders_or_branch_behind_and_says_why() {
        let (scratch, top) = repository();
        let folder = scratch
            .path()
            .canonicalize()
            .unwrap()
            .join("deep/trees/bad");
        let mut bad = addition(&top, &folder, "bad");
        bad.start_point = Some(StartPoint::Named("no-such-start".to_owned()));
        let git = git_for_tests();

        let refusal = add(&git, &bad).await.unwrap_err();

        assert!(refusal.0.contains("no-such-start"), "{refusal}");
        assert!(!scratch.path().join("deep").exists());
        assert_eq!(has_local_branch(&git, &top, "bad").await, Some(false));
    }

    #[tokio::test]
    async fn an_add_in_a_repository_with_no_commits_is_refused_over_head() {
        let scratch = tempfile::tempdir().unwrap();
        let top = scratch.path().canonicalize().unwrap().join("empty");
        std::fs::create_dir(&top).unwrap();
        git_in(&top, &["init", "-q"]);
        let folder = scratch.path().canonicalize().unwrap().join("feat");

        let mut unborn = addition(&top, &folder, "feat");
        unborn.start_point = Some(StartPoint::Named("HEAD".to_owned()));

        let refusal = add(&git_for_tests(), &unborn).await.unwrap_err();

        let wordings = ["invalid reference: HEAD", "not a valid object name: 'HEAD'"];
        assert!(
            wordings.iter().any(|words| refusal.0.contains(words)),
            "{refusal}"
        );
    }

    #[tokio::test]
    async fn a_branch_that_exists_is_refused_and_kept() {
        let (scratch, top) = repository();
        git_in(&top, &["branch", "taken"]);
        let folder = scratch.path().canonicalize().unwrap().join("taken");
        let git = git_for_tests();

        let refusal = add(&git, &addition(&top, &folder, "taken"))
            .await
            .unwrap_err();

        assert!(refusal.0.contains("already exists"), "{refusal}");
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
        let folder = scratch.path().canonicalize().unwrap().join("feat");
        let git = git_for_tests();
        add(&git, &addition(&top, &folder, "feat")).await.unwrap();

        let again = add(&git, &addition(&top, &folder, "feat")).await;

        assert!(again.is_err(), "{again:?}");
        assert!(folder.join(".git").exists());
        assert_eq!(
            listed_on(&git, &top, &folder, Some("feat")).await,
            Some(true)
        );
    }

    #[tokio::test]
    async fn a_stopped_add_takes_back_the_worktree_folder_and_branch_it_was_making() {
        let (scratch, top) = repository();
        let hook = top.join(".git/hooks/post-checkout");
        std::fs::write(&hook, "#!/bin/sh\nsleep 30\n").unwrap();
        std::fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        let folder = scratch.path().canonicalize().unwrap().join("slow/feat");
        let git = git_for_tests();
        let (stop, stopped) = oneshot::channel();
        let adding = {
            let (git, addition) = (git.clone(), addition(&top, &folder, "feat"));
            tokio::spawn(async move { add_worktree(&git, &addition, stopped).await })
        };
        let listed = async {
            while listed_on(&git, &top, &folder, None).await != Some(true) {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), listed)
            .await
            .unwrap();

        stop.send(()).unwrap();
        let added = tokio::time::timeout(Duration::from_secs(10), adding).await;

        assert_eq!(added.unwrap().unwrap(), Err(AddFailure::Stopped));
        assert_eq!(listed_on(&git, &top, &folder, None).await, Some(false));
        assert_eq!(has_local_branch(&git, &top, "feat").await, Some(false));
        assert!(!scratch.path().join("slow").exists());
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
        let trees = scratch.path().canonicalize().unwrap().join("trees");
        let other = trees.join("other");
        let before = format!("\"$GIT\" worktree add -q -b other '{}'", other.display());
        let git = git_overtaken_by(scratch.path(), &before, "exit 1");

        let refused = add(&git, &addition(&top, &trees.join("feat"), "feat")).await;

        assert!(refused.is_err(), "{refused:?}");
        assert!(other.join(".git").exists());
    }

    async fn stop_once_there(git: &Path, addition: &WorktreeAddition, made: &Path) {
        let (stop, stopped) = oneshot::channel();
        let adding = {
            let (git, addition) = (git.to_path_buf(), addition.clone());
            tokio::spawn(async move { add_worktree(&git, &addition, stopped).await })
        };
        let is_made = async {
            while !made.exists() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), is_made)
            .await
            .unwrap();
        stop.send(()).unwrap();
        let added = tokio::time::timeout(Duration::from_secs(10), adding).await;
        assert_eq!(added.unwrap().unwrap(), Err(AddFailure::Stopped));
    }

    #[tokio::test]
    async fn a_stopped_add_leaves_the_worktree_another_made_in_the_folder_both_found_missing() {
        let (scratch, top) = repository();
        let root = scratch.path().canonicalize().unwrap();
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
        let root = scratch.path().canonicalize().unwrap();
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
            listed_on(&git_for_tests(), &top, &folder, Some("feat-x")).await,
            Some(true)
        );
    }

    #[tokio::test]
    async fn a_stop_while_the_new_index_settles_takes_the_worktree_back() {
        let (scratch, top) = repository();
        let checked_out = scratch.path().join("checked-out");
        let hook = top.join(".git/hooks/post-checkout");
        let script = format!("#!/bin/sh\ntouch '{}'\n", checked_out.display());
        std::fs::write(&hook, script).unwrap();
        std::fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        let folder = scratch.path().canonicalize().unwrap().join("feat");
        let git = git_for_tests();
        let (stop, stopped) = oneshot::channel();
        // The settling waits for the next second: begun just after one turns,
        // it outlasts the checkout and the pause below.
        while SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .subsec_millis()
            > 50
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let adding = {
            let (git, addition) = (git.clone(), addition(&top, &folder, "feat"));
            tokio::spawn(async move { add_worktree(&git, &addition, stopped).await })
        };
        let hook_ran = async {
            while !checked_out.exists() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), hook_ran)
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;

        stop.send(()).unwrap();
        let added = tokio::time::timeout(Duration::from_secs(10), adding).await;

        assert_eq!(added.unwrap().unwrap(), Err(AddFailure::Stopped));
        assert_eq!(listed_on(&git, &top, &folder, None).await, Some(false));
        assert_eq!(has_local_branch(&git, &top, "feat").await, Some(false));
        assert!(!folder.exists());
    }
}
