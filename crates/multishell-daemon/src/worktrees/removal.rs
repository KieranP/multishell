//! Taking a worktree away: its directory to the Trash, then git's record;
//! see Docs/design/worktrees/creating-and-removing.md.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

mod submodule_work;

use super::disposal::{NotDisposed, dispose_of};
use crate::git::{
    GitRefusal, list_worktrees, listed_on, output_of, path_lines, record_directory_from_git_file,
    same_place,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeRemoval {
    #[serde(with = "crate::protocol::wire_path")]
    pub project: PathBuf,
    #[serde(with = "crate::protocol::wire_path")]
    pub folder: PathBuf,
    pub moves_to_trash: bool,
    /// `judge_removal` found nothing else in the checkout before the hook ran there.
    pub is_judged: bool,
}

/// What stands at a worktree's path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FoundAtPath {
    Checkout,
    Nothing,
    /// Not the worktree's, so only git's record goes and neither delete hook runs.
    AnotherDirectory,
}

/// Why a worktree was not removed. The app words each, so the message here is
/// for a log.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "snake_case")]
pub enum RemovalRefusal {
    /// git's words, before anything was touched.
    #[error("{0}")]
    Git(String),
    /// Neither the Trash nor a deletion took the directory; `said` is `None`
    /// where the system refused nothing and it is there all the same.
    #[error("{} could not be moved to the Trash or deleted", folder.display())]
    DirectoryKept {
        #[serde(with = "crate::protocol::wire_path")]
        folder: PathBuf,
        said: Option<String>,
    },
    /// The directory has gone, and git would not drop its record.
    #[error("git still lists {}: {said}", folder.display())]
    RecordKept {
        #[serde(with = "crate::protocol::wire_path")]
        folder: PathBuf,
        said: String,
    },
    #[error("{} is not this worktree's checkout", folder.display())]
    NotTheCheckout {
        #[serde(with = "crate::protocol::wire_path")]
        folder: PathBuf,
    },
    #[error("{} holds the worktree {}", folder.display(), inner.display())]
    HoldsWorktree {
        #[serde(with = "crate::protocol::wire_path")]
        folder: PathBuf,
        #[serde(with = "crate::protocol::wire_path")]
        inner: PathBuf,
    },
    #[error("{} holds submodule work no remote has", folder.display())]
    HoldsSubmoduleWork {
        #[serde(with = "crate::protocol::wire_path")]
        folder: PathBuf,
    },
}

impl From<GitRefusal> for RemovalRefusal {
    fn from(refusal: GitRefusal) -> RemovalRefusal {
        RemovalRefusal::Git(refusal.0)
    }
}

/// Asked before the pre-delete hook, which may drop what a refused removal keeps.
pub(crate) async fn judge_removal(
    git: &Path,
    project: &Path,
    folder: &Path,
) -> Result<FoundAtPath, RemovalRefusal> {
    let found = found_at(git, project, folder).await;
    if found == FoundAtPath::Checkout {
        refuse_over_held_work(git, project, folder).await?;
    }
    Ok(found)
}

async fn found_at(git: &Path, project: &Path, folder: &Path) -> FoundAtPath {
    if !is_present(folder).await {
        FoundAtPath::Nothing
    } else if is_checkout(git, project, folder).await {
        FoundAtPath::Checkout
    } else {
        FoundAtPath::AnotherDirectory
    }
}

/// Refused with the worktree still there, or its record alone; else what it
/// found, which a hook may have changed since `judge_removal`.
pub(crate) async fn remove_worktree(
    git: &Path,
    removal: &WorktreeRemoval,
) -> Result<FoundAtPath, RemovalRefusal> {
    let (project, folder) = (&removal.project, &removal.folder);
    let found = found_at(git, project, folder).await;
    if found == FoundAtPath::AnotherDirectory {
        remove_stale_record(git, project, folder).await?;
        return Ok(found);
    }
    if found == FoundAtPath::Checkout {
        if !removal.is_judged {
            refuse_over_held_work(git, project, folder).await?;
        }
        dispose_of(folder, removal.moves_to_trash)
            .await
            .map_err(|failure| RemovalRefusal::DirectoryKept {
                folder: folder.clone(),
                said: match failure {
                    NotDisposed::Refused(error) => Some(error.to_string()),
                    NotDisposed::StillThere => None,
                },
            })?;
    }
    remove_record(git, project, folder)
        .await
        .map_err(|refusal| RemovalRefusal::RecordKept {
            folder: folder.clone(),
            said: refusal.0,
        })?;
    Ok(found)
}

