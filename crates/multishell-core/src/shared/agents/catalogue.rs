//! Each agent's entry. The one-shot runs were read from each CLI's own
//! `--help` and model list on 2026-10-24; Docs/design/agents/auto-rename.md
//! says why each is spelled as it is.

use std::sync::LazyLock;

use super::one_shot::FlagWithValue;
use super::{
    ANTIGRAVITY_ID, Agent, AgentMark, AgentModel, CLAUDE_ID, CODEX_ID, CONVERSATION_PLACEHOLDER,
    COPILOT_ID, GEMINI_ID, OPENCODE_ID, OneShot, TaskArgument,
};

const CLAUDE_EFFORTS: &[&str] = &["low", "medium", "high", "xhigh", "max"];
const CODEX_EFFORTS: &[&str] = &["low", "medium", "high", "xhigh", "max"];
const COPILOT_EFFORTS: &[&str] = &["none", "minimal", "low", "medium", "high", "xhigh", "max"];
const ANTIGRAVITY_GEMINI_EFFORTS: &[&str] = &["low", "medium", "high"];
const ANTIGRAVITY_CLAUDE_EFFORTS: &[&str] = &["low", "medium", "high", "max"];

pub static AGENTS: LazyLock<[Agent; 6]> = LazyLock::new(|| {
    [
        Agent {
            id: CLAUDE_ID,
            name: "Claude Code",
            executable: "claude",
            task_argument: TaskArgument::Operand,
            mark: AgentMark::Claude,
            one_shot: claude_one_shot(),
            resume_arguments: Some(&["--continue"]),
            conversation_resume_arguments: Some(&["--resume", CONVERSATION_PLACEHOLDER]),
            file_mention_prefix: Some("@"),
            program_status_app: Some("claude-code"),
        },
        Agent {
            id: CODEX_ID,
            name: "Codex",
            executable: "codex",
            task_argument: TaskArgument::Operand,
            mark: AgentMark::Codex,
            one_shot: codex_one_shot(),
            resume_arguments: Some(&["resume", "--last"]),
            conversation_resume_arguments: Some(&["resume", CONVERSATION_PLACEHOLDER]),
            file_mention_prefix: None,
            program_status_app: Some("codex"),
        },
        Agent {
            id: GEMINI_ID,
            name: "Gemini CLI",
            executable: "gemini",
            task_argument: TaskArgument::Option("--prompt-interactive"),
            mark: AgentMark::Gemini,
            one_shot: gemini_one_shot(),
            resume_arguments: Some(&["--resume", "latest"]),
            conversation_resume_arguments: Some(&["--resume", CONVERSATION_PLACEHOLDER]),
            file_mention_prefix: None,
            program_status_app: None,
        },
        Agent {
            id: ANTIGRAVITY_ID,
            name: "Antigravity CLI",
            executable: "agy",
            task_argument: TaskArgument::Option("--prompt-interactive"),
            mark: AgentMark::Monogram("Ag".to_owned()),
            one_shot: antigravity_one_shot(),
            resume_arguments: Some(&["--continue"]),
            conversation_resume_arguments: None,
            file_mention_prefix: None,
            program_status_app: None,
        },
        Agent {
            id: COPILOT_ID,
            name: "Copilot CLI",
            executable: "copilot",
            task_argument: TaskArgument::Option("--interactive"),
            mark: AgentMark::Copilot,
            one_shot: copilot_one_shot(),
            resume_arguments: Some(&["--continue"]),
            conversation_resume_arguments: Some(&[COPILOT_RESUME_CONVERSATION]),
            file_mention_prefix: None,
            program_status_app: None,
        },
        Agent {
            id: OPENCODE_ID,
            name: "OpenCode",
            executable: "opencode",
            task_argument: TaskArgument::Option("--prompt"),
            mark: AgentMark::OpenCode,
            one_shot: opencode_one_shot(),
            resume_arguments: Some(&["--continue"]),
            conversation_resume_arguments: None,
            file_mention_prefix: None,
            program_status_app: None,
        },
    ]
});

const COPILOT_RESUME_CONVERSATION: &str = "--resume={conversation}";

fn models(ids: &[&'static str], efforts: &[&'static str]) -> Vec<AgentModel> {
    ids.iter()
        .map(|id| AgentModel {
            id,
            efforts: efforts.to_vec(),
        })
        .collect()
}

