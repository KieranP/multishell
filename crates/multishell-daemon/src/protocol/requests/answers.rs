//! Which answer each request has, written once for the app's end and the daemon's.

use std::path::PathBuf;

use multishell_core::shared::terminal::TerminalSize;
use multishell_git::{
    FileListing, FolderContents, FolderKind, ListedWorktree, NewWorktreeBranches, TextSearchAnswer,
    UnfinishedUpdate, WorktreeStatus,
};

use super::*;
use crate::agent_detection::HostAgents;
use crate::agent_hooks::AgentHookFile;
use crate::auto_rename::RenameOutcome;
use crate::debug_counts::DebugCounts;
use crate::editor_launch::{EditorRun, EditorRunFailure};
use crate::file_reading::{FileOpening, FileRead, ImageBytes, LinkOpening};
use crate::git_watch::SharedSettingsReading;
use crate::protocol::{FoundSession, ReplyBody};
use crate::repository_facts::{RepositoryFacts, RepositoryQuestion};
use crate::shell_detection::HostShells;
use crate::worktrees::{
    BaseUpdate, BaseUpdateCheck, BaseUpdateOutcome, BaseUpdateRefusal, BranchOutcome, BranchPush,
    BranchPushCheck, BranchPushRefusal, BranchRemoval, CheckedBaseUpdate, CheckedBranchPush,
    FoundAtPath, RemovalFacts, UpdateAbort, UpdateAbortOutcome, UpdateConflicts, WorktreeRemoval,
};

/// A request with the type that answers it, which both ends are compiled against.
pub(crate) trait Request: Into<RequestBody> {
    type Answer;

    fn reply(answer: Self::Answer) -> ReplyBody;

    /// `None` for a reply to another kind of request.
    fn answer_in(reply: ReplyBody) -> Option<Self::Answer>;
}

macro_rules! answered_with {
    ($($request:ty as $kind:ident::$name:ident => $reply:ident($answer:ty);)+) => {$(
        impl From<$request> for RequestBody {
            fn from(request: $request) -> RequestBody {
                $kind::$name(request).into()
            }
        }

        impl Request for $request {
            type Answer = $answer;

            fn reply(answer: $answer) -> ReplyBody {
                ReplyBody::$reply(answer)
            }

            fn answer_in(reply: ReplyBody) -> Option<$answer> {
                match reply {
                    ReplyBody::$reply(answer) => Some(answer),
                    _ => None,
                }
            }
        }
    )+};
}

macro_rules! answered_done {
    ($($request:ty as $kind:ident::$name:ident;)+) => {$(
        impl From<$request> for RequestBody {
            fn from(request: $request) -> RequestBody {
                $kind::$name(request).into()
            }
        }

        impl Request for $request {
            type Answer = ();

            fn reply((): ()) -> ReplyBody {
                ReplyBody::Done
            }

            fn answer_in(reply: ReplyBody) -> Option<()> {
                (reply == ReplyBody::Done).then_some(())
            }
        }
    )+};
}

macro_rules! kinds_of_request {
    ($($kind:ident as $name:ident;)+) => {$(
        impl From<$kind> for RequestBody {
            fn from(request: $kind) -> RequestBody {
                RequestBody::$name(request)
            }
        }
    )+};
}

kinds_of_request! {
    WorktreeRequest as Worktree;
    AgentRequest as Agent;
    ToolRequest as Tool;
    FileRequest as File;
}

answered_done! {
    Instruction as RequestBody::Instruction;
    ReadBranches as RequestBody::ReadBranches;
    AddWorktree as WorktreeRequest::AddWorktree;
    FetchProject as WorktreeRequest::FetchProject;
    FetchBase as WorktreeRequest::FetchBase;
    BranchPush as WorktreeRequest::PushBranch;
    RunHook as WorktreeRequest::RunHook;
    AskLoginShellAgain as ToolRequest::AskLoginShellAgain;
}