/// One `--force` for a tree git cannot inspect, the second for a lock. Only
/// after the directory has gone: with it there, git would unlink it.
async fn remove_record(git: &Path, project: &Path, folder: &Path) -> Result<(), GitRefusal> {
    let arguments = ["worktree", "remove", "--force", "--force"]
        .map(OsStr::new)
        .into_iter()
        .chain([folder.as_os_str()])
        .collect::<Vec<_>>();
    let Err(refusal) = output_of(git, project, &arguments).await else {
        return Ok(());
    };
    // With the project's `.git` gone, prune would take an enclosing repository's records.
    if listed_on(git, project, folder, None).await.is_none() {
        return Err(refusal);
    }
    output_of(git, project, &["worktree", "prune"]).await?;
    match listed_on(git, project, folder, None).await {
        Some(false) => Ok(()),
        _ => Err(refusal),
    }
}

/// Whether the directory at the path is still the worktree's checkout, its
/// `.git` file naming the record whose `gitdir` names it.
async fn is_checkout(git: &Path, project: &Path, folder: &Path) -> bool {
    let Some(own) = record_naming(git, project, folder).await else {
        return false;
    };
    let folder = folder.to_path_buf();
    tokio::task::spawn_blocking(move || {
        record_directory_from_git_file(&folder).is_some_and(|named| same_place(&own, &named))
    })
    .await
    .unwrap_or(false)
}

/// A record whose path is now another directory: that record alone goes.
async fn remove_stale_record(
    git: &Path,
    project: &Path,
    folder: &Path,
) -> Result<(), RemovalRefusal> {
    let taken = || RemovalRefusal::NotTheCheckout {
        folder: folder.to_path_buf(),
    };
    if is_present(&folder.join(".git")).await {
        return Err(taken());
    }
    let record = record_naming(git, project, folder)
        .await
        .ok_or_else(taken)?;
    let removed = tokio::task::spawn_blocking(move || std::fs::remove_dir_all(record)).await;
    if !matches!(removed, Ok(Ok(()))) {
        return Err(taken());
    }
    match listed_on(git, project, folder, None).await {
        Some(true) => Err(taken()),
        _ => Ok(()),
    }
}

/// The directory under `<common>/worktrees` whose `gitdir` names `folder`.
async fn record_naming(git: &Path, project: &Path, folder: &Path) -> Option<PathBuf> {
    let arguments = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    let output = output_of(git, project, &arguments).await.ok()?;
    let common = path_lines(&output.standard_output).into_iter().next()?;
    let folder = folder.to_path_buf();
    tokio::task::spawn_blocking(move || {
        let entries = std::fs::read_dir(common.join("worktrees")).ok()?;
        entries
            .filter_map(Result::ok)
            .map(|it| it.path())
            .find(|record| {
                let Ok(bytes) = std::fs::read(record.join("gitdir")) else {
                    return false;
                };
                let target = record.join(OsStr::from_bytes(bytes.trim_ascii()));
                target
                    .parent()
                    .is_some_and(|checkout| same_place(checkout, &folder))
            })
    })
    .await
    .ok()
    .flatten()
}

/// Anything at `path`, a link not followed; taken as there where the check
/// itself fails, so nothing is passed over as gone.
async fn is_present(path: &Path) -> bool {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || path.symlink_metadata().is_ok())
        .await
        .unwrap_or(true)
}

/// Another worktree inside this one would go with its directory, and a
/// submodule's unpushed work with the record holding its repository.
async fn refuse_over_held_work(
    git: &Path,
    project: &Path,
    folder: &Path,
) -> Result<(), RemovalRefusal> {
    let worktrees = list_worktrees(git, project).await?;
    let outer = folder.to_path_buf();
    let inner = tokio::task::spawn_blocking(move || {
        let outer = resolved(&outer);
        worktrees.into_iter().map(|it| it.folder).find(|other| {
            let path = resolved(other);
            path != outer && path.starts_with(&outer)
        })
    })
    .await
    .map_err(|error| RemovalRefusal::Git(error.to_string()))?;
    if let Some(inner) = inner {
        return Err(RemovalRefusal::HoldsWorktree {
            folder: folder.to_path_buf(),
            inner,
        });
    }
    if submodule_work::submodules_hold_work(git, folder).await? {
        return Err(RemovalRefusal::HoldsSubmoduleWork {
            folder: folder.to_path_buf(),
        });
    }
    Ok(())
}

