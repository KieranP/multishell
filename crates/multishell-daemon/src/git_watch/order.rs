//! What the app asks a host's daemon to watch, and what it hears back.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use multishell_core::model::settings::ServiceIntegration;
use multishell_core::shared::files_panel::ServicePage;
use serde::{Deserialize, Serialize};

use super::shared_settings::SharedSettingsReading;
use crate::git::{MergeState, StatusCounting, WorktreeStatus};
use crate::services::{CiPageReading, ProjectServices, PullRequestPageReading};

/// Every project and worktree the app shows from this host; each order
/// replaces the last.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitWatchOrder {
    pub projects: Vec<WatchedProject>,
    pub counting: StatusCounting,
    /// A window of the app is in front; behind another app only the panel's
    /// worktree has its status read, where `is_read_behind`.
    pub is_frontmost: bool,
    /// `None` where the panel is on no worktree of this host.
    pub panel: Option<WatchedPanel>,
}

impl GitWatchOrder {
    /// The worktree whose status is read whatever app is in front.
    pub(super) fn worktree_read_behind(&self) -> Option<&Path> {
        let panel = self.panel.as_ref().filter(|it| it.is_read_behind)?;
        Some(&panel.worktree)
    }
}

/// The worktree the files panel is on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchedPanel {
    #[serde(with = "crate::protocol::wire_path")]
    pub worktree: PathBuf,
    /// The services' page the panel is open on, whose reads are its own.
    pub page: Option<ServicePage>,
    /// The ids of the CI page's earlier runs open on their workflows.
    pub opened_runs: Vec<String>,
    /// The window is on screen showing the worktree's files, so its status is
    /// read with another app in front too.
    pub is_read_behind: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchedProject {
    #[serde(with = "crate::protocol::wire_path")]
    pub folder: PathBuf,
    /// The project's own setting, which detection never overrides.
    pub default_branch_override: Option<String>,
    /// Those turned on in the project's own settings.
    pub integrations: Vec<ServiceIntegration>,
    pub worktrees: Vec<WatchedWorktree>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchedWorktree {
    #[serde(with = "crate::protocol::wire_path")]
    pub folder: PathBuf,
    /// As the app last listed it; a status naming another asks for a list.
    pub branch: Option<String>,
    pub is_primary: bool,
    pub is_bare: bool,
    /// On screen or selected: only these are read on a change or a round.
    pub is_wanted: bool,
    /// The sidebar draws its row, or it is selected: what its services are
    /// read for.
    pub is_in_view: bool,
    /// Where the app makes worktrees, whose branches do not follow by choice
    /// the one they were cut from.
    pub is_in_worktree_folder: bool,
}

/// The default branch a project's merges are measured against.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefaultBranchName {
    /// As git prints it short: `origin/main`.
    pub short_name: String,
    /// What a worktree on it has as its own branch: `main`.
    pub name_without_remote: String,
}

/// What a watch tells the app, each only when it changed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GitStateEvent {
    Status {
        #[serde(with = "crate::protocol::wire_path")]
        worktree: PathBuf,
        status: WorktreeStatus,
    },
    Branches {
        #[serde(with = "crate::protocol::wire_path")]
        project: PathBuf,
        default_branch: Option<DefaultBranchName>,
        /// Seconds since the epoch, by local branch name.
        last_commits: HashMap<String, i64>,
    },
    /// Every verdict the project has, by branch; a branch absent is unknown.
    Merges {
        #[serde(with = "crate::protocol::wire_path")]
        project: PathBuf,
        states: HashMap<String, MergeState>,
    },
    /// Paths changed in a worktree, relative to it, a folder standing for
    /// what is under it; `None` where its git changed, which may move any file's diff.
    FilesChanged {
        #[serde(with = "crate::protocol::wire_path")]
        worktree: PathBuf,
        paths: Option<Vec<String>>,
    },
    /// Sent once for each project first watched, then on each change.
    ProjectPresence {
        #[serde(with = "crate::protocol::wire_path")]
        project: PathBuf,
        is_missing: bool,
    },
    /// Sent once for each project first watched, then as its
    /// `.multishell.json` moves; not for a project that is missing.
    SharedSettings {
        #[serde(with = "crate::protocol::wire_path")]
        project: PathBuf,
        reading: SharedSettingsReading,
    },
    /// Sent once a project's first scan is in, then on each change bar how old
    /// an answer is.
    Services {
        #[serde(with = "crate::protocol::wire_path")]
        project: PathBuf,
        services: ProjectServices,
    },
    /// What the panel's pull request page read of a worktree.
    PullRequestPage {
        #[serde(with = "crate::protocol::wire_path")]
        worktree: PathBuf,
        reading: PullRequestPageReading,
    },
    /// What the panel's CI page read of a worktree.
    CiPage {
        #[serde(with = "crate::protocol::wire_path")]
        worktree: PathBuf,
        reading: CiPageReading,
    },
    /// git's worktree records moved, or a worktree's branch is not the one
    /// the order names: the app lists the project's worktrees again.
    WorktreesChanged {
        #[serde(with = "crate::protocol::wire_path")]
        project: PathBuf,
    },
}
