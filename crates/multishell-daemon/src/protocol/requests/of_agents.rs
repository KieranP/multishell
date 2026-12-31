use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::agent_hooks::AgentHookChange;
use crate::auto_rename::RenameRun;
use crate::control::wire_uuid;

/// What `request_answers::agents` answers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AgentRequest {
    FindAgents(FindAgents),
    AutoRename(AutoRename),
    ReadAgentHooks(ReadAgentHooks),
    ChangeAgentHooks(ChangeAgentHooks),
}

/// Which catalogue agents are on the host's login shell PATH.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct FindAgents;

/// `operation` names the run for a `StopOperation`, which removing the
/// worktree or quitting sends.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct AutoRename {
    #[serde(with = "wire_uuid")]
    pub(crate) operation: Uuid,
    pub(crate) run: RenameRun,
}

/// Each agent's hook file on the host and whether ours are in it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ReadAgentHooks;

/// Answered with every agent's file as the change left it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ChangeAgentHooks {
    pub(crate) agent: String,
    pub(crate) change: AgentHookChange,
}
