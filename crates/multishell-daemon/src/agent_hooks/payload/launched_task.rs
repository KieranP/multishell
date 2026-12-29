//! A worker or shell a tool call started in the background, read from the
//! result Claude Code 2.1.292 hands its PostToolUse; see docs/design/agents/background-work.md.

use serde_json::{Map, Value};

use crate::agent_hooks::json::text_field;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LaunchedTask {
    pub(crate) id: String,
    pub(crate) is_shell: bool,
    pub(crate) subagent_type: Option<String>,
    pub(crate) name: Option<String>,
    pub(crate) description: Option<String>,
}

impl LaunchedTask {
    /// `None` for a result that started nothing still running: a foreground
    /// worker's result comes once it has ended.
    pub(super) fn from_tool_call(
        response: &Map<String, Value>,
        input: &Map<String, Value>,
    ) -> Option<LaunchedTask> {
        let non_empty = |text: Option<&str>| text.filter(|it| !it.is_empty()).map(str::to_owned);
        if let Some(shell_id) = text_field(response, "backgroundTaskId") {
            return Some(LaunchedTask {
                id: shell_id.to_owned(),
                is_shell: true,
                subagent_type: None,
                name: None,
                description: None,
            });
        }
        if text_field(response, "status") != Some("async_launched") {
            return None;
        }
        let description = response
            .get("description")
            .or_else(|| input.get("description"))
            .and_then(Value::as_str);
        Some(LaunchedTask {
            id: text_field(response, "agentId")?.to_owned(),
            is_shell: false,
            subagent_type: text_field(input, "subagent_type").map(str::to_owned),
            name: non_empty(text_field(input, "name")),
            description: non_empty(description),
        })
    }
}
