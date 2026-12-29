use serde::{Deserialize, Serialize};

use crate::editor_launch::EditorRun;
use crate::repository_facts::RepositoryQuestion;

/// What `request_answers::tools` answers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ToolRequest {
    FindEditors(FindEditors),
    /// An editor's command handed a worktree or a file, answered as it ends.
    RunEditor(EditorRun),
    FindShells(FindShells),
    /// Which repository a checkout is of, for the app to ask the services about;
    /// answered `None` where the folder is not there.
    ReadRepository(RepositoryQuestion),
    AskLoginShellAgain(AskLoginShellAgain),
}

/// Which catalogue editors have their command on the host's login shell PATH,
/// as catalogue ids.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct FindEditors;

/// The shells a tab there can start.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct FindShells;

/// The host's login shell run again, as what it has installed is refreshed;
/// every later request finds its tools on the PATH it gives.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct AskLoginShellAgain;