answered_with! {
    SessionLaunch as RequestBody::OpenSession => SessionOpened(SessionId);
    Attach as RequestBody::Attach => Attached(TerminalSize);
    FindSession as RequestBody::FindSession => SessionFound(Option<FoundSession>);
    ReadStatus as RequestBody::ReadStatus => Status(Option<WorktreeStatus>);
    ReadDebugCounts as RequestBody::ReadDebugCounts => DebugCounts(DebugCounts);
    WriteNote as RequestBody::WriteNote => NoteWritten(PathBuf);
    SearchText as RequestBody::SearchText
        => TextSearched(TextSearchAnswer);

    ReadFolderKind as WorktreeRequest::ReadFolderKind => FolderKind(FolderKind);
    HasFolder as WorktreeRequest::HasFolder => HasFolder(bool);
    ListWorktrees as WorktreeRequest::ListWorktrees => Worktrees(Vec<ListedWorktree>);
    ReadNewWorktreeBranches as WorktreeRequest::ReadNewWorktreeBranches
        => NewWorktreeBranches(NewWorktreeBranches);
    ReadBlockingBranch as WorktreeRequest::ReadBlockingBranch => BlockingBranch(Option<String>);
    BaseUpdateCheck as WorktreeRequest::CheckBaseUpdate
        => BaseUpdateChecked(Result<CheckedBaseUpdate, BaseUpdateRefusal>);
    BaseUpdate as WorktreeRequest::UpdateFromBase => BaseUpdateRan(BaseUpdateOutcome);
    ReadUnfinishedUpdate as WorktreeRequest::ReadUnfinishedUpdate
        => UnfinishedUpdate(Option<UnfinishedUpdate>);
    ReadUpdateConflicts as WorktreeRequest::ReadUpdateConflicts
        => UpdateConflicts(Option<UpdateConflicts>);
    UpdateAbort as WorktreeRequest::AbortUpdate => UpdateAbortRan(UpdateAbortOutcome);
    BranchPushCheck as WorktreeRequest::CheckBranchPush
        => BranchPushChecked(Result<CheckedBranchPush, BranchPushRefusal>);
    ReadRemovalFacts as WorktreeRequest::ReadRemovalFacts => RemovalFacts(RemovalFacts);
    JudgeRemoval as WorktreeRequest::JudgeRemoval => FoundAtPath(FoundAtPath);
    WorktreeRemoval as WorktreeRequest::RemoveWorktree => FoundAtPath(FoundAtPath);
    BranchRemoval as WorktreeRequest::RemoveBranch => BranchRemoved(BranchOutcome);
    PlaceFiles as WorktreeRequest::PlaceFiles => FilesPlaced(Vec<String>);
    ReadSharedSettings as WorktreeRequest::ReadSharedSettings
        => SharedSettings(SharedSettingsReading);
    WriteSharedSettings as WorktreeRequest::WriteSharedSettings
        => SharedSettings(SharedSettingsReading);
    HasChangesPastHead as WorktreeRequest::HasChangesPastHead
        => HasChangesPastHead(Option<bool>);

    FindAgents as AgentRequest::FindAgents => Agents(HostAgents);
    AutoRename as AgentRequest::AutoRename => Renamed(RenameOutcome);
    ReadAgentHooks as AgentRequest::ReadAgentHooks => AgentHooks(Vec<AgentHookFile>);
    ChangeAgentHooks as AgentRequest::ChangeAgentHooks => AgentHooks(Vec<AgentHookFile>);

    FindEditors as ToolRequest::FindEditors => Editors(Vec<String>);
    EditorRun as ToolRequest::RunEditor => EditorRan(Result<(), EditorRunFailure>);
    FindShells as ToolRequest::FindShells => Shells(HostShells);
    RepositoryQuestion as ToolRequest::ReadRepository => Repository(Option<Box<RepositoryFacts>>);

    ListFiles as FileRequest::ListFiles => Files(Box<FileListing>);
    ReadFolder as FileRequest::ReadFolder => FolderContents(FolderContents);
    OpenFile as FileRequest::OpenFile => FileOpening(FileOpening);
    OpenLink as FileRequest::OpenLink => LinkOpening(LinkOpening);
    ReadFile as FileRequest::ReadFile => FileRead(Box<FileRead>);
    IsFileGone as FileRequest::IsFileGone => IsFileGone(bool);
    ReadPageImage as FileRequest::ReadPageImage => PageImage(Option<ImageBytes>);
}
