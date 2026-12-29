//! What the app asks a host's daemon to watch, and what it hears back.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use multishell_git::{DefaultBranch, MergeVerdict, StatusCounting, WorktreeStatus};
use serde::{Deserialize, Serialize};

use super::own_branches::CheckedOutBranches;
use super::shared_settings::SharedSettingsReading;

/// Every project and worktree the app shows from this host; each order
/// replaces the last.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitWatchOrder {
    pub projects: Vec<WatchedProject>,
    pub counting: StatusCounting,
    /// A window of the app is in front; behind another app only `read_behind`
    /// has its status read.
    pub is_frontmost: bool,
    /// The worktree a window on screen shows the files of, whose status is read
    /// with another app in front too.
    #[serde(with = "multishell_core::shared::wire_path::option")]
    pub read_behind: Option<PathBuf>,
}

impl GitWatchOrder {
    /// Whether `project` is in it with a worktree at `folder`; two projects may list one path.
    pub(super) fn lists(&self, project: &Path, folder: &Path) -> bool {
        let mut projects = self.projects.iter();
        let project = projects.find(|it| it.folder == project);
        project.is_some_and(|it| it.worktrees.iter().any(|it| it.folder == folder))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchedProject {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub folder: PathBuf,
    /// The project's own setting, which detection never overrides.
    pub default_branch_override: Option<String>,
    pub worktrees: Vec<WatchedWorktree>,
}

impl WatchedProject {
    /// Whether a scan of its branches would tell both the same. Showing a row or writing
    /// in it asks only for its status.
    pub(super) fn is_scanned_alike(&self, other: &WatchedProject) -> bool {
        self.folder == other.folder
            && self.default_branch_override == other.default_branch_override
            && self.worktrees.len() == other.worktrees.len()
            && self
                .worktrees
                .iter()
                .zip(&other.worktrees)
                .all(|(it, other)| {
                    it.folder == other.folder
                        && it.branch == other.branch
                        && it.is_in_worktree_folder == other.is_in_worktree_folder
                })
    }

    pub(super) fn has_a_worktree_made_since(&self, before: &WatchedProject) -> bool {
        let made = |project: &WatchedProject, folder: &Path| {
            let mut worktrees = project.worktrees.iter();
            worktrees.any(|it| it.folder == folder && !it.is_being_written)
        };
        self.worktrees
            .iter()
            .any(|it| made(self, &it.folder) && !made(before, &it.folder))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchedWorktree {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub folder: PathBuf,
    /// As the app last listed it; a status naming another asks for a list.
    pub branch: Option<String>,
    pub is_primary: bool,
    pub is_bare: bool,
    /// On screen or selected: only these are read on a change or a round.
    pub is_wanted: bool,
    /// An add, a create or a removal is writing there, so the app takes no status of it.
    pub is_being_written: bool,
    /// Where the app makes worktrees, whose branches do not follow by choice
    /// the one they were cut from.
    pub is_in_worktree_folder: bool,
}

impl WatchedWorktree {
    /// A bare one has no files to read the status of.
    pub fn is_status_wanted(&self) -> bool {
        self.is_wanted && !self.is_bare && !self.is_being_written
    }
}

/// What a watch tells the app, each only when it changed bar `ServiceBranches`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GitStateEvent {
    Status {
        #[serde(with = "multishell_core::shared::wire_path")]
        worktree: PathBuf,
        status: WorktreeStatus,
    },
    Branches {
        #[serde(with = "multishell_core::shared::wire_path")]
        project: PathBuf,
        default_branch: Option<DefaultBranch>,
        /// What detection alone finds, the override set aside, without its remote.
        detected_default_branch: Option<String>,
        /// Seconds since the epoch, by local branch name.
        last_commits: HashMap<String, i64>,
        /// The commit each worktree's branch is at, by branch.
        tips: HashMap<String, String>,
    },
    /// Every verdict the project has, by branch; a branch absent is unknown.
    Merges {
        #[serde(with = "multishell_core::shared::wire_path")]
        project: PathBuf,
        verdicts: HashMap<String, MergeVerdict>,
    },
    /// Paths changed in a worktree, relative to it, a folder standing for
    /// what is under it; `None` where its git changed, which may move any file's diff.
    FilesChanged {
        #[serde(with = "multishell_core::shared::wire_path")]
        worktree: PathBuf,
        paths: Option<Vec<String>>,
    },
    /// Sent once for each project first watched, then on each change.
    ProjectPresence {
        #[serde(with = "multishell_core::shared::wire_path")]
        project: PathBuf,
        is_missing: bool,
    },
    /// Sent once for each project first watched, then as its
    /// `.multishell.json` moves; not for a project that is missing.
    SharedSettings {
        #[serde(with = "multishell_core::shared::wire_path")]
        project: PathBuf,
        reading: SharedSettingsReading,
    },
    /// Sent after every scan, as the app reads the services by when it came.
    ServiceBranches {
        #[serde(with = "multishell_core::shared::wire_path")]
        project: PathBuf,
        /// `None` where git could not read the refs.
        branches: Option<CheckedOutBranches>,
        /// A fetch of the project landed since the scan before.
        follows_fetch: bool,
    },
    /// git's worktree records moved, or a worktree's branch is not the one
    /// the order names: the app lists the project's worktrees again.
    WorktreesChanged {
        #[serde(with = "multishell_core::shared::wire_path")]
        project: PathBuf,
    },
}
