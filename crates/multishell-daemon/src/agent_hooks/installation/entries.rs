//! The hooks as each agent's file spells them.

use multishell_core::shared::hooks::opencode_plugin;
use serde_json::{Map, Value, json};

use crate::agent_hooks::event::AgentHookEvent;
use crate::agent_hooks::hook_file::{self, Settings};
use crate::agent_hooks::hook_line;
use crate::agent_hooks::integration::{AgentHookIntegration, Format};

/// The longest a hook may run before the agent gives up on it.
const TIMEOUT_SECONDS: u32 = 5;
const MILLISECONDS_PER_SECOND: u32 = 1000;

impl AgentHookIntegration {
    /// The hooks as the file spells them: the whole file for one of ours, the
    /// object to merge for a file of the user's.
    pub(crate) fn hooks_object(&self, helper: &str) -> Settings {
        let mut object = Settings::new();
        match self.format {
            Format::UserSettingsFile { .. } => {
                object.insert("hooks".to_owned(), Value::Object(self.our_groups(helper)));
            }
            Format::OwnHookFile => {
                let hooks: Map<String, Value> = self
                    .written_events()
                    .into_iter()
                    .map(|event| (event.name.to_owned(), json!([self.handler(event, helper)])))
                    .collect();
                object.insert("version".to_owned(), json!(1));
                object.insert("hooks".to_owned(), Value::Object(hooks));
            }
            Format::Plugin => {}
            Format::NamedHookSet(name) => {
                let mut set = self.our_groups(helper);
                set.insert("enabled".to_owned(), Value::Bool(true));
                object.insert(name.to_owned(), Value::Object(set));
            }
        }
        object
    }

    /// Each event's one group of ours, as a file the user keeps spells it.
    fn our_groups(&self, helper: &str) -> Map<String, Value> {
        self.written_events()
            .into_iter()
            .map(|event| {
                (
                    event.name.to_owned(),
                    json!([self.our_group(event, helper)]),
                )
            })
            .collect()
    }

    /// What the settings window shows and the clipboard gets, and what a file
    /// of ours alone holds.
    pub fn snippet(&self, helper: &str) -> String {
        match self.format {
            Format::Plugin => opencode_plugin::source(helper),
            _ => hook_file::render(&self.hooks_object(helper)),
        }
    }

    /// A matcher goes on the group, where the file has groups, and on the
    /// hook itself where it does not. Antigravity groups only its tool events.
    pub(crate) fn our_group(&self, event: &AgentHookEvent, helper: &str) -> Value {
        if self.is_named_hook_set() && event.matcher.is_none() {
            return self.handler(event, helper);
        }
        let mut group = Map::new();
        group.insert("hooks".to_owned(), json!([self.handler(event, helper)]));
        if let Some(matcher) = event.matcher {
            group.insert("matcher".to_owned(), json!(matcher));
        }
        Value::Object(group)
    }

