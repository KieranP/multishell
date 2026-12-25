//! Taking a worktree away: its directory to the Trash, then git's record;
//! see docs/design/worktrees/removing.md.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};

use multishell_core::on_disk::is_entry_known_absent;
use multishell_core::shared::system_words::system_sentence;
use serde::{Deserialize, Serialize};

use multishell_git::{
    GitRefusal, common_git_directory, is_listed, list_worktrees, output_of,
    record_directory_from_git_file, same_place, submodules_hold_work,
};

use super::disposal::{NotDisposed, dispose_of};
use super::force_remove;
use crate::blocking_work::on_blocking_thread;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeRemoval {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub project: PathBuf,
    #[serde(with = "multishell_core::shared::wire_path")]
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
    /// Before anything was touched.
    #[error(transparent)]
    Git(#[from] GitRefusal),
    /// Neither the Trash nor a deletion took the directory; `said` is `None`
    /// where the system refused nothing and it is there all the same.
    #[error("{} could not be moved to the Trash or deleted", folder.display())]
    DirectoryKept {
        #[serde(with = "multishell_core::shared::wire_path")]
        folder: PathBuf,
        said: Option<String>,
    },
    /// The directory has gone, and git would not drop its record.
    #[error("git still lists {}: {refusal}", folder.display())]
    RecordKept {
        #[serde(with = "multishell_core::shared::wire_path")]
        folder: PathBuf,
        refusal: GitRefusal,
    },
    /// Its path holds another directory, and the system would not delete the record.
    #[error("{} could not be deleted: {said}", record.display())]
    StaleRecordKept {
        #[serde(with = "multishell_core::shared::wire_path")]
        record: PathBuf,
        said: String,
    },
    #[error("{} is not this worktree's checkout", folder.display())]
    NotTheCheckout {
        #[serde(with = "multishell_core::shared::wire_path")]
        folder: PathBuf,
    },
    #[error("{} holds the worktree {}", folder.display(), inner.display())]
    HoldsWorktree {
        #[serde(with = "multishell_core::shared::wire_path")]
        folder: PathBuf,
        #[serde(with = "multishell_core::shared::wire_path")]
        inner: PathBuf,
    },
    #[error("{} holds submodule work no remote has", folder.display())]
    HoldsSubmoduleWork {
        #[serde(with = "multishell_core::shared::wire_path")]
        folder: PathBuf,
    },
}

/// Asked before the pre-delete hook, which may drop what a refused removal keeps.
pub(crate) async fn judge_removal(
    git: &Path,
    project: &Path,
    folder: &Path,
) -> Result<FoundAtPath, RemovalRefusal> {
    let found = found_at(git, project, folder).await?;
    if found == FoundAtPath::Checkout {
        refuse_over_held_work(git, project, folder).await?;
    }
    Ok(found)
}

async fn found_at(git: &Path, project: &Path, folder: &Path) -> Result<FoundAtPath, GitRefusal> {
    Ok(if !is_present(folder).await {
        FoundAtPath::Nothing
    } else if is_checkout(git, project, folder).await? {
        FoundAtPath::Checkout
    } else {
        FoundAtPath::AnotherDirectory
    })
}

/// Refused with the worktree still there, or its record alone; else what it
/// found, which a hook may have changed since `judge_removal`.
pub(crate) async fn remove_worktree(
    git: &Path,
    removal: &WorktreeRemoval,
) -> Result<FoundAtPath, RemovalRefusal> {
    let (project, folder) = (&removal.project, &removal.folder);
    let found = found_at(git, project, folder).await?;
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
                    NotDisposed::Refused(error) => Some(system_sentence(&error)),
                    NotDisposed::StillThere => None,
                },
            })?;
    }
    remove_record(git, project, folder)
        .await
        .map_err(|refusal| RemovalRefusal::RecordKept {
            folder: folder.clone(),
            refusal,
        })?;
    Ok(found)
}

