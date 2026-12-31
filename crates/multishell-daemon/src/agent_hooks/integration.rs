//! How one agent is asked to say what it is doing, and where that is written;
//! see docs/design/agents/reports-and-hooks.md.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::event::AgentHookEvent;
use super::payload::AgentHookPayload;
use crate::control::ReportedState;

/// How a file spells the hooks, and whether it is the user's or ours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Format {
    /// `hooks` in a file the user keeps their own settings in, ours merged in
    /// and back out. Gemini counts the timeout in milliseconds.
    UserSettingsFile { timeout_is_in_milliseconds: bool },
    /// Copilot reads every JSON file in its hooks directory, so ours is a file
    /// of its own: written whole, deleted to remove it.
    OwnHookFile,
    /// A JavaScript plugin, OpenCode having no hooks in its settings at all.
    Plugin,
    /// Antigravity keeps named sets of hooks in a file of the user's; ours is
    /// the set of this name, its events directly under it.
    NamedHookSet(&'static str),
}

impl Format {
    /// Whether the file holds nothing but what Multishell wrote.
    fn is_ours_alone(self) -> bool {
        matches!(self, Format::OwnHookFile | Format::Plugin)
    }
}

/// How the payload on stdin is spelled. Antigravity's names no event, so its
/// hook line does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PayloadSpelling {
    HookEventName,
    Antigravity,
}

impl PayloadSpelling {
    pub(super) fn hook_line_names_event(self) -> bool {
        match self {
            PayloadSpelling::HookEventName => false,
            PayloadSpelling::Antigravity => true,
        }
    }
}

