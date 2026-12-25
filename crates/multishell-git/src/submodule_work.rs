//! Whether a checkout's submodules hold anything their remotes lack, which removing the checkout or
//! its record would take; see docs/design/worktrees/removing.md.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::io;
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};

use multishell_core::shared::system_words::system_words;

use super::file_listing::GITLINK_MODE;
use super::output_text::{nul_records, split_at_tab};
use super::{GitRefusal, count_in, output_of, path_lines};

/// Nested submodules too, as a nested one's repository lives in its parent's, and those a branch
/// or a `deinit` emptied, whose repositories stay in the checkout's record.
pub async fn submodules_hold_work(git: &Path, checkout: &Path) -> Result<bool, GitRefusal> {
    let mut repositories = kept_below(git_directory(git, checkout).await?).await?;
    let mut populated = BTreeSet::new();
    let mut unread = vec![checkout.to_path_buf()];
    while let Some(next) = unread.pop() {
        for submodule in populated_submodules(git, &next).await? {
            if has_changes(git, &submodule).await? {
                return Ok(true);
            }
            let repository = git_directory(git, &submodule).await?;
            repositories.extend(kept_below(repository.clone()).await?);
            populated.insert(repository);
            unread.push(submodule);
        }
    }
    for left in repositories.difference(&populated) {
        if let Some(folder) = folder_checked_out_from(git, left).await
            && has_changes(git, &folder).await?
        {
            return Ok(true);
        }
    }
    for repository in repositories.union(&populated) {
        if has_unpushed_commits(git, repository).await? {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn git_directory(git: &Path, checkout: &Path) -> Result<PathBuf, GitRefusal> {
    let arguments = ["rev-parse", "--absolute-git-dir"];
    let output = output_of(git, checkout, &arguments).await?;
    path_lines(&output.standard_output)
        .into_iter()
        .next()
        .ok_or_else(|| GitRefusal::of(&output, &arguments))
}

/// The submodules' repositories in this one's `modules`, whatever the index says of them.
async fn kept_below(repository: PathBuf) -> Result<BTreeSet<PathBuf>, GitRefusal> {
    tokio::task::spawn_blocking(move || {
        let mut kept = BTreeSet::new();
        let mut unread = vec![repository.join("modules")];
        while let Some(folder) = unread.pop() {
            // A submodule's name may hold a slash, so its repository may be folders down.
            if folder.join("HEAD").exists() && folder.join("objects").is_dir() {
                unread.push(folder.join("modules"));
                kept.insert(folder);
                continue;
            }
            let entries = match std::fs::read_dir(&folder) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                entries => entries?,
            };
            for entry in entries {
                let entry = entry?;
                if entry.file_type()?.is_dir() {
                    unread.push(entry.path());
                }
            }
        }
        Ok(kept)
    })
    .await
    .unwrap_or_else(|error| Err(io::Error::other(error)))
    .map_err(|error| GitRefusal::Unanswered(system_words(&error)))
}

/// `None` where the folder has gone, which git fails on, or `deinit` left it empty.
async fn folder_checked_out_from(git: &Path, repository: &Path) -> Option<PathBuf> {
    let arguments = ["--git-dir=.", "rev-parse", "--show-toplevel"];
    let output = output_of(git, repository, &arguments).await.ok()?;
    let folder = path_lines(&output.standard_output).into_iter().next()?;
    tokio::fs::symlink_metadata(folder.join(".git"))
        .await
        .is_ok()
        .then_some(folder)
}

/// A change or an untracked file.
async fn has_changes(git: &Path, submodule: &Path) -> Result<bool, GitRefusal> {
    let status = [
        "--no-optional-locks",
        "status",
        "--porcelain",
        "-z",
        "--untracked-files=normal",
        "--ignore-submodules=none",
    ];
    let output = output_of(git, submodule, &status).await?;
    Ok(!output.standard_output.is_empty())
}

/// Named as its own work tree, as the one its config names may have gone and git then refuses.
const IN_ITS_OWN_REPOSITORY: [&str; 2] = ["--git-dir=.", "--work-tree=."];

/// A commit on no remote, a stash's included.
async fn has_unpushed_commits(git: &Path, repository: &Path) -> Result<bool, GitRefusal> {
    let mut arguments: Vec<String> = IN_ITS_OWN_REPOSITORY
        .into_iter()
        .chain(["rev-list", "--count", "--all", "--not", "--remotes"])
        .map(str::to_owned)
        .collect();
    arguments.extend(shallow_roots(git, repository).await?);
    arguments.push("--".to_owned());
    let output = output_of(git, repository, &arguments).await?;
    Ok(count_in(&output.standard_output) != Some(0))
}

/// A shallow clone's cut-off commits, fetched from the remote though no
/// remote ref reaches them: a submodule pinned behind its remote's tip is one.
async fn shallow_roots(git: &Path, repository: &Path) -> Result<Vec<String>, GitRefusal> {
    let [directory, work_tree] = IN_ITS_OWN_REPOSITORY;
    let arguments = [
        directory,
        work_tree,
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
    let folders: Vec<PathBuf> = nul_records(&index)
        .filter_map(split_at_tab)
        .filter(|(fields, _)| fields.split(|byte| *byte == b' ').next() == Some(GITLINK_MODE))
        .map(|(_, path)| checkout.join(OsStr::from_bytes(path)))
        .collect();
    let populated = tokio::task::spawn_blocking(move || {
        folders
            .into_iter()
            .filter(|folder| folder.join(".git").symlink_metadata().is_ok())
            .collect()
    });
    populated
        .await
        .map_err(|error| GitRefusal::Unanswered(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_repository::{
        commit_file, git_allowing_files, git_for_tests, git_in, linked_worktree, repository,
        upstream_at, worktree_with_submodule,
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
        commit_file(&upstream, "later.txt", "later\n");
        let url = format!("file://{}", upstream.display());
        git_allowing_files(&top, &["submodule", "add", "-q", &url, "sub"]);
        git_in(&top.join("sub"), &["checkout", "-q", &pinned]);
        git_in(&top, &["add", "sub"]);
        git_in(&top, &["commit", "-q", "-m", "pin sub"]);
        let folder = linked_worktree(&top, "feature");
        git_allowing_files(
            &folder,
            &["submodule", "update", "--init", "--depth", "1", "-q"],
        );

        assert!(!holds_work_in(&folder).await);
    }

    fn feature_with_submodule() -> (tempfile::TempDir, PathBuf) {
        let (scratch, top) = repository();
        let upstream = scratch.path().join("upstream");
        upstream_at(&upstream);
        let folder = worktree_with_submodule(&top, "sub", &upstream);
        (scratch, folder)
    }

    fn commit_in(repository: &Path) {
        commit_file(repository, "ours.txt", "ours\n");
    }

    fn switch_to_a_branch_without_the_submodule(folder: &Path) {
        git_in(folder, &["checkout", "-q", "-b", "without", "HEAD~1"]);
        assert_eq!(git_in(folder, &["ls-files", "sub"]), "");
    }

    fn repository_kept_for(folder: &Path, submodule: &str) -> PathBuf {
        let record = git_in(folder, &["rev-parse", "--absolute-git-dir"]);
        Path::new(&record).join("modules").join(submodule)
    }

    #[tokio::test]
    async fn a_commit_in_a_submodule_the_branch_checked_out_no_longer_has_is_work() {
        let (_scratch, folder) = feature_with_submodule();
        commit_in(&folder.join("sub"));
        switch_to_a_branch_without_the_submodule(&folder);
        assert!(folder.join("sub/.git").exists());
        assert!(repository_kept_for(&folder, "sub").is_dir());

        assert!(holds_work_in(&folder).await);
    }

    #[tokio::test]
    async fn a_commit_in_a_submodule_whose_folder_was_deleted_is_work() {
        let (_scratch, folder) = feature_with_submodule();
        commit_in(&folder.join("sub"));
        switch_to_a_branch_without_the_submodule(&folder);
        std::fs::remove_dir_all(folder.join("sub")).unwrap();

        assert!(holds_work_in(&folder).await);
    }

    #[tokio::test]
    async fn an_untracked_file_in_a_submodule_the_branch_no_longer_has_is_work() {
        let (_scratch, folder) = feature_with_submodule();
        switch_to_a_branch_without_the_submodule(&folder);
        std::fs::write(folder.join("sub/draft.txt"), "draft\n").unwrap();

        assert!(holds_work_in(&folder).await);
    }

    #[tokio::test]
    async fn a_commit_or_a_stash_in_a_deinitialised_submodule_is_work() {
        let (_scratch, folder) = feature_with_submodule();
        commit_in(&folder.join("sub"));
        git_in(&folder, &["submodule", "deinit", "-q", "-f", "--all"]);
        assert!(!folder.join("sub/.git").exists());
        assert!(repository_kept_for(&folder, "sub").is_dir());
        assert!(holds_work_in(&folder).await);

        let (_scratch, folder) = feature_with_submodule();
        std::fs::write(folder.join("sub/readme.txt"), "changed\n").unwrap();
        git_in(&folder.join("sub"), &["stash", "push", "-q"]);
        git_in(&folder, &["submodule", "deinit", "-q", "--all"]);
        assert!(holds_work_in(&folder).await);
    }

    #[tokio::test]
    async fn a_submodule_with_nothing_of_its_own_is_no_work_deinitialised_or_left_by_the_branch() {
        let (_scratch, folder) = feature_with_submodule();
        switch_to_a_branch_without_the_submodule(&folder);
        assert!(!holds_work_in(&folder).await);
        std::fs::remove_dir_all(folder.join("sub")).unwrap();
        assert!(!holds_work_in(&folder).await);

        let (_scratch, folder) = feature_with_submodule();
        git_in(&folder, &["submodule", "deinit", "-q", "--all"]);
        assert!(!holds_work_in(&folder).await);
    }

    #[tokio::test]
    async fn a_commit_in_a_submodule_nested_in_one_the_branch_no_longer_has_is_work() {
        let (scratch, top) = repository();
        let inner = scratch.path().join("inner-upstream");
        upstream_at(&inner);
        let upstream = scratch.path().join("upstream");
        upstream_at(&upstream);
        git_allowing_files(
            &upstream,
            &["submodule", "add", "-q", inner.to_str().unwrap(), "lib/in"],
        );
        git_in(&upstream, &["commit", "-q", "-m", "add inner"]);
        let folder = worktree_with_submodule(&top, "vendor/sub", &upstream);
        git_in(&folder, &["checkout", "-q", "-b", "without", "HEAD~1"]);
        let nested = folder.join("vendor/sub/lib/in");
        let kept = repository_kept_for(&folder, "vendor/sub/modules/lib/in");
        assert!(kept.is_dir());
        assert!(!holds_work_in(&folder).await);

        commit_in(&nested);
        std::fs::remove_dir_all(folder.join("vendor")).unwrap();

        assert!(holds_work_in(&folder).await);
    }
}