    fn handler(&self, event: &AgentHookEvent, helper: &str) -> Value {
        let named_event = self
            .payload_spelling
            .hook_line_names_event()
            .then_some(event.name);
        let mut handler = Map::new();
        handler.insert("type".to_owned(), json!("command"));
        handler.insert(
            "command".to_owned(),
            json!(hook_line::command(self.id, helper, named_event)),
        );
        let timeout = event.timeout_seconds.unwrap_or(TIMEOUT_SECONDS);
        match self.format {
            Format::UserSettingsFile {
                timeout_is_in_milliseconds,
            } => {
                let spelled = if timeout_is_in_milliseconds {
                    timeout * MILLISECONDS_PER_SECOND
                } else {
                    timeout
                };
                handler.insert("timeout".to_owned(), json!(spelled));
            }
            Format::OwnHookFile => {
                handler.insert("timeoutSec".to_owned(), json!(timeout));
                if let Some(matcher) = event.matcher {
                    handler.insert("matcher".to_owned(), json!(matcher));
                }
            }
            Format::NamedHookSet(_) => {
                handler.insert("timeout".to_owned(), json!(timeout));
            }
            Format::Plugin => {}
        }
        Value::Object(handler)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::agent_hooks::catalogue::{ANTIGRAVITY, CLAUDE, CODEX, GEMINI};
    use crate::agent_hooks::fixtures::{HELPER, has_our_hook_under_every_event};

    fn timeouts(snippet: &str) -> BTreeSet<u64> {
        fn collect(value: &Value, into: &mut BTreeSet<u64>) {
            match value {
                Value::Object(object) => {
                    for (key, inner) in object {
                        match (key.as_str(), inner.as_u64()) {
                            ("timeout", Some(timeout)) => {
                                into.insert(timeout);
                            }
                            _ => collect(inner, into),
                        }
                    }
                }
                Value::Array(list) => list.iter().for_each(|it| collect(it, into)),
                _ => {}
            }
        }
        let mut found = BTreeSet::new();
        collect(&serde_json::from_str(snippet).unwrap(), &mut found);
        found
    }

    #[test]
    fn every_hooked_event_gets_an_entry_and_the_snippet_is_valid_json() {
        let object = CLAUDE.hooks_object(HELPER);
        let hooks = object["hooks"].as_object().unwrap();
        let events: BTreeSet<&str> = CLAUDE.events.iter().map(|it| it.name).collect();
        assert_eq!(
            hooks.keys().map(String::as_str).collect::<BTreeSet<_>>(),
            events
        );
        assert!(has_our_hook_under_every_event(&CLAUDE, &object));
        let snippet = CLAUDE.snippet(HELPER);
        let parsed: Value = serde_json::from_str(&snippet).unwrap();
        assert!(has_our_hook_under_every_event(
            &CLAUDE,
            parsed.as_object().unwrap()
        ));
        assert_eq!(timeouts(&snippet), BTreeSet::from([5]));
    }

    #[test]
    fn codexs_interrupt_and_session_end_get_three_seconds_and_the_rest_five() {
        let object = CODEX.hooks_object(HELPER);
        let hooks = object["hooks"].as_object().unwrap();
        for (event, groups) in hooks {
            let timeout = groups[0]["hooks"][0]["timeout"].as_u64();
            let wanted = if ["Interrupt", "SessionEnd"].contains(&event.as_str()) {
                3
            } else {
                5
            };
            assert_eq!(timeout, Some(wanted), "{event}");
        }
    }

    #[test]
    fn gemini_counts_the_timeout_in_milliseconds() {
        assert_eq!(timeouts(&GEMINI.snippet(HELPER)), BTreeSet::from([5000]));
        assert_eq!(timeouts(&CLAUDE.snippet(HELPER)), BTreeSet::from([5]));
        assert_eq!(timeouts(&CODEX.snippet(HELPER)), BTreeSet::from([3, 5]));
    }

    #[test]
    fn antigravitys_tool_events_are_groups_and_the_rest_are_bare_hooks_naming_their_event() {
        let object = ANTIGRAVITY.hooks_object(HELPER);
        let set = object["multishell"].as_object().unwrap();
        assert_eq!(
            set.keys().map(String::as_str).collect::<BTreeSet<_>>(),
            BTreeSet::from([
                "enabled",
                "SessionStart",
                "PreInvocation",
                "PreToolUse",
                "Stop"
            ])
        );
        let tool = &set["PreToolUse"][0];
        assert_eq!(tool["matcher"], "*");
        assert!(
            tool["hooks"][0]["command"]
                .as_str()
                .unwrap()
                .contains("--event PreToolUse")
        );
        let stop = set["Stop"].as_array().unwrap();
        assert_eq!(stop.len(), 1);
        assert_eq!(stop[0]["timeout"], 5);
        for event in ["SessionStart", "PreInvocation", "Stop"] {
            let hooks = set[event].as_array().unwrap();
            assert_eq!(hooks.len(), 1, "{event}");
            assert!(hooks[0].get("hooks").is_none() && hooks[0].get("matcher").is_none());
            assert!(
                hooks[0]["command"]
                    .as_str()
                    .unwrap()
                    .contains(&format!("--event {event}")),
                "{event}"
            );
        }
    }
}
