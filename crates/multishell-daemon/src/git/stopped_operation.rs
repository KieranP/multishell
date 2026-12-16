//! What a checkout's git directory says is stopped partway, read from the
//! files git leaves there, with git asked only where it keeps no such file.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{LOCAL_PREFIX, lines, record_directory_from_git_file, run};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateMethod {
    Merge,
    Rebase,
}

impl UpdateMethod {
    pub fn subcommand(self) -> &'static str {
        match self {
            UpdateMethod::Merge => "merge",
            UpdateMethod::Rebase => "rebase",
        }
    }

    /// As a person would type it.
    pub fn command(self) -> String {
        format!("git {}", self.subcommand())
    }

    /// Finishes one stopped on conflicts.
    pub fn continue_command(self) -> String {
        format!("{} --continue", self.command())
    }

    /// The same for an agent: `--continue` opens the message's editor, which
    /// with no terminal waits for ever. `GIT_EDITOR` outranks `core.editor`.
    pub fn agent_continue_command(self) -> String {
        format!("env GIT_EDITOR=true {}", self.continue_command())
    }
}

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

    /// The commit a rebase began from and the one it moves onto, or the commit
    /// a merge takes in. A `rebase -r` writes MERGE_HEAD at each merge step.
    fn mark_of(&self, method: UpdateMethod) -> String {
        let lines: Vec<String> = match method {
            UpdateMethod::Merge => self.first_line("MERGE_HEAD").into_iter().collect(),
            UpdateMethod::Rebase => self
                .rebase_commits()
                .into_iter()
                .flatten()
                .flatten()
                .collect(),
        };
        lines.join(" ")
    }

    /// `orig-head` and `onto` of each state a rebase may keep.
    fn rebase_commits(&self) -> [[Option<String>; 2]; 2] {
        REBASE_STATES.map(|state| {
            ["orig-head", "onto"].map(|name| self.first_line(&format!("{state}/{name}")))
        })
    }

    /// A rebase begun detached writes the words "detached HEAD" there.
    fn rebased_branch(&self) -> Option<String> {
        let reference = REBASE_STATES
            .iter()
            .find_map(|state| self.first_line(&format!("{state}/head-name")))?;
        reference.strip_prefix(LOCAL_PREFIX).map(str::to_owned)
    }
}

/// A merge or rebase stopped partway, whoever began it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnfinishedUpdate {
    pub method: UpdateMethod,
    /// What tells it from a later one of its kind.
    pub mark: String,
    /// The branch a rebase will put back, which git lists the worktree without.
    pub rebased_branch: Option<String>,
}

pub(crate) async fn update_stop(checkout: &Path) -> Option<UnfinishedUpdate> {
    read_git_directory(checkout, |directory| {
        let method = directory.unfinished_update()?;
        Some(UnfinishedUpdate {
            method,
            mark: directory.mark_of(method),
            rebased_branch: directory.rebased_branch(),
        })
    })
    .await
    .flatten()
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

/// The lock another git holds on the checkout's index.
pub(crate) async fn held_index_lock(checkout: &Path) -> Option<PathBuf> {
    read_git_directory(checkout, |directory| {
        directory
            .has("index.lock")
            .then(|| directory.0.join("index.lock"))
    })
    .await
    .flatten()
}

/// The merge or rebase stopped partway in the checkout, whoever started it.
pub(crate) async fn unfinished_update(checkout: &Path) -> Option<UpdateMethod> {
    read_git_directory(checkout, GitDirectory::unfinished_update)
        .await
        .flatten()
}

/// A pick list outlives its CHERRY_PICK_HEAD once a stop is committed by hand.
pub(crate) async fn is_picking_commits(git: &Path, checkout: &Path) -> bool {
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
pub(crate) async fn is_stop_from(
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
            let commits = read_git_directory(checkout, GitDirectory::rebase_commits);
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
