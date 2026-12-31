//! What a terminal should be, as saved, not a running process. The shell, port and tab it
//! resolves to as it starts stay out of the file, so a relaunched tab reads the settings again.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::project::HostName;
use super::worktree::WorktreeId;
use crate::shared::file_url;
use crate::shared::id::PaneId;
use crate::shared::path_id::path_as_id;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalSession {
    pub id: PaneId,
    #[serde(rename = "worktreeID")]
    pub worktree_id: WorktreeId,
    #[serde(with = "file_url::directory")]
    pub working_directory: PathBuf,
    /// A plain shell's is saved empty and put in words when drawn, or a tab
    /// saved under one language kept that language's word under the next.
    pub title: String,
    /// `None` runs the user's login shell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<Vec<String>>,
    /// The agent this tab was opened for; its command line is built when the
    /// shell starts, so a saved tab resumes and a new install applies.
    #[serde(rename = "agentID", default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    /// The conversation that agent last reported, which a relaunch resumes by
    /// id: the agent's own resume flag takes the latest, so two tabs came back as one.
    #[serde(
        rename = "agentConversationID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub agent_conversation_id: Option<String>,
    /// The project action this tab runs. Only a run asked for this time
    /// starts it, so a relaunch opens a shell here; see docs/design/actions.md.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_name: Option<String>,
}

/// A pane closed here whose host has yet to say its shell has ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwedClose {
    pub host: HostName,
    #[serde(rename = "sessionID")]
    pub session_id: PaneId,
}

impl TerminalSession {
    pub fn new(
        worktree_id: WorktreeId,
        working_directory: PathBuf,
        title: String,
    ) -> TerminalSession {
        TerminalSession {
            id: PaneId::new(),
            worktree_id,
            working_directory: path_as_id(&working_directory),
            title,
            command: None,
            agent_id: None,
            agent_conversation_id: None,
            action_name: None,
        }
    }

    pub fn is_action(&self) -> bool {
        self.action_name.is_some()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_session_is_written_with_the_keys_and_url_state_files_hold() {
        let mut session = TerminalSession::new(
            WorktreeId::new("/repos/demo"),
            PathBuf::from("/repos/demo"),
            String::new(),
        );
        session.agent_id = Some("claude".to_owned());

        let written = serde_json::to_value(&session).unwrap();

        assert_eq!(
            written,
            json!({
                "id": session.id.to_string(),
                "worktreeID": "/repos/demo",
                "workingDirectory": "file:///repos/demo/",
                "title": "",
                "agentID": "claude",
            })
        );
        assert_eq!(
            serde_json::from_value::<TerminalSession>(written).unwrap(),
            session
        );
    }

    #[test]
    fn a_session_missing_its_directory_or_title_is_no_session() {
        let id = PaneId::new();
        let no_title =
            json!({"id": id.to_string(), "worktreeID": "/w", "workingDirectory": "file:///w/"});
        let no_directory = json!({"id": id.to_string(), "worktreeID": "/w", "title": "sh"});
        assert!(serde_json::from_value::<TerminalSession>(no_title).is_err());
        assert!(serde_json::from_value::<TerminalSession>(no_directory).is_err());
    }

    #[test]
    fn runtime_state_is_not_read_from_the_file() {
        let read: TerminalSession = serde_json::from_value(json!({
            "id": PaneId::new().to_string(), "worktreeID": "/w", "workingDirectory": "file:///w/",
            "title": "sh", "shellOverride": "/bin/fish", "port": 3000, "command": ["htop"],
        }))
        .unwrap();
        let written = serde_json::to_value(&read).unwrap();
        assert!(written.get("shellOverride").is_none() && written.get("port").is_none());
        assert_eq!(read.command, Some(vec!["htop".to_owned()]));
    }
}
