use std::collections::{BTreeMap, HashSet};

use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

use super::command::ShortcutCommand;
use super::key_combination::KeyCombination;
use crate::trimming::trimmed_of_all_whitespace_or_none;

/// What the user chose for a command in place of its default: other keys,
/// or none, its menu item staying.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShortcutOverride {
    Keys(KeyCombination),
    NoKeys,
}

/// The commands whose keys the user changed, and what to. Only changes are
/// kept, so a default a later build changes reaches every command left alone.
/// Saved as an object of command to keys, `"split-right": "cmd+backslash"`,
/// blank for none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShortcutOverrides {
    entries: BTreeMap<ShortcutCommand, ShortcutOverride>,
}

impl ShortcutOverrides {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn get(&self, command: ShortcutCommand) -> Option<ShortcutOverride> {
        self.entries.get(&command).copied()
    }

    /// The keys in force. A default another command's override now holds, as
    /// a later build's new default can be, leaves this command none.
    pub fn keys(&self, command: ShortcutCommand) -> Option<KeyCombination> {
        let default = command.default_combination();
        if command.is_fixed() {
            return Some(default);
        }
        match self.entries.get(&command) {
            Some(ShortcutOverride::Keys(keys)) => Some(*keys),
            Some(ShortcutOverride::NoKeys) => None,
            None => {
                let is_taken = self
                    .entries
                    .values()
                    .any(|it| *it == ShortcutOverride::Keys(default));
                (!is_taken).then_some(default)
            }
        }
    }

    /// The command whose keys these are now, if any.
    pub fn command_holding(&self, keys: KeyCombination) -> Option<ShortcutCommand> {
        ShortcutCommand::ALL
            .into_iter()
            .find(|it| self.keys(*it) == Some(keys))
    }

    /// `None`, or the default itself, puts the command back on its default.
    /// A fixed command keeps its keys.
    pub fn set(&mut self, chosen: Option<ShortcutOverride>, command: ShortcutCommand) {
        let is_default = chosen == Some(ShortcutOverride::Keys(command.default_combination()));
        match chosen {
            Some(chosen) if !command.is_fixed() && !is_default => {
                self.entries.insert(command, chosen);
            }
            _ => {
                self.entries.remove(&command);
            }
        }
    }
}

impl Serialize for ShortcutOverrides {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.entries.len()))?;
        for (command, chosen) in &self.entries {
            let text = match chosen {
                ShortcutOverride::Keys(keys) => keys.spelled(),
                ShortcutOverride::NoKeys => String::new(),
            };
            map.serialize_entry(command.word(), &text)?;
        }
        map.end()
    }
}

/// Read entry by entry in command order: an unknown command, unreadable or
/// refused keys, or a claim on keys an earlier entry or a fixed command
/// holds costs that entry alone. Not an object at all fails, for the
/// workspace's tolerant read to take as none.
impl<'de> Deserialize<'de> for ShortcutOverrides {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let object = Map::<String, Value>::deserialize(deserializer)?;
        let mut overrides = ShortcutOverrides::default();
        let mut held: HashSet<KeyCombination> = ShortcutCommand::ALL
            .into_iter()
            .filter(|it| it.is_fixed())
            .map(ShortcutCommand::default_combination)
            .collect();
        for command in ShortcutCommand::changeable() {
            let Some(text) = object.get(command.word()).and_then(Value::as_str) else {
                continue;
            };
            let Some(spelled) = trimmed_of_all_whitespace_or_none(text) else {
                overrides.set(Some(ShortcutOverride::NoKeys), command);
                continue;
            };
            let Some(keys) = KeyCombination::from_spelling(spelled) else {
                continue;
            };
            if keys.refusal().is_none() && held.insert(keys) {
                overrides.set(Some(ShortcutOverride::Keys(keys)), command);
            }
        }
        Ok(overrides)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::key_combination::{ShortcutKey, ShortcutModifiers};
    use super::*;

    fn command_and(character: char) -> KeyCombination {
        KeyCombination::new(
            ShortcutKey::Character(character),
            ShortcutModifiers::COMMAND,
        )
    }

