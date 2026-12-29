use std::path::PathBuf;

use multishell_git::ChangesPastHead;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::control::wire_uuid;
use crate::worktrees::{
    BaseUpdate, BaseUpdateCheck, BranchPush, BranchPushCheck, BranchRemoval, FilePlacementOrder,
    HookRun, UpdateAbort, WorktreeAddition, WorktreeRemoval,
};

/// What `request_answers::worktrees` answers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WorktreeRequest {
    ReadFolderKind(ReadFolderKind),
    HasFolder(HasFolder),
    ListWorktrees(ListWorktrees),
    AddWorktree(AddWorktree),
    FetchProject(FetchProject),
    ReadNewWorktreeBranches(ReadNewWorktreeBranches),
    ReadBlockingBranch(ReadBlockingBranch),
    /// What refuses an update from the base, or asks about it, as of now.
    CheckBaseUpdate(BaseUpdateCheck),
    FetchBase(FetchBase),
    UpdateFromBase(BaseUpdate),
    ReadUnfinishedUpdate(ReadUnfinishedUpdate),
    ReadUpdateConflicts(ReadUpdateConflicts),
    AbortUpdate(UpdateAbort),
    /// What a new pull request needs pushed first, the remote asked too.
    CheckBranchPush(BranchPushCheck),
    PushBranch(BranchPush),
    ReadRemovalFacts(ReadRemovalFacts),
    JudgeRemoval(JudgeRemoval),
    RemoveWorktree(WorktreeRemoval),
    RemoveBranch(BranchRemoval),
    RunHook(RunHook),
    PlaceFiles(PlaceFiles),
    ReadSharedSettings(ReadSharedSettings),
    WriteSharedSettings(WriteSharedSettings),
    HasChangesPastHead(HasChangesPastHead),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ReadFolderKind {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub(crate) directory: PathBuf,
}

/// Answered off the connection's reading, as a dead mount may never answer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct HasFolder {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub(crate) folder: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ListWorktrees {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub(crate) project: PathBuf,
}

/// `operation` names the add for a `StopOperation`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct AddWorktree {
    #[serde(with = "wire_uuid")]
    pub(crate) operation: Uuid,
    pub(crate) addition: WorktreeAddition,
}

/// From the project's default remote, deleted branches pruned.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct FetchProject {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub(crate) project: PathBuf,
}

/// What the New Worktree sheet offers to branch from or check out.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ReadNewWorktreeBranches {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub(crate) project: PathBuf,
    pub(crate) default_branch_override: Option<String>,
}

/// The local branch a new `branch` would clash with, before a hook runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ReadBlockingBranch {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub(crate) project: PathBuf,
    pub(crate) branch: String,
}

/// The base's own remote, and nothing for a local base.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct FetchBase {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub(crate) worktree: PathBuf,
    pub(crate) base_ref: String,
}

/// The merge or rebase stopped there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ReadUnfinishedUpdate {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub(crate) worktree: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ReadUpdateConflicts {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub(crate) worktree: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ReadRemovalFacts {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub(crate) folder: PathBuf,
    pub(crate) is_detached: bool,
}

/// What stands at the path, or why it cannot go, before a hook runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct JudgeRemoval {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub(crate) project: PathBuf,
    #[serde(with = "multishell_core::shared::wire_path")]
    pub(crate) folder: PathBuf,
}

/// `operation` names the run for a `StopOperation`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct RunHook {
    #[serde(with = "wire_uuid")]
    pub(crate) operation: Uuid,
    pub(crate) run: HookRun,
}

/// One of a project's file lists put into a new worktree; `operation` names
/// it for a `StopOperation`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct PlaceFiles {
    #[serde(with = "wire_uuid")]
    pub(crate) operation: Uuid,
    pub(crate) placing: FilePlacementOrder,
}

/// A project's `.multishell.json` read and confined now, for a create or a
/// removal to use: the watch's last reading can be older than the file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ReadSharedSettings {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub(crate) project: PathBuf,
}

/// The whole file replaced, answered with it as read back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct WriteSharedSettings {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub(crate) project: PathBuf,
    pub(crate) text: String,
}

/// Whether what was merged and what came after it leave anything of a branch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct HasChangesPastHead {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub(crate) project: PathBuf,
    pub(crate) asked: ChangesPastHead,
}
