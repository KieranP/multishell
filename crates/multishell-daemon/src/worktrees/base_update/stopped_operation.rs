//! What a checkout's git directory says is stopped partway, read from the
//! files git leaves there, with git asked only where it keeps no such file.

use std::path::{Path, PathBuf};

use super::UpdateMethod;
use crate::git::{lines, record_directory_from_git_file, run};

const REBASE_STATES: [&str; 2] = ["rebase-merge", "rebase-apply"];

/// `.git` itself in a main checkout, the record its file names in a linked one.
struct GitDirectory(PathBuf);

impl GitDirectory {
    fn of_checkout(checkout: &Path) -> Option<GitDirectory> {
        let dot_git = checkout.join(".git");
        if dot_git.is_dir() {
            return Some(GitDirectory(dot_git));
        }
        record_directory_from_git_file(checkout).map(GitDirectory)
    }

    fn has(&self, name: &str) -> bool {
        self.0.join(name).exists()
    }

    fn first_line(&self, name: &str) -> Option<String> {
        let text = std::fs::read_to_string(self.0.join(name)).ok()?;
        text.lines().next().map(str::to_owned)
    }

    /// git's own mark of a `git am`, in the `rebase-apply` it shares with a rebase.
    fn is_applying_patches(&self) -> bool {
        self.has("rebase-apply/applying")
    }

    fn unfinished_update(&self) -> Option<UpdateMethod> {
        let is_rebasing =
            self.has("rebase-merge") || (self.has("rebase-apply") && !self.is_applying_patches());
        if is_rebasing {
            return Some(UpdateMethod::Rebase);
        }
        self.has("MERGE_HEAD").then_some(UpdateMethod::Merge)
    }
}

async fn read_git_directory<Read: Send + 'static>(
    checkout: &Path,
    read: impl FnOnce(&GitDirectory) -> Read + Send + 'static,
) -> Option<Read> {
    let checkout = checkout.to_path_buf();
    tokio::task::spawn_blocking(move || GitDirectory::of_checkout(&checkout).map(|it| read(&it)))
        .await
        .ok()
        .flatten()
}

/// The merge or rebase stopped partway in the checkout, whoever started it.
pub(super) async fn unfinished_update(checkout: &Path) -> Option<UpdateMethod> {
    read_git_directory(checkout, GitDirectory::unfinished_update)
        .await
        .flatten()
}

/// A pick list outlives its CHERRY_PICK_HEAD once a stop is committed by hand.
pub(super) async fn is_picking_commits(git: &Path, checkout: &Path) -> bool {
    let has_a_list = read_git_directory(checkout, |directory| {
        directory.has("sequencer/todo") || directory.is_applying_patches()
    });
    if has_a_list.await == Some(true) {
        return true;
    }
    for name in ["CHERRY_PICK_HEAD", "REVERT_HEAD"] {
        if pseudo_ref(git, checkout, name).await.is_some() {
            return true;
        }
    }
    false
}

/// Whether the stop there is of an update of `method` from `head` onto `tip`,
/// not one somebody else began just before.
pub(super) async fn is_stop_from(
    git: &Path,
    checkout: &Path,
    method: UpdateMethod,
    head: &str,
    tip: &str,
) -> bool {
    match method {
        UpdateMethod::Merge => {
            let merging = read_git_directory(checkout, |it| it.first_line("MERGE_HEAD"));
            merging.await.flatten().as_deref() == Some(tip)
                && pseudo_ref(git, checkout, "ORIG_HEAD").await.as_deref() == Some(head)
        }
        UpdateMethod::Rebase => {
            let commits = read_git_directory(checkout, |directory| {
                REBASE_STATES.map(|state| {
                    ["orig-head", "onto"]
                        .map(|name| directory.first_line(&format!("{state}/{name}")))
                })
            });
            let asked = [Some(head), Some(tip)];
            commits.await.is_some_and(|states| {
                states
                    .iter()
                    .any(|state| state.each_ref().map(Option::as_deref) == asked)
            })
        }
    }
}

/// A file in the git directory, or read through git where it keeps refs in
/// reftable; `show-ref --verify` takes no tag of the name.
async fn pseudo_ref(git: &Path, checkout: &Path, name: &'static str) -> Option<String> {
    let (line, is_reftable) = read_git_directory(checkout, move |directory| {
        (directory.first_line(name), directory.has("reftable"))
    })
    .await?;
    if line.is_some() || !is_reftable {
        return line;
    }
    let shown = run(git, checkout, &["show-ref", "--verify", name])
        .await
        .ok()?;
    if !shown.succeeded() {
        return None;
    }
    let line = lines(&shown.standard_output).into_iter().next()?;
    line.split_once(' ').map(|(commit, _)| commit.to_owned())
}
