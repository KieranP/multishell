//! What requests carry of a worktree to make, remove or update.

use multishell_git::UpdateMethod;
use serde::{Deserialize, Serialize};

use super::control_id::{ProjectControlId, WorktreeControlId};

/// Which project a new worktree goes in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProjectReference {
    /// The project holding the directory the helper ran in.
    Holding { directory: String },
    Id {
        #[serde(rename = "_0")]
        id: ProjectControlId,
    },
}

/// A worktree the command line asks for, as the New Worktree sheet makes one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewWorktreeOrder {
    pub branch: String,
    pub project: ProjectReference,
    /// False checks out `branch`, which already exists.
    pub creates_branch: bool,
    /// `None` starts at the project's default branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_point: Option<String>,
    #[serde(rename = "agentID", default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    /// False leaves the view where it is, for `--background`.
    pub selects_worktree: bool,
}

/// A row's Remove without its dialog.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeRemovalOrder {
    #[serde(rename = "worktreeID")]
    pub worktree: WorktreeControlId,
    pub deletes_branch: bool,
    pub forces_branch_deletion: bool,
    pub force: bool,
}

/// A row's Merge from Base or Rebase onto Base without its question.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeUpdateOrder {
    #[serde(rename = "worktreeID")]
    pub worktree: WorktreeControlId,
    pub method: UpdateMethod,
    /// Past a working agent.
    pub force: bool,
    pub allows_rewriting_pushed_branch: bool,
}
