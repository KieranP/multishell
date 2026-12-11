//! The files under the common `.git` deciding what `git worktree list` says;
//! compared across a change, they tell a new worktree or a checkout from an
//! index write.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::git::{output_of, path_lines};

/// Where git keeps refs in reftable, every `HEAD` file names `.invalid` and
/// the branch is in the stack this lists, which every ref write changes.
const REFTABLE_STACK: &str = "reftable/tables.list";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct WorktreeRecords(BTreeMap<String, Vec<u8>>);

impl WorktreeRecords {
    pub(crate) fn read(common: &Path) -> WorktreeRecords {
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

/// The git directory every worktree of `project` shares, resolved.
pub(crate) async fn common_git_directory(git: &Path, project: &Path) -> Option<PathBuf> {
    let arguments = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    let output = output_of(git, project, &arguments).await.ok()?;
    let common = path_lines(&output.standard_output).into_iter().next()?;
    super::off_the_runtime(move || std::fs::canonicalize(common).ok())
        .await
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repository::{git_for_tests, git_in, repository};

    async fn records_of(top: &Path) -> WorktreeRecords {
        let common = common_git_directory(&git_for_tests(), top).await.unwrap();
        WorktreeRecords::read(&common)
    }

    #[tokio::test]
    async fn index_writes_in_a_linked_worktree_do_not_change_the_records() {
        let (_scratch, top) = repository();
        let tree = top.with_file_name("work");
        git_in(
            &top,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "work",
                tree.to_str().unwrap(),
            ],
        );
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
        let top = multishell_test_support::scratch::physical_path(scratch.path())
            .unwrap()
            .join("widgets");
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
        let tree = top.with_file_name("work");
        git_in(
            &top,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "work",
                tree.to_str().unwrap(),
            ],
        );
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

    #[tokio::test]
    async fn the_common_git_directory_is_the_same_from_every_worktree() {
        let (_scratch, top) = repository();
        let tree = top.with_file_name("work");
        git_in(
            &top,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "work",
                tree.to_str().unwrap(),
            ],
        );
        let git = git_for_tests();

        let from_main = common_git_directory(&git, &top).await;

        assert_eq!(from_main, Some(top.join(".git")));
        assert_eq!(common_git_directory(&git, &tree).await, from_main);
    }
}
