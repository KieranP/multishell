//! git's records of worktrees under the common `.git`, read without running git: which is a
//! checkout's, and whether they changed.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use super::worktree_list::same_place;

/// Where git keeps refs in reftable, every `HEAD` file names `.invalid` and
/// the branch is in the stack this lists, which every ref write changes.
const REFTABLE_STACK: &str = "reftable/tables.list";

/// The files deciding what `git worktree list` says; compared across a change,
/// they tell a new worktree or a checkout from an index write.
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

/// The record under a common git directory's `worktrees` whose `gitdir` names `checkout`. Blocking.
pub fn record_naming(common_directory: &Path, checkout: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(common_directory.join("worktrees")).ok()?;
    let mut records = entries.filter_map(Result::ok).map(|it| it.path());
    records.find(|record| {
        let Ok(bytes) = std::fs::read(record.join("gitdir")) else {
            return false;
        };
        let target = record.join(OsStr::from_bytes(bytes.trim_ascii()));
        target
            .parent()
            .is_some_and(|named| same_place(named, checkout))
    })
}

/// Where a linked checkout's `.git` file says its record is.
pub fn record_directory_from_git_file(checkout: &Path) -> Option<PathBuf> {
    let contents = std::fs::read(checkout.join(".git")).ok()?;
    let line = contents.split(|byte| *byte == b'\n').next()?;
    let written = line.strip_prefix(b"gitdir: ")?;
    let written = written.strip_suffix(b"\r").unwrap_or(written);
    Some(checkout.join(OsStr::from_bytes(written)))
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::scratch_dir;

    use super::*;
    use crate::common_git_directory;
    use crate::test_repository::{git_for_tests, git_in, linked_worktree, repository, try_git};

    async fn records_of(top: &Path) -> WorktreeRecords {
        let common = common_git_directory(&git_for_tests(), top).await.unwrap();
        WorktreeRecords::read(&common)
    }

    #[test]
    fn a_checkouts_record_is_found_where_its_path_is_not_utf8() {
        use std::os::unix::ffi::OsStrExt as _;
        let scratch = scratch_dir("worktree-records");
        let record = b"/repos/caf\xe9/.git/worktrees/feat";
        let written = [b"gitdir: ", record.as_slice(), b"\n"].concat();
        std::fs::write(scratch.path().join(".git"), written).unwrap();

        let named = record_directory_from_git_file(scratch.path());

        assert_eq!(named.unwrap().as_os_str().as_bytes(), record);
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
        let scratch = scratch_dir("git");
        let top = scratch.path().join("widgets");
        std::fs::create_dir(&top).unwrap();
        try_git(&top, &["init", "-q", "--ref-format=reftable"]);
        // Debian bookworm's git 2.39 predates reftable; there is nothing to check.
        if !top.join(".git/reftable").exists() {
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
