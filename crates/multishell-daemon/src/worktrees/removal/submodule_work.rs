//! Whether a checkout's populated submodules hold anything their remotes lack,
//! which removing the checkout's record would take; see
//! Docs/design/worktrees/creating-and-removing.md.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};

use crate::git::{GitRefusal, count_in, output_of, path_lines};

/// git's mode for an index entry that is a submodule's commit.
const GITLINK_MODE: &[u8] = b"160000 ";

/// Nested submodules too, as a nested one's repository lives in its parent's.
pub(super) async fn submodules_hold_work(git: &Path, checkout: &Path) -> Result<bool, GitRefusal> {
    let mut unread = vec![checkout.to_path_buf()];
    while let Some(next) = unread.pop() {
        for submodule in populated_submodules(git, &next).await? {
            if holds_work(git, &submodule).await? {
                return Ok(true);
            }
            unread.push(submodule);
        }
    }
    Ok(false)
}

/// A change, an untracked file, or a commit on no remote, a stash's included.
async fn holds_work(git: &Path, submodule: &Path) -> Result<bool, GitRefusal> {
    let status = [
        "--no-optional-locks",
        "status",
        "--porcelain",
        "-z",
        "--untracked-files=normal",
        "--ignore-submodules=none",
    ];
    if !output_of(git, submodule, &status)
        .await?
        .standard_output
        .is_empty()
    {
        return Ok(true);
    }
    let mut unpushed: Vec<String> = ["rev-list", "--count", "--all", "--not", "--remotes"]
        .map(str::to_owned)
        .into();
    unpushed.extend(shallow_roots(git, submodule).await?);
    unpushed.push("--".to_owned());
    let output = output_of(git, submodule, &unpushed).await?;
    Ok(count_in(&output.standard_output) != Some(0))
}

/// A shallow clone's cut-off commits, fetched from the remote though no
/// remote ref reaches them: a submodule pinned behind its remote's tip is one.
async fn shallow_roots(git: &Path, repository: &Path) -> Result<Vec<String>, GitRefusal> {
    let arguments = [
        "rev-parse",
        "--path-format=absolute",
        "--git-path",
        "shallow",
    ];
    let output = output_of(git, repository, &arguments).await?;
    let Some(path) = path_lines(&output.standard_output).into_iter().next() else {
        return Ok(Vec::new());
    };
    let listed = tokio::fs::read_to_string(path).await.unwrap_or_default();
    Ok(listed.lines().map(str::to_owned).collect())
}

/// Populated as git judges it: a `.git` in the submodule's folder.
async fn populated_submodules(git: &Path, checkout: &Path) -> Result<Vec<PathBuf>, GitRefusal> {
    let arguments = ["--no-optional-locks", "ls-files", "-z", "--stage"];
    let index = output_of(git, checkout, &arguments).await?.standard_output;
    let folders: Vec<PathBuf> = index
        .split(|byte| *byte == 0)
        .filter(|entry| entry.starts_with(GITLINK_MODE))
        .filter_map(|entry| {
            // The first tab ends the fields; a path may hold more.
            let tab = entry.iter().position(|byte| *byte == b'\t')?;
            Some(checkout.join(OsStr::from_bytes(&entry[tab + 1..])))
        })
        .collect();
    let populated = tokio::task::spawn_blocking(move || {
        folders
            .into_iter()
            .filter(|folder| folder.join(".git").symlink_metadata().is_ok())
            .collect()
    });
    Ok(populated.await.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repository::{
        git_allowing_files, git_for_tests, git_in, repository, upstream_at, worktree_with_submodule,
    };

    async fn holds_work_in(folder: &Path) -> bool {
        submodules_hold_work(&git_for_tests(), folder)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn a_submodule_holding_nothing_unpushed_is_no_work() {
        let (scratch, top) = repository();
        let upstream = scratch.path().join("upstream");
        upstream_at(&upstream);
        let folder = worktree_with_submodule(&top, "sub", &upstream);
        assert!(folder.join("sub/.git").exists());

        assert!(!holds_work_in(&folder).await);
    }

    #[tokio::test]
    async fn an_untracked_file_in_a_submodule_is_work_wherever_its_path_has_a_tab() {
        for path in ["sub", "sub\tx"] {
            let (scratch, top) = repository();
            let upstream = scratch.path().join("upstream");
            upstream_at(&upstream);
            let folder = worktree_with_submodule(&top, path, &upstream);
            std::fs::write(folder.join(path).join("draft.txt"), "draft\n").unwrap();

            assert!(holds_work_in(&folder).await, "{path:?}");
        }
    }

    #[tokio::test]
    async fn a_nested_submodules_stash_is_work() {
        let (scratch, top) = repository();
        let inner = scratch.path().join("inner-upstream");
        upstream_at(&inner);
        let upstream = scratch.path().join("upstream");
        upstream_at(&upstream);
        git_allowing_files(
            &upstream,
            &["submodule", "add", "-q", inner.to_str().unwrap(), "inner"],
        );
        git_in(&upstream, &["commit", "-q", "-m", "add inner"]);
        let folder = worktree_with_submodule(&top, "sub", &upstream);
        let nested = folder.join("sub/inner");
        std::fs::write(nested.join("readme.txt"), "changed\n").unwrap();
        git_in(&nested, &["stash", "push", "-q"]);
        assert_eq!(git_in(&nested, &["status", "--porcelain"]), "");

        assert!(holds_work_in(&folder).await);
    }

    #[tokio::test]
    async fn a_shallow_submodule_pinned_behind_its_remotes_tip_is_no_work() {
        let (scratch, top) = repository();
        let upstream = scratch.path().join("upstream");
        upstream_at(&upstream);
        let pinned = git_in(&upstream, &["rev-parse", "HEAD"]);
        std::fs::write(upstream.join("later.txt"), "later\n").unwrap();
        git_in(&upstream, &["add", "later.txt"]);
        git_in(&upstream, &["commit", "-q", "-m", "later"]);
        let url = format!("file://{}", upstream.display());
        git_allowing_files(&top, &["submodule", "add", "-q", &url, "sub"]);
        git_in(&top.join("sub"), &["checkout", "-q", &pinned]);
        git_in(&top, &["add", "sub"]);
        git_in(&top, &["commit", "-q", "-m", "pin sub"]);
        let folder = top.with_file_name("feature");
        git_in(
            &top,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "feature",
                folder.to_str().unwrap(),
            ],
        );
        git_allowing_files(
            &folder,
            &["submodule", "update", "--init", "--depth", "1", "-q"],
        );

        assert!(!holds_work_in(&folder).await);
    }

    #[tokio::test]
    async fn a_deinitialised_submodule_is_no_work_whatever_it_held() {
        let (scratch, top) = repository();
        let upstream = scratch.path().join("upstream");
        upstream_at(&upstream);
        let folder = worktree_with_submodule(&top, "sub", &upstream);
        std::fs::write(folder.join("sub/readme.txt"), "changed\n").unwrap();
        git_in(&folder.join("sub"), &["stash", "push", "-q"]);
        git_in(&folder, &["submodule", "deinit", "-q", "--all"]);

        assert!(!holds_work_in(&folder).await);
    }
}
