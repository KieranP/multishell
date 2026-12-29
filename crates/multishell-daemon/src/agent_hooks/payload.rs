//! The JSON an agent writes to a hook command's stdin, reduced to the fields
//! read; see docs/design/agents/reports-and-hooks.md.

mod antigravity;
mod launched_task;

use multishell_core::shared::json::read_deep;
use serde_json::{Map, Value};

use crate::agent_hooks::json::lone_surrogates::with_lone_surrogate_escapes_replaced;
use crate::agent_hooks::json::{object_of, text_field};

pub(crate) use antigravity::{
    ANTIGRAVITY_CANCELLED_STOP, ANTIGRAVITY_FAILED_STOP, ANTIGRAVITY_STOP,
};
use launched_task::LaunchedTask;

/// What Claude's Stop lists as still in flight.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct BackgroundTask {
    pub(super) id: String,
    /// `subagent`, `shell`, `monitor` and so on, the agent's own label.
    pub(super) task_type: String,
    pub(super) subagent_type: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgentHookPayload {
    pub(super) event_name: String,
    pub(super) working_directory: Option<String>,
    pub(super) message: Option<String>,
    /// The approval mode the agent is in, where it says: `default`, `dontAsk`
    /// and the rest. Claude Code and Codex are the ones that say.
    pub(super) permission_mode: Option<String>,
    /// Which kind of notification this is, where the agent says. Claude Code
    /// and Copilot are the ones that do.
    pub(super) notification_type: Option<String>,
    /// The subagent the event fired inside, or the one a start or stop names.
    pub(super) subagent_id: Option<String>,
    pub(super) subagent_type: Option<String>,
    /// The agent's own id for the conversation. Copilot runs a subagent as a
    /// conversation of its own, whose id its SubagentStop names as `agent_id`.
    pub(super) conversation_id: Option<String>,
    pub(super) transcript_path: Option<String>,
    /// What Claude's Stop says is still in flight, `None` from an agent or a
    /// version that does not say; see docs/design/agents/background-work.md.
    pub(super) background_tasks: Option<Vec<BackgroundTask>>,
    /// What a tool call's result says it started in the background.
    pub(super) launched_task: Option<LaunchedTask>,
    /// The task a TaskStop result says it stopped, which Claude ends with all
    /// it launched; see docs/design/agents/background-work.md.
    pub(super) killed_task_id: Option<String>,
    /// Why Claude stopped: a session end's `clear` or `logout`, an interrupt's `stop`.
    pub(super) reason: Option<String>,
}

impl AgentHookPayload {
    /// `None` for anything but an object naming its event in `hook_event_name`.
    pub(crate) fn parse(data: &[u8]) -> Option<AgentHookPayload> {
        let object = json_object(data)?;
        let text = |key: &str| text_field(&object, key).map(str::to_owned);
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
    /// subagent's under its parent's id; see docs/design/agents/subagents.md.
    pub(super) fn is_filed_under_another_conversation(&self) -> bool {
        match (&self.conversation_id, &self.transcript_path) {
            (Some(conversation), Some(transcript)) if !conversation.is_empty() => {
                !transcript.contains(conversation.as_str())
            }
            _ => false,
        }
    }

    /// Whether the payload's mode stops for the user. An unknown one is taken
    /// to prompt: a needless blue dot costs less than a missing one.
    pub(super) fn prompts_for_permission(&self) -> bool {
        // Not Claude's `auto`: its classifier has already decided to ask by the
        // time the hook runs; see docs/design/agents/reports-and-hooks.md.
        !matches!(
            self.permission_mode.as_deref(),
            Some("dontAsk" | "bypassPermissions")
        )
    }

    #[cfg(test)]
    pub(super) fn named(event: &str) -> AgentHookPayload {
        AgentHookPayload {
            event_name: event.to_owned(),
            ..AgentHookPayload::default()
        }
    }
}

/// Node writes a lone surrogate escape where an agent cut text inside an
/// emoji, and a strict parser refuses the whole payload over one in a field never read.
fn json_object(data: &[u8]) -> Option<Map<String, Value>> {
    read_deep(data)
        .or_else(|_| read_deep(&with_lone_surrogate_escapes_replaced(data)))
        .ok()
        .and_then(object_of)
}

fn background_task(task: &Value) -> Option<BackgroundTask> {
    let task = task.as_object()?;
    Some(BackgroundTask {
        id: text_field(task, "id")?.to_owned(),
        task_type: text_field(task, "type")?.to_owned(),
        subagent_type: text_field(task, "agent_type").map(str::to_owned),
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
