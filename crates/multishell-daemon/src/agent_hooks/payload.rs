//! The JSON an agent writes to a hook command's stdin, reduced to the fields
//! read; see Docs/design/agents/reports-and-hooks.md.

mod antigravity;
mod launched_task;

use multishell_core::shared::json::lone_surrogates::with_lone_surrogate_escapes_replaced;
use serde::Deserialize as _;
use serde_json::{Map, Value};

pub(crate) use antigravity::{
    ANTIGRAVITY_CANCELLED_STOP, ANTIGRAVITY_FAILED_STOP, ANTIGRAVITY_STOP,
};
pub(crate) use launched_task::LaunchedTask;

/// What Claude's Stop lists as still in flight.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BackgroundTask {
    pub(crate) id: String,
    /// `subagent`, `shell`, `monitor` and so on, the agent's own label.
    pub(crate) task_type: String,
    pub(crate) subagent_type: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgentHookPayload {
    pub(crate) event_name: String,
    pub(crate) working_directory: Option<String>,
    pub(crate) message: Option<String>,
    /// The approval mode the agent is in, where it says: `default`, `dontAsk`
    /// and the rest. Claude Code and Codex are the ones that say.
    pub(crate) permission_mode: Option<String>,
    /// Which kind of notification this is, where the agent says. Claude Code
    /// and Copilot are the ones that do.
    pub(crate) notification_type: Option<String>,
    /// The subagent the event fired inside, or the one a start or stop names.
    pub(crate) subagent_id: Option<String>,
    pub(crate) subagent_type: Option<String>,
    /// The agent's own id for the conversation. Copilot runs a subagent as a
    /// conversation of its own, whose id its SubagentStop names as `agent_id`.
    pub(crate) conversation_id: Option<String>,
    pub(crate) transcript_path: Option<String>,
    /// What Claude's Stop says is still in flight, `None` from an agent or a
    /// version that does not say; see Docs/design/agents/background-work.md.
    pub(crate) background_tasks: Option<Vec<BackgroundTask>>,
    /// What a tool call's result says it started in the background.
    pub(crate) launched_task: Option<LaunchedTask>,
    /// The task a TaskStop result says it stopped, which Claude ends with all
    /// it launched; see Docs/design/agents/background-work.md.
    pub(crate) killed_task_id: Option<String>,
    /// Why Claude stopped: a session end's `clear` or `logout`, an interrupt's `stop`.
    pub(crate) reason: Option<String>,
}

impl AgentHookPayload {
    /// `None` for anything but an object naming its event in `hook_event_name`.
    pub(crate) fn parse(data: &[u8]) -> Option<AgentHookPayload> {
        let object = json_object(data)?;
        let text = |key: &str| object.get(key).and_then(Value::as_str).map(str::to_owned);
        let tool_response = object.get("tool_response").and_then(Value::as_object);
        let killed_task_id = (text("tool_name").as_deref() == Some("TaskStop"))
            .then(|| tool_response?.get("task_id")?.as_str().map(str::to_owned))
            .flatten();
        let no_input = Map::new();
        let tool_input = object
            .get("tool_input")
            .and_then(Value::as_object)
            .unwrap_or(&no_input);
        Some(AgentHookPayload {
            event_name: text("hook_event_name")?,
            working_directory: text("cwd"),
            message: text("message"),
            permission_mode: text("permission_mode"),
            notification_type: text("notification_type"),
            subagent_id: text("agent_id"),
            subagent_type: text("agent_type"),
            conversation_id: text("session_id"),
            transcript_path: text("transcript_path"),
            reason: text("reason"),
            background_tasks: object
                .get("background_tasks")
                .and_then(Value::as_array)
                .map(|tasks| tasks.iter().filter_map(background_task).collect()),
            launched_task: tool_response
                .and_then(|response| LaunchedTask::from_tool_call(response, tool_input)),
            killed_task_id,
        })
    }

    /// Whether the transcript is another conversation's: Copilot files a
    /// subagent's under its parent's id; see Docs/design/agents/subagents.md.
    pub(crate) fn is_filed_under_another_conversation(&self) -> bool {
        match (&self.conversation_id, &self.transcript_path) {
            (Some(conversation), Some(transcript)) if !conversation.is_empty() => {
                !transcript.contains(conversation.as_str())
            }
            _ => false,
        }
    }

    /// Whether the payload's mode stops for the user. An unknown one is taken
    /// to prompt: a needless blue dot costs less than a missing one.
    pub(crate) fn prompts_for_permission(&self) -> bool {
        // Not Claude's `auto`: its classifier has already decided to ask by the
        // time the hook runs; see Docs/design/agents/reports-and-hooks.md.
        !matches!(
            self.permission_mode.as_deref(),
            Some("dontAsk" | "bypassPermissions")
        )
    }

    #[cfg(test)]
    pub(crate) fn named(event: &str) -> AgentHookPayload {
        AgentHookPayload {
            event_name: event.to_owned(),
            ..AgentHookPayload::default()
        }
    }
}

/// Swift read a payload 400 levels deep, where serde_json alone stops at 128.
/// Past this, parsing, which recurses, could run out of a thread's stack.
const MOST_NESTING: usize = 512;

/// Node writes a lone surrogate escape where an agent cut text inside an
/// emoji, and a strict parser refuses the whole payload over one in a field never read.
fn json_object(data: &[u8]) -> Option<Map<String, Value>> {
    if nesting(data) > MOST_NESTING {
        return None;
    }
    let value = value_at_any_depth(data)
        .or_else(|_| value_at_any_depth(&with_lone_surrogate_escapes_replaced(data)))
        .ok()?;
    match value {
        Value::Object(object) => Some(object),
        _ => None,
    }
}

