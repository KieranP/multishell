//! A worker or shell a tool call started in the background, read from the
//! result Claude Code 2.1.292 hands its PostToolUse; see Docs/design/agents/background-work.md.

use serde_json::{Map, Value};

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
    pub(crate) fn from_tool_call(
        response: &Map<String, Value>,
        input: &Map<String, Value>,
    ) -> Option<LaunchedTask> {
        let text = |object: &Map<String, Value>, key: &str| {
            object.get(key).and_then(Value::as_str).map(str::to_owned)
        };
        let non_empty = |text: Option<String>| text.filter(|it| !it.is_empty());
        if let Some(shell_id) = text(response, "backgroundTaskId") {
            return Some(LaunchedTask {
                id: shell_id,
                is_shell: true,
                subagent_type: None,
                name: None,
                description: None,
            });
        }
        if text(response, "status").as_deref() != Some("async_launched") {
            return None;
        }
        let description = response
            .get("description")
            .or_else(|| input.get("description"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        Some(LaunchedTask {
            id: text(response, "agentId")?,
            is_shell: false,
            subagent_type: text(input, "subagent_type"),
            name: non_empty(text(input, "name")),
            description: non_empty(description),
        })
    }
}
