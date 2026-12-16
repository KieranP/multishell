//! Making and removing a project's worktrees, and running their hooks, on the
//! host that holds them; the app asks over the protocol.

mod addition;
mod base_update;
mod branch_push;
mod branch_removal;
mod disposal;
mod file_lists;
mod hook_script;
mod removal;

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::git::{default_branch_name, lines, run, untracked_files};

pub use crate::git::{UnfinishedUpdate, UpdateMethod};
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
pub use branch_removal::{BranchOutcome, BranchRemoval};
pub(crate) use file_lists::place_files;
pub use file_lists::{FilePlacement, FilePlacing, FilesNotPlaced, PathNotPlaced, PlacingFailure};
pub use hook_script::{HookFailure, HookRun};
pub(crate) use hook_script::{hook_shell, run_hook};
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
    // Renames off, or `-z` gives a rename's old path a record of its own.
    let arguments = [
        "--no-optional-locks",
        "status",
        "--porcelain",
        "-z",
        "--no-renames",
    ];
    let status = run(git, folder, &arguments).await;
    let changed_files = match status.ok().filter(|it| it.succeeded()) {
        Some(output) => Some(changed_file_count(git, folder, &output.standard_output).await),
        None => None,
    };
    let commits_on_no_branch = if is_detached {
        let arguments = [
            "rev-list",
            "--count",
            "HEAD",
            "--not",
            "--branches",
            "--remotes",
            "--tags",
            "--",
        ];
        run(git, folder, &arguments)
            .await
            .ok()
            .filter(|it| it.succeeded())
            .and_then(|output| lines(&output.standard_output).first()?.parse().ok())
    } else {
        None
    };
    RemovalFacts {
        changed_files,
        commits_on_no_branch,
        default_branch: default_branch_name(git, folder).await,
    }
}

/// Every new file in a new folder, as the sidebar's badge and Swift's prompt
/// count them; status's one entry for the folder where the list fails.
async fn changed_file_count(git: &Path, folder: &Path, porcelain: &[u8]) -> usize {
    let entries: Vec<&[u8]> = porcelain
        .split(|byte| *byte == 0)
        .filter(|entry| entry.len() > 3 && entry[2] == b' ')
        .collect();
    let tracked = entries.iter().filter(|it| !it.starts_with(b"??")).count();
    if tracked == entries.len() {
        return tracked;
    }
    match untracked_files(git, folder, 0).await {
        Some((untracked, _)) => tracked + untracked,
        None => entries.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repository::{git_for_tests, git_in, repository};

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

    #[tokio::test]
    async fn a_new_folder_counts_each_file_in_it_as_the_sidebar_badge_does() {
        let (_scratch, top) = repository();
        std::fs::create_dir_all(top.join("new/deeper")).unwrap();
        for file in ["new/a.txt", "new/b.txt", "new/deeper/c.txt", "loose.txt"] {
            std::fs::write(top.join(file), "new").unwrap();
        }
        std::fs::write(top.join("tracked.txt"), "one").unwrap();
        git_in(&top, &["add", "tracked.txt"]);

        let facts = removal_facts(&git_for_tests(), &top, false).await;

        assert_eq!(facts.changed_files, Some(5));
    }

    #[tokio::test]
    async fn a_staged_rename_counts_both_its_paths_whatever_its_old_name_spells() {
        let (_scratch, top) = repository();
        std::fs::write(top.join("abc.txt"), "a\n").unwrap();
        std::fs::write(top.join("ab c.txt"), "b\n").unwrap();
        git_in(&top, &["add", "."]);
        git_in(&top, &["commit", "-q", "-m", "two files"]);
        git_in(&top, &["mv", "abc.txt", "one.txt"]);
        git_in(&top, &["mv", "ab c.txt", "two.txt"]);

        let facts = removal_facts(&git_for_tests(), &top, false).await;

        assert_eq!(facts.changed_files, Some(4));
    }
}
