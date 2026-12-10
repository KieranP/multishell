//! What an agent session's shell runs first, built as it starts so a saved
//! tab resumes and a changed setting applies. See
//! Docs/design/agents/launch-arguments.md.

use multishell_core::model::session::TerminalSession;
use multishell_core::model::workspace::Workspace as SavedWorkspace;
use multishell_core::shared::agents::{
    CUSTOM_ID, Resumption, agent, agent_command, custom_command_line,
};
use multishell_core::shared::worktree_placeholder::PlaceholderValues;

use crate::worktrees;

/// The session's first program and what it reads from the environment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct AgentStart {
    pub(crate) command: Vec<String>,
    pub(crate) environment: Vec<(String, String)>,
}

/// What a launch knows beyond the saved workspace.
pub(super) struct StartFacts<'a> {
    pub(super) is_restored: bool,
    pub(super) task: Option<&'a str>,
    /// The login shell's file name, which says how a custom line quotes.
    pub(super) shell_name: &'a str,
}

/// `None` leaves a plain shell: a restored agent with nothing to resume, an
/// id no catalogue has, or a custom command left blank.
pub(super) fn agent_start(
    workspace: &SavedWorkspace,
    session: &TerminalSession,
    agent_id: &str,
    facts: &StartFacts<'_>,
) -> Option<AgentStart> {
    let worktree = workspace.worktree(&session.worktree_id)?;
    let project = workspace.project(&worktree.project_id)?;
    let port = workspace
        .port_of(worktree.id())
        .and_then(|port| u16::try_from(port).ok());
    let name = worktrees::display_name(workspace, worktree);
    let values = PlaceholderValues::of(project, worktree, name, port);
    if agent_id == CUSTOM_ID {
        let line = custom_command_line(
            &workspace.custom_agent_command,
            &values,
            facts.shell_name,
            facts.task.unwrap_or_default(),
        );
        if line.text().is_empty() {
            return None;
        }
        // The line is the user's shell text, which the login shell reads whole.
        return Some(AgentStart {
            command: vec!["eval".to_owned(), line.text().to_owned()],
            environment: line
                .environment()
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
                .collect(),
        });
    }
    let agent = agent(agent_id)?;
    let is_beside_another_tab_of_its_agent = workspace.sessions.iter().any(|other| {
        other.id != session.id
            && other.worktree_id == session.worktree_id
            && other.agent_id.as_deref() == Some(agent_id)
    });
    let resumption = Resumption {
        is_restored: facts.is_restored,
        conversation: session.agent_conversation_id.as_deref(),
        is_beside_another_tab_of_its_agent,
    };
    let flags = workspace.effective_agent_flags(project, agent_id);
    let command = agent_command(agent, resumption, flags, &values, facts.task)?;
    Some(AgentStart {
        command,
        environment: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use multishell_core::model::project::Project;
    use multishell_core::model::worktree::Worktree;

    use super::*;

    fn workspace_with(agents: &[&str]) -> SavedWorkspace {
        let project = Project::new(Path::new("/repos/demo"));
        let mut worktree = Worktree::new(
            Path::new("/repos/demo-worktrees/feat"),
            project.id().clone(),
            "abc1234".to_owned(),
        );
        worktree.branch = Some("feat".to_owned());
        let mut workspace = SavedWorkspace {
            projects: vec![project],
            worktrees: vec![worktree],
            ..SavedWorkspace::default()
        };
        for id in agents {
            let mut session = TerminalSession::new(
                PathBuf::from("/repos/demo-worktrees/feat"),
                PathBuf::from("/repos/demo-worktrees/feat"),
                String::new(),
            );
            session.agent_id = Some((*id).to_owned());
            workspace.sessions.push(session);
        }
        workspace
    }

    fn fresh(task: Option<&str>) -> StartFacts<'_> {
        StartFacts {
            is_restored: false,
            task,
            shell_name: "zsh",
        }
    }

    fn restored() -> StartFacts<'static> {
        StartFacts {
            is_restored: true,
            task: None,
            shell_name: "zsh",
        }
    }

    fn start(workspace: &SavedWorkspace, facts: &StartFacts<'_>) -> Option<AgentStart> {
        let session = &workspace.sessions[0];
        agent_start(
            workspace,
            session,
            session.agent_id.as_deref().unwrap(),
            facts,
        )
    }

    #[test]
    fn a_new_agent_tab_runs_its_flags_with_placeholders_then_its_task() {
        let mut workspace = workspace_with(&["claude"]);
        workspace
            .agent_flags
            .insert("claude".to_owned(), "--name {{branch}}".to_owned());

        let started = start(&workspace, &fresh(Some("Fix the build"))).unwrap();

        assert_eq!(
            started.command,
            ["claude", "--name", "feat", "--", "Fix the build"]
        );
        assert!(started.environment.is_empty());
    }

    #[test]
    fn a_restored_tab_resumes_by_conversation_else_its_latest() {
        let mut workspace = workspace_with(&["claude"]);
        assert_eq!(
            start(&workspace, &restored()).unwrap().command,
            ["claude", "--continue"]
        );

        workspace.sessions[0].agent_conversation_id = Some("c-9".to_owned());

        assert_eq!(
            start(&workspace, &restored()).unwrap().command,
            ["claude", "--resume", "c-9"]
        );
    }

    #[test]
    fn a_restored_tab_beside_another_of_its_agent_starts_fresh_rather_than_share_its_latest() {
        let workspace = workspace_with(&["codex", "codex"]);

        assert_eq!(start(&workspace, &restored()).unwrap().command, ["codex"]);
    }

    #[test]
    fn the_custom_command_runs_as_shell_text_reading_its_values_from_the_environment() {
        let mut workspace = workspace_with(&[CUSTOM_ID]);
        workspace.custom_agent_command = "my-agent --on {{branch}} {{task}}".to_owned();

        let started = start(&workspace, &fresh(Some("go"))).unwrap();

        assert_eq!(
            started.command,
            [
                "eval",
                r#"my-agent --on "$MULTISHELL_BRANCH" "$MULTISHELL_TASK""#
            ]
        );
        assert!(
            started
                .environment
                .contains(&("MULTISHELL_TASK".to_owned(), "go".to_owned()))
        );
        assert!(
            started
                .environment
                .contains(&("MULTISHELL_BRANCH".to_owned(), "feat".to_owned()))
        );
    }

    #[test]
    fn a_blank_custom_command_or_an_unknown_agent_leaves_a_plain_shell() {
        let workspace = workspace_with(&[CUSTOM_ID]);
        assert_eq!(start(&workspace, &fresh(None)), None);
        assert_eq!(start(&workspace_with(&["nonesuch"]), &fresh(None)), None);
    }
}
