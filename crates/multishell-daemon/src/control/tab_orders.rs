//! What requests about tabs carry: a tab or a pane to open, a find bar's step, a review comment.

use multishell_core::model::review_comment::DiffSide;
use multishell_core::shared::layout::SplitAxis;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::control_id::WorktreeControlId;
use super::wire_uuid;

/// What a new pane runs: a shell where nothing is asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaneProgramOrder {
    #[serde(rename = "agentID", default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    /// Run through the login shell, a shell taking over when it quits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<Vec<String>>,
}

/// A tab the command line asks for: a shell, an agent or a command.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewTabOrder {
    #[serde(rename = "worktreeID")]
    pub worktree: WorktreeControlId,
    #[serde(flatten)]
    pub program: PaneProgramOrder,
}

/// A pane the command line asks for beside another.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitPaneOrder {
    pub axis: SplitAxis,
    #[serde(
        rename = "tabID",
        default,
        skip_serializing_if = "Option::is_none",
        with = "wire_uuid::optional"
    )]
    pub tab_id: Option<Uuid>,
    #[serde(
        rename = "paneID",
        default,
        skip_serializing_if = "Option::is_none",
        with = "wire_uuid::optional"
    )]
    pub pane_id: Option<Uuid>,
    #[serde(flatten)]
    pub program: PaneProgramOrder,
}

/// What `tabs find` asks of a find bar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FindBarAction {
    Close {},
    Next {},
    /// The bar opens with this text, as typing it into the field.
    Open {
        #[serde(rename = "_0")]
        text: String,
    },
    Previous {},
}

/// A review comment the command line asks for, on lines of a file shown in a tab.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewCommentOrder {
    /// `None` for the one in view.
    #[serde(
        rename = "worktreeID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub worktree: Option<WorktreeControlId>,
    /// Relative to the worktree.
    pub path: String,
    pub side: DiffSide,
    /// The first and the last, any a client sends: the app refuses a file no such lines.
    pub lines: [i64; 2],
    pub text: String,
}