fn value_at_any_depth(data: &[u8]) -> serde_json::Result<Value> {
    let mut deserializer = serde_json::Deserializer::from_slice(data);
    deserializer.disable_recursion_limit();
    let value = Value::deserialize(&mut deserializer)?;
    deserializer.end()?;
    Ok(value)
}

/// How deep arrays and objects open, counted without recursing; brackets
/// inside strings do not count.
fn nesting(data: &[u8]) -> usize {
    let (mut depth, mut deepest) = (0_usize, 0_usize);
    let (mut is_in_string, mut is_escaped) = (false, false);
    for &byte in data {
        if is_in_string {
            match byte {
                _ if is_escaped => is_escaped = false,
                b'\\' => is_escaped = true,
                b'"' => is_in_string = false,
                _ => {}
            }
            continue;
        }
        match byte {
            b'"' => is_in_string = true,
            b'[' | b'{' => {
                depth += 1;
                deepest = deepest.max(depth);
            }
            b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    deepest
}

fn background_task(task: &Value) -> Option<BackgroundTask> {
    let task = task.as_object()?;
    Some(BackgroundTask {
        id: task.get("id")?.as_str()?.to_owned(),
        task_type: task.get("type")?.as_str()?.to_owned(),
        subagent_type: task
            .get("agent_type")
            .and_then(Value::as_str)
            .map(str::to_owned),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_hooks::catalogue::CLAUDE;
    use crate::control::ReportedState;

    #[test]
    fn the_stdin_payload_yields_event_directory_and_message() {
        let payload = AgentHookPayload::parse(
            br#"{ "session_id": "abc", "transcript_path": "/t", "cwd": "/w/repo",
                  "hook_event_name": "Notification", "message": "Claude needs your permission",
                  "notification_type": "permission_prompt" }"#,
        )
        .unwrap();
        assert_eq!(payload.event_name, "Notification");
        assert_eq!(payload.working_directory.as_deref(), Some("/w/repo"));
        assert_eq!(
            payload.message.as_deref(),
            Some("Claude needs your permission")
        );
        assert_eq!(
            payload.notification_type.as_deref(),
            Some("permission_prompt")
        );
        assert_eq!(
            CLAUDE.event_for(&payload).map(|event| event.state),
            Some(ReportedState::Attention)
        );
    }

    #[test]
    fn a_lone_surrogate_escape_in_a_field_not_read_still_leaves_the_event() {
        let payload = AgentHookPayload::parse(
            br#"{ "hook_event_name": "PostToolUse", "cwd": "/w",
                  "tool_response": { "stdout": "abc\ud83d", "stderr": "\ude00 x \\ud83d" } }"#,
        )
        .unwrap();
        assert_eq!(payload.event_name, "PostToolUse");
        assert_eq!(payload.working_directory.as_deref(), Some("/w"));
    }

    #[test]
    fn codex_and_copilot_write_the_same_fields() {
        let codex = AgentHookPayload::parse(
            br#"{ "cwd": "/w/repo", "hook_event_name": "PermissionRequest", "model": "gpt-5",
                  "permission_mode": "default", "session_id": "s", "transcript_path": null,
                  "tool_name": "shell", "turn_id": "t" }"#,
        )
        .unwrap();
        assert_eq!(codex.event_name, "PermissionRequest");
        assert_eq!(codex.working_directory.as_deref(), Some("/w/repo"));
        assert_eq!(codex.message, None);

        let copilot = AgentHookPayload::parse(
            br#"{ "sessionId": "s", "timestamp": 1, "cwd": "/w/repo",
                  "hook_event_name": "Notification", "message": "Permission needed",
                  "notification_type": "permission_prompt" }"#,
        )
        .unwrap();
        assert_eq!(copilot.event_name, "Notification");
        assert_eq!(copilot.working_directory.as_deref(), Some("/w/repo"));
        assert_eq!(copilot.message.as_deref(), Some("Permission needed"));
    }

    fn nested(depth: usize) -> Vec<u8> {
        let open = "[".repeat(depth);
        let close = "]".repeat(depth);
        format!(r#"{{ "hook_event_name": "Stop", "cwd": "/w", "tool_input": {open}{close} }}"#)
            .into_bytes()
    }

    #[test]
    fn a_payload_nested_four_hundred_deep_still_leaves_the_event() {
        let payload = AgentHookPayload::parse(&nested(400)).unwrap();
        assert_eq!(payload.event_name, "Stop");
    }

    #[test]
    fn a_payload_nested_past_any_stack_is_refused_without_a_crash() {
        assert_eq!(AgentHookPayload::parse(&nested(1_000_000)), None);
    }

    #[test]
    fn brackets_inside_a_string_do_not_count_as_nesting() {
        let brackets = "[{".repeat(600);
        let json = format!(r#"{{ "hook_event_name": "Stop", "message": "\"{brackets}" }}"#);
        let payload = AgentHookPayload::parse(json.as_bytes()).unwrap();
        assert_eq!(payload.event_name, "Stop");
    }

    #[test]
    fn a_payload_without_an_event_name_is_not_a_payload() {
        assert_eq!(AgentHookPayload::parse(br#"{"cwd":"/w"}"#), None);
        assert_eq!(AgentHookPayload::parse(b"nope"), None);
        assert_eq!(AgentHookPayload::parse(b""), None);
    }
}
