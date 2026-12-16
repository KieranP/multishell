//! `git worktree add`, and putting back what a failed add left; see
//! Docs/design/worktrees/creating-and-removing.md.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use tokio::sync::oneshot;

use crate::git::{
    BranchDeletion, GitRefusal, default_branch, delete_branch, has_local_branch, listed_on, run,
    run_unless_stopped, start_point_ref,
};

/// Past the second the index was written in, which git trusts no stat data from.
const INDEX_SETTLING_MARGIN: Duration = Duration::from_millis(10);

/// Where a new branch starts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartPoint {
    /// The project's default branch, with its setting's override; HEAD where the
    /// repository has none. The new branch tracks it where git's config says to.
    DefaultBranch { override_name: Option<String> },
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
    /// False checks out `branch`, which already exists.
    pub creates_branch: bool,
    pub start_point: StartPoint,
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
    let branch_is_new =
        addition.creates_branch && !has_local_branch(git, project, &addition.branch).await;
    let mut arguments: Vec<OsString> = Vec::new();
    if !run(git, project, &["config", "--get", "checkout.workers"])
        .await
        .is_ok_and(|output| output.succeeded())
    {
        arguments.extend(["-c".into(), "checkout.workers=0".into()]);
    }
    arguments.extend(["worktree".into(), "add".into()]);
    let checked_out = if addition.creates_branch {
        arguments.extend(["-b".into(), addition.branch.clone().into()]);
        match &addition.start_point {
            StartPoint::Named(name) => {
                arguments.push("--no-track".into());
                start_point_ref(git, project, name).await
            }
            StartPoint::DefaultBranch { override_name } => {
                default_branch(git, project, override_name.as_deref())
                    .await
                    .unwrap_or_else(|| "HEAD".to_owned())
            }
        }
    } else {
        addition.branch.clone()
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
    put_back(git, addition, made.from.as_deref(), branch_is_new, listed).await;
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
        take_back_worktree(git, project, &addition.folder).await;
    }
    let listed = listed_on(git, project, &addition.folder, Some(&addition.branch)).await;
    put_back(
        git,
        addition,
        made.from.as_deref(),
        made.branch_is_new,
        listed,
    )
    .await;
}

/// git locks a worktree while it adds it, so a stopped one needs both forces.
async fn take_back_worktree(git: &Path, project: &Path, folder: &Path) {
    if listed_on(git, project, folder, None).await == Some(true) {
        let arguments = ["worktree", "remove", "--force", "--force", "--"]
            .map(OsStr::new)
            .into_iter()
            .chain([folder.as_os_str()]);
        let _ = run(git, project, &arguments.collect::<Vec<_>>()).await;
    }
}

/// The directory an add made, and a branch it made, where git does not list them.
async fn put_back(
    git: &Path,
    addition: &WorktreeAddition,
    made_from: Option<&Path>,
    branch_is_new: bool,
    listed: Option<bool>,
) {
    let anywhere = listed_on(git, &addition.project, &addition.folder, None).await;
    if anywhere == Some(false)
        && let Some(made) = made_from
    {
        let made = made.to_path_buf();
        let _ = tokio::task::spawn_blocking(move || std::fs::remove_dir_all(made)).await;
    }
    if branch_is_new && listed == Some(false) {
        let _ = delete_branch(
            git,
            &addition.project,
            &addition.branch,
            BranchDeletion::Forced,
        )
        .await;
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
            creates_branch: true,
            start_point: StartPoint::DefaultBranch {
                override_name: None,
            },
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
        addition.start_point = start_point;

        add(&git, &addition).await.unwrap();

        git_in(
            &folder,
            &["for-each-ref", "--format=%(upstream)", "refs/heads/feat"],
        )
    }

    #[tokio::test]
    async fn a_branch_started_at_the_default_branchs_remote_copy_tracks_it() {
        let default_branch = StartPoint::DefaultBranch {
            override_name: None,
        };
        let overridden = StartPoint::DefaultBranch {
            override_name: Some("origin/release".to_owned()),
        };

        assert_eq!(
            upstream_of_a_branch_started_at(default_branch).await,
            "refs/remotes/origin/main"
        );
        assert_eq!(
            upstream_of_a_branch_started_at(overridden).await,
            "refs/remotes/origin/release"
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
        existing.creates_branch = false;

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
        bad.start_point = StartPoint::Named("no-such-start".to_owned());
        let git = git_for_tests();

        let refusal = add(&git, &bad).await.unwrap_err();

        assert!(refusal.0.contains("no-such-start"), "{refusal}");
        assert!(!scratch.path().join("deep").exists());
        assert!(!has_local_branch(&git, &top, "bad").await);
    }

    #[tokio::test]
    async fn an_add_in_a_repository_with_no_commits_is_refused_over_head() {
        let scratch = tempfile::tempdir().unwrap();
        let top = scratch.path().canonicalize().unwrap().join("empty");
        std::fs::create_dir(&top).unwrap();
        git_in(&top, &["init", "-q"]);
        let folder = scratch.path().canonicalize().unwrap().join("feat");

        let refusal = add(&git_for_tests(), &addition(&top, &folder, "feat"))
            .await
            .unwrap_err();

        assert!(refusal.0.contains("invalid reference: HEAD"), "{refusal}");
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
        assert!(has_local_branch(&git, &top, "taken").await);
        assert!(!folder.exists());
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
        assert!(!has_local_branch(&git, &top, "feat").await);
        assert!(!scratch.path().join("slow").exists());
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
        assert!(!has_local_branch(&git, &top, "feat").await);
        assert!(!folder.exists());
    }
}