fn with_ultra(efforts: &[&'static str]) -> Vec<&'static str> {
    [efforts, &["ultra"]].concat()
}

/// Aliases follow each release. No MCP server, and user settings only: `-p`
/// skips the trust prompt a repository's hooks wait behind.
fn claude_one_shot() -> OneShot {
    OneShot {
        leading_arguments: &[
            "-p",
            "--no-session-persistence",
            "--strict-mcp-config",
            "--setting-sources",
            "user",
            "--tools",
            "",
        ],
        prompt_argument: TaskArgument::Operand,
        effort_flag: Some(FlagWithValue::plain("--effort")),
        environment: &[],
        models: models(&["fable", "opus", "sonnet", "haiku"], CLAUDE_EFFORTS),
    }
}

/// The models `codex debug models` lists as visible, with each one's
/// efforts. The sandbox holds only its shell, so MCP servers are emptied.
fn codex_one_shot() -> OneShot {
    let model = |id, efforts| AgentModel { id, efforts };
    OneShot {
        leading_arguments: &[
            "exec",
            "--sandbox",
            "read-only",
            "--ephemeral",
            "--color",
            "never",
            "-c",
            "mcp_servers={}",
        ],
        prompt_argument: TaskArgument::Operand,
        effort_flag: Some(FlagWithValue {
            name: "-c",
            value_prefix: "model_reasoning_effort=",
        }),
        environment: &[],
        models: vec![
            model("gpt-6.1-sol", with_ultra(CODEX_EFFORTS)),
            model("gpt-6-sol", with_ultra(CODEX_EFFORTS)),
            model("gpt-6-astra", with_ultra(CODEX_EFFORTS)),
            model("gpt-6-luna", CODEX_EFFORTS.to_vec()),
            model("gpt-5.6-sol", with_ultra(CODEX_EFFORTS)),
            model("gpt-5.6-terra", with_ultra(CODEX_EFFORTS)),
            model("gpt-5.6-luna", CODEX_EFFORTS.to_vec()),
            model("gpt-5.5", vec!["low", "medium", "high", "xhigh"]),
        ],
    }
}

/// Gemini's own aliases; its thinking budget is a setting, not a flag.
fn gemini_one_shot() -> OneShot {
    OneShot {
        leading_arguments: &["--approval-mode", "plan"],
        prompt_argument: TaskArgument::Option("--prompt"),
        effort_flag: None,
        environment: &[],
        models: models(&["pro", "flash", "flash-lite"], &[]),
    }
}

/// `agy --help` and the models its 1.4.8 binary names, each with the efforts
/// it lists. Plan mode makes no edit; it has no flag taking a tool away.
fn antigravity_one_shot() -> OneShot {
    OneShot {
        leading_arguments: &["--mode", "plan"],
        prompt_argument: TaskArgument::Option("--print"),
        effort_flag: Some(FlagWithValue::plain("--effort")),
        environment: &[],
        models: [
            models(
                &["gemini-4-argon", "gemini-3.8-flash", "gemini-3.7-flash"],
                ANTIGRAVITY_GEMINI_EFFORTS,
            ),
            models(
                &["claude-opus-5-5", "claude-sonnet-5-5"],
                ANTIGRAVITY_CLAUDE_EFFORTS,
            ),
        ]
        .concat(),
    }
}

/// Copilot 1.0.98's `help config` list. Its effort flag names one set for
/// every model, so each is offered them all.
fn copilot_one_shot() -> OneShot {
    OneShot {
        leading_arguments: &[
            "--silent",
            "--no-ask-user",
            "--disable-builtin-mcps",
            "--deny-tool=shell",
            "--deny-tool=write",
        ],
        prompt_argument: TaskArgument::Option("--prompt"),
        effort_flag: Some(FlagWithValue::plain("--reasoning-effort")),
        environment: &[],
        models: models(
            &[
                "claude-sonnet-5.5",
                "claude-sonnet-5",
                "claude-fable-5.1",
                "claude-fable-5",
                "claude-opus-5.5",
                "claude-opus-5",
                "claude-opus-4.8",
                "claude-opus-4.8-fast",
                "claude-sonnet-4.6",
                "claude-haiku-5.5",
                "claude-haiku-4.5",
                "gpt-6.1-sol",
                "gpt-6-sol",
                "gpt-6-luna",
                "gpt-6-astra",
                "gpt-5.6-sol",
                "gpt-5.6-terra",
                "gpt-5.6-luna",
                "gpt-5.5",
                "gpt-5.4",
                "gpt-5.4-mini",
                "gpt-5.3-codex",
                "gpt-5-mini",
                "mai-code-1.1-flash",
                "gemini-4-argon",
                "gemini-3.8-flash",
                "gemini-3.7-flash",
                "grok-4.7",
                "grok-4.6",
                "grok-4.5",
                "kimi-k3",
            ],
            COPILOT_EFFORTS,
        ),
    }
}

/// `--standalone`, or the background service runs it without this
/// environment; a repository's own config and plugins are not loaded.
fn opencode_one_shot() -> OneShot {
    OneShot {
        leading_arguments: &["run", "--standalone"],
        prompt_argument: TaskArgument::Operand,
        effort_flag: None,
        environment: &[
            ("OPENCODE_CONFIG_CONTENT", r#"{"permission":"deny"}"#),
            ("OPENCODE_DISABLE_PROJECT_CONFIG", "1"),
        ],
        models: models(
            &[
                "anthropic/claude-fable-5-1",
                "anthropic/claude-opus-5-5",
                "anthropic/claude-sonnet-5-5",
                "anthropic/claude-haiku-5-5",
                "openai/gpt-6.1-sol",
                "openai/gpt-6-astra",
                "openai/gpt-6-luna",
                "openai/gpt-5.6-luna",
                "google/gemini-4-argon",
                "google/gemini-3.8-flash",
                "google/gemini-3.5-flash-lite",
            ],
            &[],
        ),
    }
}