fn resolved(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::has_local_branch;
    use crate::git::test_repository::{
        git_for_tests, git_in, logging_git, repository, upstream_at, worktree_with_submodule,
    };

    /// APFS refuses such a name, so only what git is handed can be seen here.
    #[tokio::test]
    async fn a_folder_whose_name_is_not_utf8_reaches_git_byte_for_byte() {
        use std::os::unix::ffi::OsStrExt as _;
        let (scratch, top) = repository();
        let git = logging_git(scratch.path(), "exit 1");
        let mut name = scratch.path().as_os_str().as_bytes().to_vec();
        name.extend_from_slice(b"/feat-\xff");
        let folder = PathBuf::from(std::ffi::OsStr::from_bytes(&name));

        let _refused = remove_worktree(&git, &removal(&top, &folder)).await;

        let calls = std::fs::read(scratch.path().join("calls")).unwrap();
        assert!(calls.windows(name.len()).any(|it| it == name), "{calls:?}");
    }

    fn linked(scratch: &tempfile::TempDir, top: &Path, branch: &str) -> PathBuf {
        let folder = scratch.path().canonicalize().unwrap().join(branch);
        git_in(
            top,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                branch,
                folder.to_str().unwrap(),
            ],
        );
        folder
    }

    fn removal(top: &Path, folder: &Path) -> WorktreeRemoval {
        WorktreeRemoval {
            project: top.to_path_buf(),
            folder: folder.to_path_buf(),
            moves_to_trash: false,
            is_judged: false,
        }
    }

    #[tokio::test]
    async fn a_removed_worktree_leaves_no_directory_or_record_and_keeps_its_branch() {
        let (scratch, top) = repository();
        let folder = linked(&scratch, &top, "feat");
        std::fs::write(folder.join("notes.txt"), "uncommitted").unwrap();
        let git = git_for_tests();

        let outcome = remove_worktree(&git, &removal(&top, &folder)).await;

        assert_eq!(outcome, Ok(FoundAtPath::Checkout));
        assert!(!folder.exists());
        assert_eq!(listed_on(&git, &top, &folder, None).await, Some(false));
        assert_eq!(has_local_branch(&git, &top, "feat").await, Some(true));
    }

    #[tokio::test]
    async fn a_worktree_whose_directory_is_already_gone_loses_its_record() {
        let (scratch, top) = repository();
        let folder = linked(&scratch, &top, "gone");
        std::fs::remove_dir_all(&folder).unwrap();
        let git = git_for_tests();

        let outcome = remove_worktree(&git, &removal(&top, &folder)).await;

        assert_eq!(outcome, Ok(FoundAtPath::Nothing));
        assert_eq!(listed_on(&git, &top, &folder, None).await, Some(false));
    }

    #[tokio::test]
    async fn another_directory_at_the_path_is_left_alone_and_only_the_record_goes() {
        let (scratch, top) = repository();
        let folder = linked(&scratch, &top, "moved");
        std::fs::remove_dir_all(&folder).unwrap();
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("theirs.txt"), "someone else's").unwrap();
        let git = git_for_tests();

        let outcome = remove_worktree(&git, &removal(&top, &folder)).await;

        assert_eq!(outcome, Ok(FoundAtPath::AnotherDirectory));
        assert!(folder.join("theirs.txt").exists());
        assert_eq!(listed_on(&git, &top, &folder, None).await, Some(false));
    }

    #[tokio::test]
    async fn a_path_now_holding_another_repository_is_refused_as_no_checkout_of_this_one() {
        let (scratch, top) = repository();
        let folder = linked(&scratch, &top, "taken");
        std::fs::remove_dir_all(&folder).unwrap();
        std::fs::create_dir_all(folder.join(".git")).unwrap();

        let refusal = remove_worktree(&git_for_tests(), &removal(&top, &folder)).await;

        assert!(folder.join(".git").exists());
        assert_eq!(refusal, Err(RemovalRefusal::NotTheCheckout { folder }));
    }

    #[tokio::test]
    async fn a_worktree_whose_submodule_has_a_commit_on_no_remote_is_refused_and_keeps_it() {
        let (scratch, top) = repository();
        let upstream = scratch.path().join("upstream");
        upstream_at(&upstream);
        let folder = worktree_with_submodule(&top, "sub", &upstream);
        let submodule = folder.join("sub");
        std::fs::write(submodule.join("local.txt"), "local\n").unwrap();
        git_in(&submodule, &["add", "local.txt"]);
        git_in(&submodule, &["commit", "-q", "-m", "local"]);

        let git = git_for_tests();

        let judged = judge_removal(&git, &top, &folder).await.unwrap_err();
        let refusal = remove_worktree(&git, &removal(&top, &folder))
            .await
            .unwrap_err();

        assert_eq!(judged, refusal);
        assert_eq!(refusal, RemovalRefusal::HoldsSubmoduleWork { folder });
        assert!(submodule.join(".git").exists());
        assert_eq!(git_in(&submodule, &["log", "-1", "--format=%s"]), "local");
    }

    #[tokio::test]
    async fn a_worktree_holding_another_is_refused_and_left_whole() {
        let (scratch, top) = repository();
        let outer = linked(&scratch, &top, "outer");
        let inner = outer.join("nested");
        git_in(
            &top,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "inner",
                inner.to_str().unwrap(),
            ],
        );

        let refusal = remove_worktree(&git_for_tests(), &removal(&top, &outer))
            .await
            .unwrap_err();

        assert!(inner.exists());
        let expected = RemovalRefusal::HoldsWorktree {
            folder: outer,
            inner,
        };
        assert_eq!(refusal, expected);
    }
}
