//! The coding agents people install, as a static table. Ids are strings in
//! the workspace so a newer build's agent loads harmlessly on an older one.

mod catalogue;
mod custom_command;
mod file_path_text;
mod launch;
mod mark;
mod one_shot;
mod status_glyphs;
mod task_argument;

pub use catalogue::AGENTS;
pub use custom_command::custom_command_line;
pub use file_path_text::{FileMentions, file_path_text};
pub use launch::{AgentStartKind, agent_command};
pub use mark::AgentMark;
pub use one_shot::{AgentModel, OneShot};
pub use status_glyphs::without_status_glyph;
use task_argument::TaskArgument;

pub use super::agent_ids::{CUSTOM_ID, NONE_ID};
pub(crate) use super::agent_ids::{RETIRED_IDS, effective_id};

pub const CLAUDE_ID: &str = "claude";
pub const CODEX_ID: &str = "codex";
pub const GEMINI_ID: &str = "gemini";
pub const ANTIGRAVITY_ID: &str = "antigravity";
pub const COPILOT_ID: &str = "copilot";
pub const OPENCODE_ID: &str = "opencode";

/// What a custom command writes for the task it starts on, and the variable
/// it reads the task from.
const TASK_TOKEN: &str = "{{task}}";
pub(super) const TASK_VARIABLE: &str = "MULTISHELL_TASK";
/// Stands for the conversation's id in `Agent::conversation_resume_arguments`.
const CONVERSATION_PLACEHOLDER: &str = "{conversation}";

/// A coding agent the app knows how to start.
#[derive(Debug, PartialEq, Eq)]
pub struct Agent {
    pub id: &'static str,
    pub name: &'static str,
    /// Looked up on the login shell's PATH.
    pub executable: &'static str,
    task_argument: TaskArgument,
    /// Drawn wherever this agent is at a prompt, in the theme's
    /// `ui.agent_marks` colour for its id.
    pub mark: AgentMark,
    /// Auto Rename's run: one prompt, then exit.
    pub one_shot: OneShot,
    /// How a saved agent tab resumes its last conversation; `None` brings it
    /// back as a plain shell.
    pub(crate) resume_arguments: Option<&'static [&'static str]>,
    /// How to resume one conversation by id, `CONVERSATION_PLACEHOLDER`
    /// standing for it; `None` where no hook reports one.
    pub(crate) conversation_resume_arguments: Option<&'static [&'static str]>,
    /// `@` for an agent whose prompt reads file mentions, `None` for a plain
    /// path. Set only where the prompt is known to resolve them.
    pub file_mention_prefix: Option<&'static str>,
    /// The `app` its OSC 7501 reports name it by, where it sends them.
    pub(crate) program_status_app: Option<&'static str>,
}

pub fn agent(id: &str) -> Option<&'static Agent> {
    AGENTS.iter().find(|agent| agent.id == id)
}

/// The agent a shell just started. Matched on the executable alone, so
/// `npx codex` is nobody: a wrapper is not the agent.
pub fn agent_running(command: &str) -> Option<&'static Agent> {
    let name = command.to_lowercase();
    AGENTS
        .iter()
        .find(|agent| agent.executable.to_lowercase() == name)
}

/// The agent an OSC 7501 report came from, by the `app` it names.
pub fn agent_reporting_status_as(app: &str) -> Option<&'static Agent> {
    AGENTS
        .iter()
        .find(|agent| agent.program_status_app == Some(app))
}

/// Every id a tab can start: the catalogue's, then the custom command.
pub fn startable_ids() -> impl Iterator<Item = &'static str> {
    AGENTS
        .iter()
        .map(|agent| agent.id)
        .chain(std::iter::once(CUSTOM_ID))
}

/// Whether a setting for the agent to start may hold `id`.
pub fn is_agent_choice(id: &str) -> bool {
    id == NONE_ID || startable_ids().any(|startable| startable == id)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn the_supported_agents_resume_their_last_conversation() {
        let resume = |id| agent(id).and_then(|it| it.resume_arguments);
        assert_eq!(resume("claude"), Some(&["--continue"][..]));
        assert_eq!(resume("codex"), Some(&["resume", "--last"][..]));
        assert_eq!(resume("gemini"), Some(&["--resume", "latest"][..]));
        assert_eq!(resume("antigravity"), Some(&["--continue"][..]));
        assert_eq!(resume("copilot"), Some(&["--continue"][..]));
        assert_eq!(resume("opencode"), Some(&["--continue"][..]));
        assert_eq!(resume("nonesuch"), None);
    }

    #[test]
    fn each_agent_is_handed_its_task_the_way_its_help_says_an_interactive_session_takes_one() {
        let task = |id| agent(id).map(|it| it.task_argument);
        assert_eq!(task("claude"), Some(TaskArgument::Operand));
        assert_eq!(task("codex"), Some(TaskArgument::Operand));
        assert_eq!(
            task("gemini"),
            Some(TaskArgument::Option("--prompt-interactive"))
        );
        assert_eq!(
            task("antigravity"),
            Some(TaskArgument::Option("--prompt-interactive"))
        );
        assert_eq!(task("copilot"), Some(TaskArgument::Option("--interactive")));
        assert_eq!(task("opencode"), Some(TaskArgument::Option("--prompt")));
    }

    #[test]
    fn ids_are_unique_and_reserved() {
        let ids: Vec<&str> = AGENTS.iter().map(|it| it.id).collect();
        assert_eq!(ids.iter().collect::<HashSet<_>>().len(), ids.len());
        assert!(!ids.contains(&NONE_ID) && !ids.contains(&CUSTOM_ID));
        assert!(RETIRED_IDS.iter().all(|retired| !ids.contains(retired)));
    }

    #[test]
    fn a_conversation_resumes_with_its_id_in_the_placeholders_place() {
        for agent in AGENTS.iter() {
            if let Some(arguments) = agent.conversation_resume_arguments {
                assert!(
                    arguments
                        .iter()
                        .any(|it| it.ends_with(CONVERSATION_PLACEHOLDER)),
                    "{}",
                    agent.id
                );
            }
        }
        assert_eq!(
            agent("copilot").unwrap().conversation_resume_arguments,
            Some(&["--resume={conversation}"][..])
        );
    }

    #[test]
    fn the_startable_ids_are_the_catalogue_then_the_custom_command() {
        let ids: Vec<&str> = startable_ids().collect();
        assert_eq!(
            ids,
            [
                "claude",
                "codex",
                "gemini",
                "antigravity",
                "copilot",
                "opencode",
                "custom"
            ]
        );
    }

    #[test]
    fn the_catalogue_says_which_agents_read_file_mentions() {
        assert_eq!(agent("claude").unwrap().file_mention_prefix, Some("@"));
        assert_eq!(agent("codex").unwrap().file_mention_prefix, None);
    }

    #[test]
    fn claude_and_codex_are_known_by_the_app_their_status_reports_name() {
        assert_eq!(
            agent_reporting_status_as("claude-code").map(|it| it.id),
            Some("claude")
        );
        assert_eq!(
            agent_reporting_status_as("codex").map(|it| it.id),
            Some("codex")
        );
        assert_eq!(agent_reporting_status_as("claude"), None);
    }

    #[test]
    fn a_started_command_names_an_agent_by_its_executable_alone() {
        assert_eq!(agent_running("Codex").map(|it| it.id), Some("codex"));
        assert_eq!(agent_running("agy").map(|it| it.id), Some("antigravity"));
        assert_eq!(agent_running("npx"), None);
    }
}
