//! Antigravity's camelCase payload, read on 1.4.8; see
//! docs/design/agents/reports-and-hooks.md.

use serde_json::Value;

use super::{AgentHookPayload, json_object};

pub(crate) const ANTIGRAVITY_STOP: &str = "Stop";
/// The events a cancelled and a failed Stop are reported as.
pub(crate) const ANTIGRAVITY_CANCELLED_STOP: &str = "StopCancelled";
pub(crate) const ANTIGRAVITY_FAILED_STOP: &str = "StopFailed";

/// What a Stop is reported as, by why the turn ended. Any other reason,
/// `NO_TOOL_CALL` among them, is the turn's answer.
fn stop_name(termination_reason: &str) -> Option<&'static str> {
    match termination_reason {
        "USER_CANCELED" => Some(ANTIGRAVITY_CANCELLED_STOP),
        "ERROR" => Some(ANTIGRAVITY_FAILED_STOP),
        _ => None,
    }
}

impl AgentHookPayload {
    /// The hook line names the event and the first workspace is the
    /// directory, the hook running in the folder that holds its hooks file.
    pub(crate) fn parse_antigravity(data: &[u8], event_name: &str) -> Option<AgentHookPayload> {
        let object = json_object(data)?;
        let mut reported_name = event_name;
        if event_name == ANTIGRAVITY_STOP
            && let Some(name) = object
                .get("terminationReason")
                .and_then(Value::as_str)
                .and_then(stop_name)
        {
            reported_name = name;
        }
        let message = (reported_name == ANTIGRAVITY_FAILED_STOP)
            .then(|| object.get("error").and_then(Value::as_str))
            .flatten()
            .filter(|error| !error.is_empty())
            .map(str::to_owned);
        let working_directory = object
            .get("workspacePaths")
            .and_then(Value::as_array)
            .filter(|paths| paths.iter().all(Value::is_string))
            .and_then(|paths| paths.first())
            .and_then(Value::as_str)
            .map(str::to_owned);
        Some(AgentHookPayload {
            event_name: reported_name.to_owned(),
            working_directory,
            message,
            ..AgentHookPayload::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::agent_hooks::catalogue::{ANTIGRAVITY, CLAUDE};
    use crate::control::{ReportedState, SessionStateReport};

    use super::*;

    fn stop(reason: &str) -> Vec<u8> {
        format!(
            r#"{{"artifactDirectoryPath":"/Users/me/.gemini/antigravity-cli/brain/652e","conversationId":"652e",
             "error":"","executionNum":0,"fullyIdle":true,"lastUserInput":"run it",
             "modelName":"gemini-3.8-flash-high","terminationReason":"{reason}",
             "transcriptPath":"/Users/me/.gemini/antigravity-cli/brain/652e/.system_generated/logs/transcript_full.jsonl",
             "workspacePaths":["/w/repo","/w/other"]}}"#
        )
        .into_bytes()
    }

    fn payload(data: &[u8], event: &str) -> AgentHookPayload {
        ANTIGRAVITY.payload(data, Some(event)).unwrap()
    }

    fn report(payload: &AgentHookPayload) -> Option<SessionStateReport> {
        ANTIGRAVITY.report(payload, &Default::default())
    }

    #[test]
    fn the_event_comes_from_the_hook_line_and_the_directory_from_the_first_workspace() {
        let payload = payload(&stop("NO_TOOL_CALL"), "Stop");
        assert_eq!(payload.event_name, "Stop");
        assert_eq!(payload.working_directory.as_deref(), Some("/w/repo"));
    }

    #[test]
    fn a_stop_is_done_one_the_user_cancelled_is_idle_and_one_that_failed_is_an_error() {
        let state = |reason: &str| report(&payload(&stop(reason), "Stop")).map(|it| it.state);
        assert_eq!(state("NO_TOOL_CALL"), Some(ReportedState::Done));
        assert_eq!(state("USER_CANCELED"), Some(ReportedState::Idle));
        assert_eq!(state("ERROR"), Some(ReportedState::Error));
    }

    #[test]
    fn each_model_call_starts_a_turn_and_each_tool_call_says_working() {
        let started = payload(
            br#"{"conversationId":"c","invocationNum":1,"workspacePaths":["/w"]}"#,
            "PreInvocation",
        );
        let called = payload(
            br#"{"conversationId":"c","stepIdx":2,"toolCall":{"name":"run_command","args":{}},"workspacePaths":["/w"]}"#,
            "PreToolUse",
        );
        let turn = report(&started).unwrap();
        let call = report(&called).unwrap();
        assert_eq!(turn.state, ReportedState::Running);
        assert!(turn.starts_turn);
        assert_eq!(call.state, ReportedState::Running);
        assert!(!call.starts_turn);
    }

    #[test]
    fn a_tools_end_is_not_asked_for() {
        let payload = payload(br#"{"workspacePaths":["/w"]}"#, "PostToolUse");
        assert!(!ANTIGRAVITY.asks_for(&payload));
    }

    #[test]
    fn a_line_naming_no_event_or_a_payload_that_is_not_an_object_is_not_a_payload() {
        let data = stop("NO_TOOL_CALL");
        assert_eq!(ANTIGRAVITY.payload(&data, None), None);
        assert_eq!(ANTIGRAVITY.payload(b"nope", Some("Stop")), None);
        assert_eq!(CLAUDE.payload(&data, Some("Stop")), None);
    }

    #[test]
    fn a_failed_stop_says_what_failed() {
        let failed = payload(
            br#"{"terminationReason":"ERROR","error":"quota exceeded","workspacePaths":["/w"]}"#,
            "Stop",
        );
        assert_eq!(
            report(&failed).unwrap().message.as_deref(),
            Some("quota exceeded")
        );
        let quiet = payload(&stop("ERROR"), "Stop");
        assert_eq!(report(&quiet).unwrap().message, None);
    }

    #[test]
    fn a_stop_whose_text_was_cut_inside_an_emoji_is_still_reported() {
        let cut = payload(
            br#"{"terminationReason":"NO_TOOL_CALL","lastUserInput":"ship it \ud83d","workspacePaths":["/w"]}"#,
            "Stop",
        );
        assert_eq!(report(&cut).unwrap().state, ReportedState::Done);
    }

    #[test]
    fn only_a_failed_stops_error_is_its_message() {
        let canceled = payload(
            br#"{"terminationReason":"USER_CANCELED","error":"canceled by user","workspacePaths":["/w"]}"#,
            "Stop",
        );
        assert_eq!(report(&canceled).unwrap().message, None);
    }
}
