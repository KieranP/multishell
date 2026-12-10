//! What the store keeps of an agent's tab: which agent it was opened for, so
//! a relaunch starts it again, and the conversation it last reported.

use super::WorkspaceStore;
use crate::shared::id::SessionId;

impl WorkspaceStore {
    /// Marks a session just opened as `agent`'s, titled by the agent's name.
    pub fn set_session_agent(&mut self, id: SessionId, agent: &str, title: &str) {
        if let Some(session) = self.workspace.sessions.iter_mut().find(|it| it.id == id) {
            session.agent_id = Some(agent.to_owned());
            title.clone_into(&mut session.title);
        }
    }

    /// `false` where nothing changed: a session's hooks report the same
    /// conversation on every turn, and each save rewrites the file.
    pub fn set_agent_conversation(&mut self, id: SessionId, conversation: &str) -> bool {
        let Some(session) = self.workspace.sessions.iter_mut().find(|it| it.id == id) else {
            return false;
        };
        if session.agent_id.is_none()
            || session.agent_conversation_id.as_deref() == Some(conversation)
        {
            return false;
        }
        session.agent_conversation_id = Some(conversation.to_owned());
        true
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::model::project::Project;
    use crate::model::workspace::Workspace;
    use crate::model::worktree::Worktree;
    use crate::store::StateFile;

    fn store_with_a_tab() -> (WorkspaceStore, SessionId) {
        let project = Project::new(Path::new("/repos/demo"));
        let worktree = Worktree::new(project.folder(), project.id().clone(), "a".to_owned());
        let id = worktree.id().clone();
        let workspace = Workspace {
            projects: vec![project],
            worktrees: vec![worktree],
            ..Workspace::default()
        };
        let mut store = WorkspaceStore::new(
            workspace,
            StateFile::new(PathBuf::from("/nonexistent/multishell-state.json")),
        );
        let tab = store.open_tab(&id, None, None).unwrap();
        (store, tab.focused_session_id)
    }

    #[test]
    fn an_agent_session_keeps_its_agent_and_takes_its_name_as_title() {
        let (mut store, session) = store_with_a_tab();

        store.set_session_agent(session, "claude", "Claude Code");

        let saved = &store.workspace().sessions[0];
        assert_eq!(saved.agent_id.as_deref(), Some("claude"));
        assert_eq!(saved.title, "Claude Code");
    }

    #[test]
    fn a_conversation_is_kept_for_an_agent_session_and_a_repeat_changes_nothing() {
        let (mut store, session) = store_with_a_tab();
        assert!(!store.set_agent_conversation(session, "c-1"));

        store.set_session_agent(session, "claude", "Claude Code");

        assert!(store.set_agent_conversation(session, "c-1"));
        assert!(!store.set_agent_conversation(session, "c-1"));
        assert!(store.set_agent_conversation(session, "c-2"));
        assert_eq!(
            store.workspace().sessions[0]
                .agent_conversation_id
                .as_deref(),
            Some("c-2")
        );
    }
}
