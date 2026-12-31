//! Making and removing a project's worktrees, and running their hooks, on the
//! host that holds them; the app asks over the protocol.

mod addition;
mod base_update;
mod branch_push;
mod branch_removal;
mod disposal;
mod file_lists;
mod hook_script;
mod index_settling;
mod removal;

use std::ffi::OsStr;
use std::path::Path;

use multishell_git::{
    GitRefusal, changed_file_count, commits_on_no_branch, default_branch_name, output_of,
};
use serde::{Deserialize, Serialize};

pub(crate) use addition::{AddFailure, add_worktree};
pub use addition::{StartPoint, WorktreeAddition};
pub use base_update::{
    BaseUpdate, BaseUpdateCheck, BaseUpdateOutcome, BaseUpdateRefusal, CheckedBaseUpdate,
    LISTED_CHANGES, UpdateAbort, UpdateAbortOutcome, UpdateConflicts,
};
pub(crate) use base_update::{
    abort_update, check_base_update, fetch_base, read_update_conflicts, update_from_base,
};
pub(crate) use branch_push::check_branch_push;
pub use branch_push::{
    BranchPush, BranchPushCheck, BranchPushRefusal, CheckedBranchPush, PushReason,
};
pub(crate) use branch_removal::remove_branch;
pub use branch_removal::{AskedDeletion, BranchOutcome, BranchRemoval};
pub(crate) use file_lists::place_files;
pub use file_lists::{
    FilePlacement, FilePlacementOrder, FilesNotPlaced, PathNotPlaced, PlacingFailure,
};
pub(crate) use hook_script::run_hook;
pub use hook_script::{HookFailure, HookRun};
pub use removal::{FoundAtPath, RemovalRefusal, WorktreeRemoval};
pub(crate) use removal::{judge_removal, remove_worktree};

/// What the removal dialog warns of; `None` where git could not say.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemovalFacts {
    pub changed_files: Option<usize>,
    /// Commits HEAD holds that no branch, remote or tag does, on a detached worktree.
    pub commits_on_no_branch: Option<usize>,
    /// What origin names as its default, else main or master; never deleted.
    #[serde(default)]
    pub default_branch: Option<String>,
}

pub(crate) async fn removal_facts(git: &Path, folder: &Path, is_detached: bool) -> RemovalFacts {
    let commits_on_no_branch = match is_detached {
        true => commits_on_no_branch(git, folder).await,
        false => None,
    };
    RemovalFacts {
        changed_files: changed_file_count(git, folder).await.ok(),
        commits_on_no_branch,
        default_branch: default_branch_name(git, folder).await,
    }
}

/// One `--force` for a tree git cannot inspect, the second for a lock. A directory still there
/// goes with its record, unlinked by git.
async fn force_remove(git: &Path, project: &Path, folder: &Path) -> Result<(), GitRefusal> {
    let arguments = ["worktree", "remove", "--force", "--force", "--"].map(OsStr::new);
    let arguments: Vec<&OsStr> = arguments.into_iter().chain([folder.as_os_str()]).collect();
    output_of(git, project, &arguments).await.map(drop)
}

#[cfg(test)]
mod tests {
    use std::os::unix::ffi::OsStrExt as _;
    use std::path::PathBuf;

    use multishell_git::test_repository::{git_for_tests, git_in, repository};

    use super::*;

    /// APFS refuses such a name, so only what git is handed can be seen.
    pub(super) fn folder_whose_name_is_not_utf8(scratch: &Path) -> PathBuf {
        scratch.join(OsStr::from_bytes(b"feat-\xff"))
    }

    /// Byte for byte, by the log a `scripted_git` in `scratch` keeps.
    #[track_caller]
    pub(super) fn assert_git_was_handed(folder: &Path, scratch: &Path) {
        let calls = std::fs::read(scratch.join("calls")).unwrap();
        let name = folder.as_os_str().as_bytes();
        assert!(calls.windows(name.len()).any(|it| it == name), "{calls:?}");
    }

    #[tokio::test]
    async fn the_facts_count_changed_files_and_a_detached_heads_own_commits() {
        let (_scratch, top) = repository();
        std::fs::write(top.join("a.txt"), "new").unwrap();
        std::fs::write(top.join("b.txt"), "new").unwrap();
        git_in(&top, &["checkout", "-q", "--detach"]);
        git_in(&top, &["commit", "-q", "--allow-empty", "-m", "loose"]);

        let facts = removal_facts(&git_for_tests(), &top, true).await;

        assert_eq!(
            facts,
            RemovalFacts {
                changed_files: Some(2),
                commits_on_no_branch: Some(1),
                default_branch: Some("main".to_owned()),
            }
        );
    }
}
