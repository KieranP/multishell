//! What the hook tests share: the helper a file names and the oracle telling
//! whether ours is in it.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::hook_file::{self, Settings};
use super::integration::AgentHookIntegration;

pub(crate) const HELPER: &str = "$HOME/Library/Application Support/Multishell/bin/multishell";

/// The line the first builds wrote, which settings files may still hold.
pub(crate) fn retired_claude_hook_line() -> String {
    format!("[ -x \"{HELPER}\" ] && exec \"{HELPER}\" claude-hook; exit 0")
}

/// Each event holding one group with `command` as its only hook.
pub(crate) fn groups(events: &[&str], command: &str) -> Value {
    let hooks: Map<String, Value> = events
        .iter()
        .map(|event| {
            (
                (*event).to_owned(),
                json!([{"hooks": [{"type": "command", "command": command}]}]),
            )
        })
        .collect();
    Value::Object(hooks)
}

pub(crate) fn settings(value: Value) -> Settings {
    match value {
        Value::Object(settings) => settings,
        other => panic!("not an object: {other}"),
    }
}

/// An agent with no events has no hooks in any file; without the check every
/// settings object would hold an empty list's worth.
pub(crate) fn has_our_hook_under_every_event(
    integration: &AgentHookIntegration,
    settings: &Settings,
) -> bool {
    !integration.events.is_empty()
        && integration
            .events
            .iter()
            .all(|event| integration.holds_our_hook_under(event, settings))
}

pub(crate) fn has_our_hook_under_every_event_in(
    integration: &AgentHookIntegration,
    file: &Path,
) -> bool {
    if integration.is_ours_alone() {
        return integration.our_file_contents(file).is_some();
    }
    hook_file::read(file)
        .is_ok_and(|settings| has_our_hook_under_every_event(integration, &settings))
}
