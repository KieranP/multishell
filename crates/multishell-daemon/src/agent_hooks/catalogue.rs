//! The agents whose hooks Multishell knows how to write. See
//! docs/design/agents/reports-and-hooks.md for why each event was chosen.

use multishell_core::integrations::agents::{
    ANTIGRAVITY_ID, CLAUDE_ID, CODEX_ID, COPILOT_ID, GEMINI_ID, OPENCODE_ID,
};

use super::event::{AgentHookEvent, BackgroundWorkSurvival};
use super::integration::{AgentHookIntegration, Format, PayloadSpelling, Relocation, Resumption};
use super::payload::{ANTIGRAVITY_CANCELLED_STOP, ANTIGRAVITY_FAILED_STOP, ANTIGRAVITY_STOP};
use crate::control::ReportedState::{Attention, Done, Error, Idle, Running};
use crate::control::WorkerPhase::{Ended, Started};

/// Codex clamps its exit events' hooks to three seconds and warns at every
/// start where one asks for more.
const CODEX_EXIT_TIMEOUT_SECONDS: u32 = 3;

/// The notification types of Claude's that announce rather than ask, a
/// plugin's `ui.notify` among them. A deny list; see agents/reports-and-hooks.md.
const CLAUDE_ANNOUNCEMENTS: [&str; 11] = [
    "idle_prompt",
    "agent_completed",
    "auth_success",
    "quota_auto_resume_fired",
    "computer_use_enter",
    "computer_use_exit",
    "elicitation_complete",
    "elicitation_response",
    "push_notification",
    "plugin_notification",
    "model_refusal_fallback",
];

/// Claude's own labels for work whose end is announced to the model, read
/// from its binary; the rest never end or end unannounced. See agents/background-work.md.
const CLAUDE_WAKING_TASK_TYPES: [&str; 5] =
    ["subagent", "shell", "workflow", "MCP task", "cloud session"];

/// In the wrapper every shell-tool command runs in and nothing else does, so
/// no MCP server matches. Not a documented contract; see agents/background-work.md.
const GEMINI_SHELL_MARKER: &str = "/gemini-shell-";

/// Claude Code: `$CLAUDE_CONFIG_DIR` or `~/.claude`, asked for a permission or MCP request and a
/// notification. Subagents go on a roster: `Stop` ends only the main loop.
pub(crate) static CLAUDE: AgentHookIntegration = AgentHookIntegration {
    resumption: Resumption::Always,
    waking_task_types: &CLAUDE_WAKING_TASK_TYPES,
    transcript_queues_notices: true,
    transcript_shows_pending_question: true,
    keeps_worker_metadata_beside_transcript: true,
    tool_results_name_background_tasks: true,
    relocation: Some(Relocation::Folder("CLAUDE_CONFIG_DIR")),
    ..AgentHookIntegration::new(
        CLAUDE_ID,
        ".claude/settings.json",
        &[
            AgentHookEvent::new("SessionStart", Idle).session_start(),
            AgentHookEvent::new("UserPromptSubmit", Running).prompt(),
            AgentHookEvent::new("PreToolUse", Running),
            AgentHookEvent::new("PostToolUse", Running),
            AgentHookEvent::new("PostToolUseFailure", Running),
            AgentHookEvent::new("PermissionRequest", Attention)
                .waiting_only_when_prompting()
                .silent(),
            AgentHookEvent::new("Elicitation", Attention).silent(),
            AgentHookEvent::new("ElicitationResult", Running),
            AgentHookEvent::new("Notification", Attention)
                .ignoring(&CLAUDE_ANNOUNCEMENTS)
                .announcing_raised_prompt(),
            AgentHookEvent::new("SubagentStart", Running).subagent(Started),
            AgentHookEvent::new("SubagentStop", Running).subagent(Ended),
            AgentHookEvent::new("Stop", Done),
            AgentHookEvent::new("StopFailure", Error),
            AgentHookEvent::new("Interrupt", Idle)
                .keeping_background_work(BackgroundWorkSurvival::Always),
            AgentHookEvent::new("SessionEnd", Idle)
                .keeping_background_work(BackgroundWorkSurvival::WhenReason("clear")),
        ],
        Format::UserSettingsFile {
            timeout_is_in_milliseconds: false,
        },
    )
};