/// Only after the directory has gone: with it there, git would unlink it.
async fn remove_record(git: &Path, project: &Path, folder: &Path) -> Result<(), GitRefusal> {
    let Err(refusal) = force_remove(git, project, folder).await else {
        return Ok(());
    };
    // With the project's `.git` gone, prune would take an enclosing repository's records.
    if is_listed(git, project, folder).await.is_none() {
        return Err(refusal);
    }
    output_of(git, project, &["worktree", "prune"]).await?;
    match is_listed(git, project, folder).await {
        Some(false) => Ok(()),
        _ => Err(refusal),
    }
}

/// Whether the directory at the path is still the worktree's checkout, its
/// `.git` file naming the record whose `gitdir` names it.
async fn is_checkout(git: &Path, project: &Path, folder: &Path) -> Result<bool, GitRefusal> {
    let Some(own) = record_naming(git, project, folder).await? else {
        return Ok(false);
    };
    let folder = folder.to_path_buf();
    let is_own = on_blocking_thread(move || {
        record_directory_from_git_file(&folder).is_some_and(|named| same_place(&own, &named))
    });
    Ok(is_own.await?)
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
        .await?
        .ok_or_else(taken)?;
    let doomed = record.clone();
    on_blocking_thread(move || std::fs::remove_dir_all(doomed))
        .await
        .unwrap_or_else(|lost| Err(lost.into()))
        .map_err(|error| RemovalRefusal::StaleRecordKept {
            record,
            said: system_sentence(&error),
        })?;
    match is_listed(git, project, folder).await {
        Some(false) => Ok(()),
        _ => Err(taken()),
    }
}

