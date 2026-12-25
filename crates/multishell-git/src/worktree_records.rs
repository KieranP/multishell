//! The files under the common `.git` deciding what `git worktree list` says; compared across a
//! change, they tell a new worktree or a checkout from an index write.

use std::collections::BTreeMap;
use std::path::Path;

/// Where git keeps refs in reftable, every `HEAD` file names `.invalid` and
/// the branch is in the stack this lists, which every ref write changes.
const REFTABLE_STACK: &str = "reftable/tables.list";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorktreeRecords(BTreeMap<String, Vec<u8>>);

impl WorktreeRecords {
    pub fn read(common: &Path) -> WorktreeRecords {
        let mut files = BTreeMap::new();
        let mut read_file = |relative: String| {
            if let Ok(bytes) = std::fs::read(common.join(&relative)) {
                files.insert(relative, bytes);
            }
        };
        read_file("HEAD".to_owned());
        read_file(REFTABLE_STACK.to_owned());
        let entries = std::fs::read_dir(common.join("worktrees"))
            .into_iter()
            .flatten();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            for file in ["HEAD", "gitdir", "locked", REFTABLE_STACK] {
                read_file(format!("worktrees/{name}/{file}"));
            }
        }
        WorktreeRecords(files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common_git_directory;
    use crate::test_repository::{git_for_tests, git_in, linked_worktree, repository};

    async fn records_of(top: &Path) -> WorktreeRecords {
        let common = common_git_directory(&git_for_tests(), top).await.unwrap();
        WorktreeRecords::read(&common)
    }

    #[tokio::test]
    async fn index_writes_in_a_linked_worktree_do_not_change_the_records() {
        let (_scratch, top) = repository();
        let tree = linked_worktree(&top, "work");
        let before = records_of(&top).await;
        assert!(before.0.contains_key("worktrees/work/HEAD"));

        std::fs::write(tree.join("n.txt"), "new\n").unwrap();
        git_in(&tree, &["add", "n.txt"]);
        git_in(&tree, &["status", "--porcelain"]);

        assert_eq!(records_of(&tree).await, before);
    }

    #[tokio::test]
    async fn under_reftable_a_branch_switch_changes_the_records() {
        let scratch = multishell_test_support::scratch::scratch_dir("git");
        let top = scratch.path().join("widgets");
        std::fs::create_dir(&top).unwrap();
        // Debian bookworm's git 2.39 predates reftable; there is nothing to check.
        let made = std::process::Command::new(git_for_tests())
            .args(["init", "-q", "--ref-format=reftable"])
            .current_dir(&top)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .status()
            .unwrap();
        if !made.success() {
            return;
        }
        git_in(&top, &["commit", "-q", "--allow-empty", "-m", "first"]);
        let before = records_of(&top).await;

        git_in(&top, &["checkout", "-q", "-b", "elsewhere"]);

        assert_ne!(records_of(&top).await, before);
    }

    #[tokio::test]
    async fn branch_switches_locks_and_new_worktrees_change_the_records() {
        let (_scratch, top) = repository();
        let empty = records_of(&top).await;
        let tree = linked_worktree(&top, "work");
        let added = records_of(&top).await;
        assert_ne!(added, empty);

        git_in(&tree, &["checkout", "-q", "-b", "elsewhere"]);
        let switched = records_of(&top).await;
        assert_ne!(switched, added);

        git_in(&top, &["worktree", "lock", tree.to_str().unwrap()]);
        let locked = records_of(&top).await;
        assert_ne!(locked, switched);

        git_in(&top, &["checkout", "-q", "-b", "main-moved"]);
        assert_ne!(records_of(&top).await, locked);
    }
}
