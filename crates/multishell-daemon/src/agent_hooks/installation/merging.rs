//! Adding an agent's hooks to a settings object and taking them out again,
//! without touching the disk; see Docs/design/agents/reports-and-hooks.md.

use serde_json::{Map, Value};

use crate::agent_hooks::event::AgentHookEvent;
use crate::agent_hooks::hook_file::Settings;
use crate::agent_hooks::hook_line::is_our_hook;
use crate::agent_hooks::integration::AgentHookIntegration;

/// What a bare hook of ours carries; a matcher is the group's and stays.
const BARE_HOOK_KEYS: [&str; 4] = ["type", "command", "timeout", "timeoutSec"];
/// A named set's switch, which is not a hook.
const ENABLED_KEY: &str = "enabled";

type Group = Map<String, Value>;

impl AgentHookIntegration {
    /// Whether any hook of ours is in there at all, so a half-written file
    /// still counts.
    pub(crate) fn holds_any_of_our_hooks(&self, settings: &Settings) -> bool {
        self.written_events()
            .into_iter()
            .any(|event| self.holds_our_hook_under(event, settings))
    }

    pub(crate) fn holds_our_hook_under(&self, event: &AgentHookEvent, settings: &Settings) -> bool {
        let hooks = self.hooks_section(settings).unwrap_or_default();
        existing_groups(hooks.get(event.name))
            .is_some_and(|groups| groups.iter().any(holds_our_hook))
    }

    /// One entry of ours per event, everything already there left alone.
    /// `install` refuses a file it cannot read rather than skipping an event.
    pub(crate) fn adding(&self, settings: &Settings, helper: &str) -> Settings {
        let mut result = settings.clone();
        let Some(mut hooks) = self.hooks_section(settings) else {
            return result;
        };
        for event in self.written_events() {
            let Some(mut existing) = existing_groups(hooks.get(event.name)) else {
                continue;
            };
            if !existing.iter().any(holds_our_hook) {
                let Value::Object(ours) = self.our_group(event, helper) else {
                    unreachable!("a group or a handler is always an object")
                };
                existing.push(ours);
            }
            hooks.insert(event.name.to_owned(), groups_value(existing));
        }
        result.insert(self.section_key().to_owned(), Value::Object(hooks));
        result
    }

    /// Ours out first, so an install over an older build's is an update. A named
    /// set the user switched off stays off.
    pub(crate) fn replacing_ours(&self, settings: &Settings, helper: &str) -> Settings {
        let mut result = self.adding(&self.removing(settings), helper);
        if !self.is_named_hook_set() {
            return result;
        }
        let Some(mut section) = self.hooks_section(&result) else {
            return result;
        };
        let enabled = self
            .hooks_section(settings)
            .and_then(|it| it.get(ENABLED_KEY).cloned())
            .filter(|it| !it.is_null())
            .unwrap_or(Value::Bool(true));
        section.insert(ENABLED_KEY.to_owned(), enabled);
        result.insert(self.section_key().to_owned(), Value::Object(section));
        result
    }

    /// Removes our entries, leaving other hooks and dropping an event left
    /// empty. Remove takes back what Add put in and nothing else.
    pub(crate) fn removing(&self, settings: &Settings) -> Settings {
        let mut result = settings.clone();
        let Some(Value::Object(section)) = settings.get(self.section_key()) else {
            return result;
        };
        let mut hooks = section.clone();
        for (event, value) in section {
            let Some(groups) = existing_groups(Some(value)) else {
                continue;
            };
            if !groups.iter().any(holds_our_hook) {
                continue;
            }
            let kept: Vec<Group> = groups
                .into_iter()
                .filter_map(|group| {
                    if holds_our_hook(&group) {
                        without_our_hooks(group)
                    } else {
                        Some(group)
                    }
                })
                .collect();
            if kept.is_empty() {
                hooks.remove(event);
            } else {
                hooks.insert(event.clone(), groups_value(kept));
            }
        }
        if self.is_left_empty(&hooks) {
            result.remove(self.section_key());
        } else {
            result.insert(self.section_key().to_owned(), Value::Object(hooks));
        }
        result
    }

    /// The events this would have to write over to install. Empty is the
    /// answer for every file the agents themselves write.
    pub(crate) fn events_of_unexpected_shape(&self, settings: &Settings) -> Vec<&'static str> {
        let hooks = self.hooks_section(settings).unwrap_or_default();
        self.written_events()
            .into_iter()
            .filter(|event| existing_groups(hooks.get(event.name)).is_none())
            .map(|event| event.name)
            .collect()
    }

    /// The file's `hooks`, or our named set, `None` where it is not an object of
    /// events. Absent reads as empty, and so does `null`, that being the key spelled out.
    pub(crate) fn hooks_section(&self, settings: &Settings) -> Option<Map<String, Value>> {
        match settings.get(self.section_key()) {
            None | Some(Value::Null) => Some(Map::new()),
            Some(Value::Object(section)) => Some(section.clone()),
            Some(_) => None,
        }
    }

    /// A named set's `enabled` is its switch, not a hook, so a set left holding
    /// only that goes; under `hooks` the key would be the user's.
    fn is_left_empty(&self, section: &Map<String, Value>) -> bool {
        if !self.is_named_hook_set() {
            return section.is_empty();
        }
        section.keys().all(|key| key == ENABLED_KEY)
    }
}

/// What one event holds, `None` where the file has a shape this cannot
/// read. Absent reads as an empty list to add to; another shape does not.
fn existing_groups(value: Option<&Value>) -> Option<Vec<Group>> {
    let Some(value) = value else {
        return Some(Vec::new());
    };
    value
        .as_array()?
        .iter()
        .map(|group| group.as_object().cloned())
        .collect()
}

fn groups_value(groups: Vec<Group>) -> Value {
    Value::Array(groups.into_iter().map(Value::Object).collect())
}

/// The handlers of a group, where it holds a list of them.
fn handlers(group: &Group) -> Option<Vec<&Group>> {
    group
        .get("hooks")?
        .as_array()?
        .iter()
        .map(Value::as_object)
        .collect()
}

fn command(entry: &Group) -> Option<&str> {
    entry.get("command").and_then(Value::as_str)
}

/// One entry of the file, whichever of the two shapes it is in: a group
/// of hooks, or a hook on its own. A mixed group holds one too.
pub(crate) fn holds_our_hook(entry: &Group) -> bool {
    let mut commands: Vec<&str> = handlers(entry)
        .unwrap_or_default()
        .into_iter()
        .filter_map(command)
        .collect();
    commands.extend(command(entry));
    commands.into_iter().any(is_our_hook)
}

/// Ours out of one group, `None` where nothing of the user's is left; a mixed
/// group, ours never, keeps theirs. See Docs/design/agents/reports-and-hooks.md.
fn without_our_hooks(group: Group) -> Option<Group> {
    let mut trimmed = group.clone();
    if command(&group).is_some_and(is_our_hook) {
        for key in BARE_HOOK_KEYS {
            trimmed.remove(key);
        }
    }
    if let Some(entries) = handlers(&group) {
        let kept: Vec<Value> = entries
            .into_iter()
            .filter(|entry| !command(entry).is_some_and(is_our_hook))
            .map(|entry| Value::Object(entry.clone()))
            .collect();
        if kept.is_empty() {
            trimmed.remove("hooks");
        } else {
            trimmed.insert("hooks".to_owned(), Value::Array(kept));
        }
    }
    (trimmed.contains_key("hooks") || trimmed.contains_key("command")).then_some(trimmed)
}

#[cfg(test)]
mod tests;