    fn read(json: &str) -> ShortcutOverrides {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn a_command_left_alone_has_its_default() {
        assert_eq!(
            ShortcutOverrides::default().keys(ShortcutCommand::SplitRight),
            Some(ShortcutCommand::SplitRight.default_combination())
        );
    }

    #[test]
    fn an_override_of_no_keys_leaves_the_command_none() {
        let mut overrides = ShortcutOverrides::default();
        overrides.set(Some(ShortcutOverride::NoKeys), ShortcutCommand::CloseFind);
        assert_eq!(overrides.keys(ShortcutCommand::CloseFind), None);
        assert_eq!(
            overrides.get(ShortcutCommand::CloseFind),
            Some(ShortcutOverride::NoKeys)
        );
    }

    #[test]
    fn setting_a_command_back_to_its_default_removes_the_override() {
        let mut overrides = ShortcutOverrides::default();
        let split = ShortcutCommand::SplitRight;
        overrides.set(Some(ShortcutOverride::Keys(command_and('\\'))), split);
        overrides.set(
            Some(ShortcutOverride::Keys(split.default_combination())),
            split,
        );
        assert!(overrides.is_empty());
        overrides.set(Some(ShortcutOverride::NoKeys), split);
        overrides.set(None, split);
        assert!(overrides.is_empty());
    }

    #[test]
    fn a_default_another_commands_override_holds_leaves_its_command_none() {
        let mut overrides = ShortcutOverrides::default();
        let split_down = ShortcutCommand::SplitDown.default_combination();
        overrides.set(
            Some(ShortcutOverride::Keys(split_down)),
            ShortcutCommand::QuickSwitcher,
        );
        assert_eq!(overrides.keys(ShortcutCommand::SplitDown), None);
        assert_eq!(
            overrides.command_holding(split_down),
            Some(ShortcutCommand::QuickSwitcher)
        );
    }

    #[test]
    fn a_fixed_command_keeps_its_keys() {
        let mut overrides = ShortcutOverrides::default();
        overrides.set(Some(ShortcutOverride::NoKeys), ShortcutCommand::Copy);
        assert!(overrides.is_empty());
        assert_eq!(
            overrides.keys(ShortcutCommand::Copy),
            Some(ShortcutCommand::Copy.default_combination())
        );
    }

    #[test]
    fn overrides_are_written_as_command_to_keys_with_blank_for_none() {
        let mut overrides = ShortcutOverrides::default();
        overrides.set(
            Some(ShortcutOverride::Keys(command_and('\\'))),
            ShortcutCommand::SplitRight,
        );
        overrides.set(Some(ShortcutOverride::NoKeys), ShortcutCommand::CloseFind);
        assert_eq!(
            serde_json::to_value(&overrides).unwrap(),
            json!({ "split-right": "cmd+backslash", "close-find": "" })
        );
        assert_eq!(read(&serde_json::to_string(&overrides).unwrap()), overrides);
    }

    #[test]
    fn blank_and_whitespace_read_as_no_keys() {
        let overrides = read(r#"{ "close-find": "", "find-next": " " }"#);
        assert_eq!(
            overrides.get(ShortcutCommand::CloseFind),
            Some(ShortcutOverride::NoKeys)
        );
        assert_eq!(
            overrides.get(ShortcutCommand::FindNext),
            Some(ShortcutOverride::NoKeys)
        );
    }

    #[test]
    fn an_unknown_command_or_unreadable_keys_costs_that_entry_alone() {
        let overrides = read(
            r#"{ "warp-drive": "cmd+k", "split-right": "hyper+k", "split-down": 3, "find-next": "cmd+k" }"#,
        );
        assert_eq!(overrides.get(ShortcutCommand::SplitRight), None);
        assert_eq!(overrides.get(ShortcutCommand::SplitDown), None);
        assert_eq!(
            overrides.get(ShortcutCommand::FindNext),
            Some(ShortcutOverride::Keys(command_and('k')))
        );
    }

    #[test]
    fn a_second_override_on_keys_an_earlier_one_holds_is_dropped() {
        let overrides =
            read(r#"{ "split-down": "cmd+k", "new-tab": "cmd+k", "find-next": "cmd+c" }"#);
        assert_eq!(
            overrides.get(ShortcutCommand::NewTab),
            Some(ShortcutOverride::Keys(command_and('k')))
        );
        assert_eq!(overrides.get(ShortcutCommand::SplitDown), None);
        assert_eq!(overrides.get(ShortcutCommand::FindNext), None);
    }

    #[test]
    fn keys_the_settings_page_would_refuse_are_dropped_on_load() {
        let overrides = read(
            r#"{ "split-right": "q", "split-down": "cmd+q", "find": "ctrl+c", "close-find": "alt+left" }"#,
        );
        assert!(overrides.is_empty());
    }

    #[test]
    fn spaces_around_a_hand_edited_spelling_are_ignored() {
        let overrides = read(r#"{ "split-right": " cmd+backslash " }"#);
        assert_eq!(
            overrides.get(ShortcutCommand::SplitRight),
            Some(ShortcutOverride::Keys(command_and('\\')))
        );
    }

    #[test]
    fn a_fixed_commands_override_is_dropped() {
        assert!(read(r#"{ "copy": "cmd+k", "undo": "cmd+u", "find": "cmd+j" }"#).is_empty());
    }

    #[test]
    fn a_value_that_is_not_an_object_fails_for_the_workspace_to_tolerate() {
        assert!(serde_json::from_str::<ShortcutOverrides>("[1]").is_err());
    }
}