/// The directory under `<common>/worktrees` whose `gitdir` names `folder`;
/// refused where git could not say where `<common>` is.
async fn record_naming(
    git: &Path,
    project: &Path,
    folder: &Path,
) -> Result<Option<PathBuf>, GitRefusal> {
    let common = common_git_directory(git, project).await?;
    let folder = folder.to_path_buf();
    on_blocking_thread(move || {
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
    .map_err(|error| GitRefusal::Unanswered(error.to_string()))
}

/// Anything at `path`, a link not followed; taken as there where the check
/// itself fails, so nothing is passed over as gone.
async fn is_present(path: &Path) -> bool {
    let path = path.to_path_buf();
    on_blocking_thread(move || !is_entry_known_absent(&path))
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
    let inner = on_blocking_thread(move || {
        let outer = resolved(&outer);
        worktrees.into_iter().map(|it| it.folder).find(|other| {
            let path = resolved(other);
            path != outer && path.starts_with(&outer)
        })
    })
    .await
    .map_err(GitRefusal::from)?;
    if let Some(inner) = inner {
        return Err(RemovalRefusal::HoldsWorktree {
            folder: folder.to_path_buf(),
            inner,
        });
    }
    if submodules_hold_work(git, folder).await? {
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
    use multishell_git::has_local_branch;
    use multishell_git::test_repository::{
        git_for_tests, git_in, linked_worktree, logging_git, repository, upstream_at,
        worktree_with_submodule,
    };
    use multishell_subprocess::program_exit::ProgramExit;
    use multishell_test_support::scratch::set_mode_until_dropped;

    use super::*;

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
        let (_scratch, top) = repository();
        let folder = linked_worktree(&top, "feat");
        std::fs::write(folder.join("notes.txt"), "uncommitted").unwrap();
        let git = git_for_tests();

        let outcome = remove_worktree(&git, &removal(&top, &folder)).await;

        assert_eq!(outcome, Ok(FoundAtPath::Checkout));
        assert!(!folder.exists());
        assert_eq!(is_listed(&git, &top, &folder).await, Some(false));
        assert_eq!(has_local_branch(&git, &top, "feat").await, Some(true));
    }

    #[tokio::test]
    async fn a_worktree_whose_directory_is_already_gone_loses_its_record() {
        let (_scratch, top) = repository();
        let folder = linked_worktree(&top, "gone");
        std::fs::remove_dir_all(&folder).unwrap();
        let git = git_for_tests();

        let outcome = remove_worktree(&git, &removal(&top, &folder)).await;

        assert_eq!(outcome, Ok(FoundAtPath::Nothing));
        assert_eq!(is_listed(&git, &top, &folder).await, Some(false));
    }

    #[tokio::test]
    async fn another_directory_at_the_path_is_left_alone_and_only_the_record_goes() {
        let (_scratch, top) = repository();
        let folder = linked_worktree(&top, "moved");
        std::fs::remove_dir_all(&folder).unwrap();
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("theirs.txt"), "someone else's").unwrap();
        let git = git_for_tests();

        let outcome = remove_worktree(&git, &removal(&top, &folder)).await;

        assert_eq!(outcome, Ok(FoundAtPath::AnotherDirectory));
        assert!(folder.join("theirs.txt").exists());
        assert_eq!(is_listed(&git, &top, &folder).await, Some(false));
    }

    #[tokio::test]
    async fn a_project_whose_git_is_gone_touches_nothing_of_the_repository_around_it() {
        for is_folder_gone in [true, false] {
            let (scratch, outer) = repository();
            let outer_away = linked_worktree(&outer, "outer-away");
            std::fs::remove_dir_all(&outer_away).unwrap();
            let project = outer.join("inner");
            std::fs::create_dir(&project).unwrap();
            git_in(&project, &["init", "-q"]);
            git_in(&project, &["commit", "-q", "--allow-empty", "-m", "first"]);
            let folder = scratch.path().join("side");
            let at = folder.to_str().unwrap();
            git_in(&project, &["worktree", "add", "-q", "-b", "side", at]);
            std::fs::write(folder.join("notes.txt"), "uncommitted").unwrap();
            if is_folder_gone {
                std::fs::remove_dir_all(&folder).unwrap();
            }
            std::fs::remove_dir_all(project.join(".git")).unwrap();

            let outcome = remove_worktree(&git_for_tests(), &removal(&project, &folder)).await;

            assert!(outcome.is_err(), "{is_folder_gone}: {outcome:?}");
            assert!(outer.join(".git/worktrees/outer-away").is_dir());
            assert_eq!(folder.join("notes.txt").exists(), !is_folder_gone);
        }
    }

    #[tokio::test]
    async fn a_locked_worktree_goes_lock_and_all_and_one_whose_drive_is_away_keeps_its_record() {
        for is_replaced in [false, true] {
            let (scratch, top) = repository();
            let folder = linked_worktree(&top, "locked");
            let away = linked_worktree(&top, "away");
            let unmounted = scratch.path().join("unmounted");
            git_in(&top, &["worktree", "lock", folder.to_str().unwrap()]);
            std::fs::rename(&away, &unmounted).unwrap();
            if is_replaced {
                std::fs::remove_dir_all(&folder).unwrap();
                std::fs::create_dir(&folder).unwrap();
            }
            let git = git_for_tests();

            let outcome = remove_worktree(&git, &removal(&top, &folder)).await;

            assert!(outcome.is_ok(), "{is_replaced}: {outcome:?}");
            assert_eq!(is_listed(&git, &top, &folder).await, Some(false));
            std::fs::rename(&unmounted, &away).unwrap();
            assert_eq!(git_in(&away, &["branch", "--show-current"]), "away");
        }
    }

    #[tokio::test]
    async fn a_record_git_will_not_drop_is_said_to_be_kept_though_prune_reports_success() {
        for (listing, is_dropped) in [
            ("exec \"$GIT\" \"$@\"", false),
            ("exit 0", false),
            ("printf 'worktree %s\\0HEAD 1\\0\\0' \"$PWD\"; exit 0", true),
        ] {
            let (scratch, top) = repository();
            let folder = linked_worktree(&top, "feat");
            std::fs::remove_dir_all(&folder).unwrap();
            let pruned = scratch.path().join("pruned");
            let git = logging_git(
                scratch.path(),
                &format!(
                    "case \"$*\" in\n\
                     *'worktree remove'*) echo 'fatal: in use' >&2; exit 128;;\n\
                     *'worktree prune'*) touch '{0}'; exit 0;;\n\
                     *'worktree list'*) [ ! -e '{0}' ] || {{ {listing}; }};;\n\
                     esac\nexec \"$GIT\" \"$@\"",
                    pruned.display()
                ),
            );

            let outcome = remove_worktree(&git, &removal(&top, &folder)).await;

            if is_dropped {
                assert_eq!(outcome, Ok(FoundAtPath::Nothing), "{listing}");
                continue;
            }
            let Err(RemovalRefusal::RecordKept {
                folder: kept,
                refusal,
            }) = outcome
            else {
                panic!("{listing}: {outcome:?}");
            };
            assert_eq!(kept, folder);
            assert_eq!(refusal.to_string(), "fatal: in use");
        }
    }

    #[tokio::test]
    async fn a_worktree_that_cannot_be_reached_or_read_is_not_taken_for_gone() {
        for locked_name in ["shut", "shut/feat"] {
            let (scratch, top) = repository();
            std::fs::create_dir(scratch.path().join("shut")).unwrap();
            let folder = linked_worktree(&top, "shut/feat");
            let locked = scratch.path().join(locked_name);
            let restored = set_mode_until_dropped(&locked, 0o000);

            let refusal = remove_worktree(&git_for_tests(), &removal(&top, &folder)).await;

            drop(restored);
            assert_eq!(
                refusal,
                Err(RemovalRefusal::NotTheCheckout {
                    folder: folder.clone()
                }),
                "{locked_name}"
            );
            assert!(top.join(".git/worktrees/feat").is_dir());
            assert_eq!(git_in(&folder, &["status", "--porcelain"]), "");
        }
    }

    #[tokio::test]
    async fn a_path_now_holding_another_repository_is_refused_as_no_checkout_of_this_one() {
        let (_scratch, top) = repository();
        let folder = linked_worktree(&top, "taken");
        std::fs::remove_dir_all(&folder).unwrap();
        std::fs::create_dir_all(folder.join(".git")).unwrap();

        let refusal = remove_worktree(&git_for_tests(), &removal(&top, &folder)).await;

        assert!(folder.join(".git").exists());
        assert_eq!(refusal, Err(RemovalRefusal::NotTheCheckout { folder }));
    }

    #[tokio::test]
    async fn a_worktree_git_cannot_place_is_refused_in_gits_words_and_left_whole() {
        let (scratch, top) = repository();
        let folder = linked_worktree(&top, "feat");
        let git = logging_git(
            scratch.path(),
            "case \"$*\" in *--git-common-dir*) echo 'fatal: unsafe' >&2; exit 128;; esac\n\
             exec \"$GIT\" \"$@\"",
        );

        let judged = judge_removal(&git, &top, &folder).await;
        let removed = remove_worktree(&git, &removal(&top, &folder)).await;

        for refused in [judged.map(|_| ()), removed.map(|_| ())] {
            assert!(
                matches!(&refused, Err(RemovalRefusal::Git(GitRefusal::Ended { said, exit, .. }))
                    if said == "fatal: unsafe" && *exit == ProgramExit::Code(128)),
                "{refused:?}"
            );
        }
        assert!(folder.join(".git").exists());
    }

    fn replaced_by_a_plain_folder(top: &Path) -> PathBuf {
        let folder = linked_worktree(top, "moved");
        std::fs::remove_dir_all(&folder).unwrap();
        std::fs::create_dir(&folder).unwrap();
        folder
    }

    #[tokio::test]
    async fn a_stale_record_the_system_will_not_delete_is_refused_in_the_systems_words() {
        let (_scratch, top) = repository();
        let folder = replaced_by_a_plain_folder(&top);
        let record = top.join(".git/worktrees/moved");
        let _restored = set_mode_until_dropped(&record, 0o555);

        let refusal = remove_worktree(&git_for_tests(), &removal(&top, &folder)).await;

        let Err(RemovalRefusal::StaleRecordKept { record: kept, said }) = refusal else {
            panic!("{refusal:?}");
        };
        assert!(same_place(&kept, &record), "{kept:?}");
        assert!(said.contains("Permission denied"), "{said}");
    }

    #[tokio::test]
    async fn a_stale_record_git_will_not_list_after_is_not_said_to_be_gone() {
        let (scratch, top) = repository();
        let folder = replaced_by_a_plain_folder(&top);
        let git = logging_git(
            scratch.path(),
            "case \"$*\" in *'worktree list'*) exit 128;; esac\nexec \"$GIT\" \"$@\"",
        );

        let refusal = remove_worktree(&git, &removal(&top, &folder)).await;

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
        let (_scratch, top) = repository();
        let outer = linked_worktree(&top, "outer");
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