/// The variable an agent reads its file's place from, and what it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Relocation {
    /// Claude's `CLAUDE_CONFIG_DIR`: the folder holding the file.
    Folder(&'static str),
    /// Gemini's `GEMINI_CLI_HOME`: a home the file sits under as it does under `~`.
    Home(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Resumption {
    Never,
    Always,
    /// Only where the user's settings turn it on, read at each Done.
    WhenGeminiSettingsSay,
}

#[derive(Debug)]
pub struct AgentHookIntegration {
    /// The agent's catalogue id, which the hook line carries so a report says
    /// who is at the pane's prompt.
    pub id: &'static str,
    /// Where the hooks go under the home when the environment moves nothing.
    pub(crate) file_under_home: &'static str,
    pub(super) relocation: Option<Relocation>,
    pub(super) events: &'static [AgentHookEvent],
    pub(super) format: Format,
    pub(super) payload_spelling: PayloadSpelling,
    /// What the command line of a shell the agent runs a tool in holds, so its
    /// Stop can name those still running; see docs/design/agents/background-work.md.
    pub(crate) background_shell_marker: Option<&'static str>,
    /// Whether the agent takes another turn when the work it left out at its
    /// Stop ends, which then pays the Done; see docs/design/agents/background-work.md.
    pub(super) resumption: Resumption,
    /// Whether a subagent is a conversation of its own, firing its own prompt
    /// and Stop, which only its conversation id tells apart; see agents/subagents.md.
    pub(super) subagents_are_conversations: bool,
    /// The kinds of listed work whose end reaches the model and wakes it. One
    /// counted that never wakes it holds the pane Working for good; see agents/background-work.md.
    pub(crate) waking_task_types: &'static [&'static str],
    /// Whether the agent's transcript shows a finished task's notice still
    /// queued at a Stop, which starts a turn straight after; see agents/background-work.md.
    pub(super) transcript_queues_notices: bool,
    /// Whether the agent's questions reach a hook as permission prompts, which
    /// only its transcript tells apart; see agents/reports-and-hooks.md.
    pub(super) transcript_shows_pending_question: bool,
    /// Whether the agent keeps a file per worker beside its transcript naming
    /// the worker's parent; see agents/background-work.md.
    pub(super) keeps_worker_metadata_beside_transcript: bool,
    /// Whether a tool call's result names the background task it launched or
    /// stopped; see agents/background-work.md.
    pub(super) tool_results_name_background_tasks: bool,
    /// What the user types in the agent before it runs a hook of ours, for
    /// one that runs none it has not been told to trust.
    pub trust_command: Option<&'static str>,
}

impl AgentHookIntegration {
    pub(super) const fn new(
        id: &'static str,
        file_under_home: &'static str,
        events: &'static [AgentHookEvent],
        format: Format,
    ) -> AgentHookIntegration {
        AgentHookIntegration {
            id,
            file_under_home,
            relocation: None,
            events,
            format,
            payload_spelling: PayloadSpelling::HookEventName,
            background_shell_marker: None,
            resumption: Resumption::Never,
            subagents_are_conversations: false,
            waking_task_types: &[],
            transcript_queues_notices: false,
            transcript_shows_pending_question: false,
            keeps_worker_metadata_beside_transcript: false,
            tool_results_name_background_tasks: false,
            trust_command: None,
        }
    }

    /// The file the agent reads in the user's environment: the app passes its
    /// login shell's, the helper its own. `HOME` first, as the agents read it.
    pub fn file(&self, environment: &HashMap<String, String>) -> PathBuf {
        let home = home_directory(environment);
        let moved = self.relocation.and_then(|relocation| {
            let (Relocation::Folder(variable) | Relocation::Home(variable)) = relocation;
            let directory = non_empty_variable(environment, variable)?;
            Some((relocation, PathBuf::from(directory)))
        });
        match moved {
            None => home.join(self.file_under_home),
            Some((Relocation::Folder(_), folder)) => folder.join(
                Path::new(self.file_under_home)
                    .file_name()
                    .unwrap_or_default(),
            ),
            Some((Relocation::Home(_), moved_home)) => moved_home.join(self.file_under_home),
        }
    }

    /// Whether the file holds nothing but what Multishell wrote.
    pub fn is_ours_alone(&self) -> bool {
        self.format.is_ours_alone()
    }

    pub fn is_plugin(&self) -> bool {
        self.format == Format::Plugin
    }

    /// Whether its hooks or plugin can say it waits for the user, which
    /// Antigravity's cannot.
    pub fn reports_waiting(&self) -> bool {
        self.is_plugin()
            || self
                .events
                .iter()
                .any(|event| event.state == ReportedState::Attention)
    }

    pub(super) fn is_named_hook_set(&self) -> bool {
        matches!(self.format, Format::NamedHookSet(_))
    }

    /// The key the events sit under: `hooks`, or Antigravity's named set.
    pub(super) fn section_key(&self) -> &'static str {
        match self.format {
            Format::NamedHookSet(name) => name,
            _ => "hooks",
        }
    }

    /// One event per name, the first listed: Antigravity's Stop stands for
    /// three states and is written once.
    pub(super) fn written_events(&self) -> Vec<&AgentHookEvent> {
        let mut written: Vec<&AgentHookEvent> = Vec::new();
        for event in self.events {
            if !written.iter().any(|it| it.name == event.name) {
                written.push(event);
            }
        }
        written
    }

    /// The payload on stdin in this agent's spelling; `event_name` is what the
    /// hook line names, for an agent whose payload does not.
    pub fn payload(&self, data: &[u8], event_name: Option<&str>) -> Option<AgentHookPayload> {
        match self.payload_spelling {
            PayloadSpelling::HookEventName => AgentHookPayload::parse(data),
            PayloadSpelling::Antigravity => AgentHookPayload::parse_antigravity(data, event_name?),
        }
    }

    /// Whether a payload is one of the asked-for events, which the helper asks
    /// before it walks its ancestry for a pid.
    pub fn asks_for(&self, payload: &AgentHookPayload) -> bool {
        self.event_for(payload).is_some()
    }

    /// Which asked-for event a payload is, or nothing where it says nothing
    /// about the agent's state. The hook exits quietly on nothing.
    pub(super) fn event_for(&self, payload: &AgentHookPayload) -> Option<&AgentHookEvent> {
        let event = self
            .events
            .iter()
            .find(|event| event.reported_name == payload.event_name)?;
        if event.means_waiting_only_when_prompting && !payload.prompts_for_permission() {
            return None;
        }
        if let Some(kind) = &payload.notification_type
            && event.ignored_notification_types.contains(&kind.as_str())
        {
            return None;
        }
        // Claude 2.1.323 names the worker on its post-compaction SessionStart;
        // read as the pane's own, it cleared the pane and its roster mid-turn.
        if event.starts_session && payload.subagent_id.is_some() {
            return None;
        }
        // A subagent's own Stop, which its SubagentStop follows: read as the
        // agent's, it put the pane at Done in the middle of the turn.
        if self.subagents_are_conversations
            && event.state.is_finished()
            && payload.is_filed_under_another_conversation()
        {
            return None;
        }
        Some(event)
    }
}

pub(super) fn non_empty_variable<'a>(
    environment: &'a HashMap<String, String>,
    name: &str,
) -> Option<&'a str> {
    environment
        .get(name)
        .map(String::as_str)
        .filter(|it| !it.is_empty())
}

/// `HOME` as the environment gives it, else the account's.
pub(super) fn home_directory(environment: &HashMap<String, String>) -> PathBuf {
    non_empty_variable(environment, "HOME")
        .map(PathBuf::from)
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("/"))
}