/// Codex: `~/.codex/hooks.json`, the JSON half of a file whose `config.toml`
/// half is not ours to rewrite. It spells its subagent events as Claude does.
pub(crate) static CODEX: AgentHookIntegration = AgentHookIntegration {
    trust_command: Some("/hooks"),
    ..AgentHookIntegration::new(
        CODEX_ID,
        ".codex/hooks.json",
        &[
            AgentHookEvent::new("SessionStart", Idle).session_start(),
            AgentHookEvent::new("UserPromptSubmit", Running).prompt(),
            AgentHookEvent::new("PreToolUse", Running),
            AgentHookEvent::new("PostToolUse", Running),
            AgentHookEvent::new("PermissionRequest", Attention).waiting_only_when_prompting(),
            AgentHookEvent::new("SubagentStart", Running).subagent(Started),
            AgentHookEvent::new("SubagentStop", Running).subagent(Ended),
            AgentHookEvent::new("Stop", Done),
            AgentHookEvent::new("Interrupt", Idle).timeout(CODEX_EXIT_TIMEOUT_SECONDS),
            AgentHookEvent::new("SessionEnd", Idle).timeout(CODEX_EXIT_TIMEOUT_SECONDS),
        ],
        Format::UserSettingsFile {
            timeout_is_in_milliseconds: false,
        },
    )
};

/// Gemini CLI: `.gemini/settings.json` under `$GEMINI_CLI_HOME` or `~`, its
/// events named for what they come before and after, its timeout in milliseconds.
pub(crate) static GEMINI: AgentHookIntegration = AgentHookIntegration {
    background_shell_marker: Some(GEMINI_SHELL_MARKER),
    resumption: Resumption::WhenGeminiSettingsSay,
    relocation: Some(Relocation::Home("GEMINI_CLI_HOME")),
    ..AgentHookIntegration::new(
        GEMINI_ID,
        ".gemini/settings.json",
        &[
            AgentHookEvent::new("SessionStart", Idle).session_start(),
            AgentHookEvent::new("BeforeAgent", Running).prompt(),
            AgentHookEvent::new("BeforeTool", Running),
            AgentHookEvent::new("AfterTool", Running),
            AgentHookEvent::new("Notification", Attention),
            AgentHookEvent::new("AfterAgent", Done),
            AgentHookEvent::new("SessionEnd", Idle),
        ],
        Format::UserSettingsFile {
            timeout_is_in_milliseconds: true,
        },
    )
};

/// Antigravity CLI reads `~/.gemini/config/hooks.json`, sets of hooks by name.
/// Four of its six events, none asking for the user, Stop once per state.
pub(crate) static ANTIGRAVITY: AgentHookIntegration = AgentHookIntegration {
    payload_spelling: PayloadSpelling::Antigravity,
    ..AgentHookIntegration::new(
        ANTIGRAVITY_ID,
        ".gemini/config/hooks.json",
        &[
            AgentHookEvent::new("SessionStart", Idle).session_start(),
            AgentHookEvent::new("PreInvocation", Running).prompt(),
            AgentHookEvent::new("PreToolUse", Running).matching("*"),
            AgentHookEvent::new(ANTIGRAVITY_STOP, Done),
            AgentHookEvent::new(ANTIGRAVITY_STOP, Idle).reported_as(ANTIGRAVITY_CANCELLED_STOP),
            AgentHookEvent::new(ANTIGRAVITY_STOP, Error).reported_as(ANTIGRAVITY_FAILED_STOP),
        ],
        Format::NamedHookSet("multishell"),
    )
};

