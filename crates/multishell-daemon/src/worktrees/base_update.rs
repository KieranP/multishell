//! Merge from Base and Rebase onto Base on the worktree's host, a request to
//! each step the row names; see docs/design/worktrees/updating-from-base.md.

mod abort;
mod checks;
mod run;

use std::path::PathBuf;

use multishell_git::{UnfinishedUpdate, UpdateMethod};
use serde::{Deserialize, Serialize};

pub(crate) use abort::{abort_update, read_update_conflicts};
pub(crate) use checks::check_base_update;
pub(crate) use run::{fetch_base, update_from_base};

/// The most uncommitted changes a refusal lists before it counts the rest.
pub const LISTED_CHANGES: usize = 12;

/// An update as its menu item named it, to hold against what git says now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BaseUpdateCheck {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub worktree: PathBuf,
    pub branch: String,
    /// As git prints it short: `origin/main`.
    pub base: String,
    pub default_branch_override: Option<String>,
    pub method: UpdateMethod,
}

/// Nothing refuses it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckedBaseUpdate {
    /// What git is handed, as a tag may share the base's short name.
    pub base_ref: String,
    /// Only for a rebase, the one that rewrites.
    pub rewrites_pushed_branch: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BaseUpdateRefusal {
    /// A merge or rebase stopped partway there, whoever began it.
    UnfinishedUpdate(UpdateMethod),
    /// A cherry-pick, revert or `git am` stopped partway.
    PickingCommits,
    /// As status prints each.
    UncommittedChanges(Vec<String>),
    /// The worktree is on `to`, a short commit where detached.
    BranchMoved { to: String },
    /// `None` where the project has no base to update this branch from now.
    BaseChanged { to: Option<String> },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BaseUpdate {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub worktree: PathBuf,
    pub branch: String,
    /// As its check answered: `refs/remotes/origin/main`.
    pub base_ref: String,
    pub method: UpdateMethod,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BaseUpdateOutcome {
    Updated,
    /// Left in progress for someone to resolve.
    Stopped {
        conflicted_paths: Vec<String>,
    },
}

/// A stop and the paths it left unmerged.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateConflicts {
    pub stop: UnfinishedUpdate,
    /// Empty where a hook, not a conflict, stopped it, or each is resolved.
    pub paths: Vec<String>,
}

/// An abort of the one stop it names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateAbort {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub worktree: PathBuf,
    pub method: UpdateMethod,
    /// As its read gave it.
    pub mark: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateAbortOutcome {
    Aborted,
    /// It had ended already.
    NothingStopped,
    /// Another took its place and was left as it is.
    AnotherStopped {
        rebased_branch: Option<String>,
    },
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use multishell_git::test_repository::{
        commit_file, git_in, linked_worktree, repository, try_git,
    };

    use super::*;

    /// `origin/main` one unfetched commit past a `feature` worktree with one
    /// of its own, each writing readme.txt as given.
    pub(super) struct Behind {
        _scratch: tempfile::TempDir,
        pub(super) top: PathBuf,
        pub(super) feature: PathBuf,
        pub(super) landed: String,
    }

    /// Git as the daemon runs it has no identity of its own here, and must
    /// not sign with the account's.
    pub(super) fn set_identity(top: &Path) {
        for (key, value) in [
            ("user.name", "T"),
            ("user.email", "t@t"),
            ("commit.gpgsign", "false"),
            ("maintenance.auto", "false"),
        ] {
            git_in(top, &["config", key, value]);
        }
    }

    pub(super) fn feature_behind_origin(main_text: &str, feature_text: &str) -> Behind {
        let (scratch, top) = repository();
        set_identity(&top);
        commit_file(&top, "readme.txt", "hello\n");
        let origin = top.with_file_name("origin.git");
        let origin = origin.to_str().unwrap();
        git_in(&top, &["clone", "-q", "--bare", ".", origin]);
        git_in(&top, &["remote", "add", "origin", origin]);
        git_in(&top, &["fetch", "-q", "origin"]);
        let feature = linked_worktree(&top, "feature");
        commit_file(&feature, "feature.txt", "feature\n");
        if feature_text != "hello\n" {
            commit_file(&feature, "readme.txt", feature_text);
        }
        let fetched = git_in(&top, &["rev-parse", "HEAD"]);
        commit_file(&top, "landed.txt", "landed\n");
        if main_text != "hello\n" {
            commit_file(&top, "readme.txt", main_text);
        }
        git_in(&top, &["push", "-q", "origin", "main"]);
        git_in(&top, &["update-ref", "refs/remotes/origin/main", &fetched]);
        let landed = git_in(&top, &["rev-parse", "HEAD"]);
        Behind {
            _scratch: scratch,
            top,
            feature,
            landed,
        }
    }

    pub(super) fn idle() -> Behind {
        feature_behind_origin("hello\n", "hello\n")
    }

    pub(super) fn conflicting() -> Behind {
        feature_behind_origin("from main\n", "from feature\n")
    }

    /// Its refs moved to reftable, with `feature` added afresh. False where
    /// this git cannot keep them there.
    pub(super) fn keeps_refs_in_reftable(behind: &Behind) -> bool {
        try_git(
            &behind.top,
            &["worktree", "remove", "--force", "../feature"],
        );
        try_git(&behind.top, &["refs", "migrate", "--ref-format=reftable"]);
        let folder = behind.feature.to_str().unwrap();
        git_in(&behind.top, &["worktree", "add", "-q", folder, "feature"]);
        behind.top.join(".git/reftable").exists()
    }

    pub(super) fn update(behind: &Behind, method: UpdateMethod) -> BaseUpdate {
        BaseUpdate {
            worktree: behind.feature.clone(),
            branch: "feature".to_owned(),
            base_ref: "refs/remotes/origin/main".to_owned(),
            method,
        }
    }
}