/// Copilot CLI reads every JSON file in `~/.copilot/hooks`. Ours uses its VS Code spelling,
/// whose SubagentStart names no id, so a worker goes on at its first event; see agents/subagents.md.
pub(crate) static COPILOT: AgentHookIntegration = AgentHookIntegration {
    resumption: Resumption::Always,
    subagents_are_conversations: true,
    ..AgentHookIntegration::new(
        COPILOT_ID,
        ".copilot/hooks/multishell.json",
        &[
            AgentHookEvent::new("SessionStart", Idle).session_start(),
            AgentHookEvent::new("UserPromptSubmit", Running).prompt(),
            AgentHookEvent::new("PreToolUse", Running),
            AgentHookEvent::new("PostToolUse", Running),
            AgentHookEvent::new("PostToolUseFailure", Running),
            AgentHookEvent::new("notification", Attention)
                .reported_as("Notification")
                .matching("permission_prompt|elicitation_dialog"),
            AgentHookEvent::new("SubagentStop", Running).subagent(Ended),
            AgentHookEvent::new("Stop", Done),
            AgentHookEvent::new("SessionEnd", Idle),
        ],
        Format::OwnHookFile,
    )
};

/// OpenCode has no hooks in its settings: what a session is doing shows only
/// to a plugin, so it is given one.
pub(crate) static OPENCODE: AgentHookIntegration = AgentHookIntegration::new(
    OPENCODE_ID,
    ".config/opencode/plugin/multishell.js",
    &[],
    Format::Plugin,
);

static INTEGRATIONS: [&AgentHookIntegration; 6] =
    [&CLAUDE, &CODEX, &GEMINI, &ANTIGRAVITY, &COPILOT, &OPENCODE];

/// The agent's hooks, `None` for an id no agent with hooks has.
pub fn integration(id: &str) -> Option<&'static AgentHookIntegration> {
    INTEGRATIONS
        .iter()
        .copied()
        .find(|integration| integration.id == id)
}

/// Every agent with hooks, in the order Settings lists them.
pub fn integrations() -> impl Iterator<Item = &'static AgentHookIntegration> {
    INTEGRATIONS.iter().copied()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use multishell_core::integrations::agents::agent;

    use super::*;

    fn environment(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn every_integration_is_an_agent_the_catalogue_knows() {
        for integration in integrations() {
            assert!(agent(integration.id).is_some(), "{}", integration.id);
            assert_eq!(
                super::integration(integration.id).map(|it| it.id),
                Some(integration.id)
            );
        }
        assert!(super::integration("nonesuch").is_none());
        assert_eq!(
            integrations().map(|it| it.id).collect::<Vec<_>>(),
            [
                "claude",
                "codex",
                "gemini",
                "antigravity",
                "copilot",
                "opencode"
            ]
        );
    }

    #[test]
    fn claudes_hooks_go_in_the_config_directory_its_variable_names() {
        let home = [("HOME", "/Users/me")];
        let configured = environment(&[
            ("HOME", "/Users/me"),
            ("CLAUDE_CONFIG_DIR", "/Users/me/claude-work"),
        ]);
        let default = PathBuf::from("/Users/me/.claude/settings.json");
        assert_eq!(
            CLAUDE.file(&configured),
            PathBuf::from("/Users/me/claude-work/settings.json")
        );
        assert_eq!(
            CLAUDE.file(&environment(&[home[0], ("CLAUDE_CONFIG_DIR", "")])),
            default
        );
        assert_eq!(CLAUDE.file(&environment(&home)), default);
        assert_eq!(
            CODEX.file(&configured),
            PathBuf::from("/Users/me/.codex/hooks.json")
        );
    }

    #[test]
    fn geminis_hooks_go_under_the_home_its_variable_names() {
        let configured = environment(&[
            ("HOME", "/Users/me"),
            ("GEMINI_CLI_HOME", "/Users/me/gemini-home"),
        ]);
        let default = PathBuf::from("/Users/me/.gemini/settings.json");
        assert_eq!(
            GEMINI.file(&configured),
            PathBuf::from("/Users/me/gemini-home/.gemini/settings.json")
        );
        assert_eq!(
            GEMINI.file(&environment(&[
                ("HOME", "/Users/me"),
                ("GEMINI_CLI_HOME", "")
            ])),
            default
        );
        assert_eq!(GEMINI.file(&environment(&[("HOME", "/Users/me")])), default);
    }
}
