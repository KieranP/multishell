use std::collections::{BTreeMap, HashSet};

use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

use super::command::ShortcutCommand;
use super::key_combination::KeyCombination;
use super::platform::ShortcutPlatform;
use crate::trimming::trimmed_of_all_whitespace_or_none;

/// What the user chose for a command in place of its default: other keys,
/// or none, its menu item staying.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShortcutOverride {
    Keys(KeyCombination),
    NoKeys,
}

/// Only the commands whose keys the user changed, so a later build's new default reaches
/// the rest. Saved as command to keys, `"split-right": "cmd+backslash"`, blank for none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShortcutOverrides {
    /// Whose defaults the rest keep. Never saved: the file is its system's own.
    platform: ShortcutPlatform,
    entries: BTreeMap<ShortcutCommand, ShortcutOverride>,
}

impl ShortcutOverrides {
    /// No changes, over another system's defaults than this one's.
    pub fn on(platform: ShortcutPlatform) -> ShortcutOverrides {
        ShortcutOverrides {
            platform,
            entries: BTreeMap::new(),
        }
    }

    pub fn platform(&self) -> ShortcutPlatform {
        self.platform
    }

    pub fn default_keys(&self, command: ShortcutCommand) -> Option<KeyCombination> {
        command.default_keys(self.platform)
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn get(&self, command: ShortcutCommand) -> Option<ShortcutOverride> {
        self.entries.get(&command).copied()
    }

    /// The keys in force. A default another command's override now holds, as
    /// a later build's new default can be, leaves this command none.
    pub fn keys(&self, command: ShortcutCommand) -> Option<KeyCombination> {
        let default = self.default_keys(command);
        if command.is_fixed() {
            return default;
        }
        match self.entries.get(&command) {
            Some(ShortcutOverride::Keys(keys)) => Some(*keys),
            Some(ShortcutOverride::NoKeys) => None,
            None => default.filter(|default| {
                !self
                    .entries
                    .values()
                    .any(|it| *it == ShortcutOverride::Keys(*default))
            }),
        }
    }

    /// The command whose keys these are now, if any.
    pub(super) fn command_holding(&self, keys: KeyCombination) -> Option<ShortcutCommand> {
        ShortcutCommand::ALL
            .iter()
            .copied()
            .find(|it| self.keys(*it) == Some(keys))
            .or_else(|| ShortcutCommand::fixed_on(keys, self.platform))
    }

    /// `None`, or the default itself, puts the command back on its default.
    /// A fixed command keeps its keys.
    pub fn set(&mut self, chosen: Option<ShortcutOverride>, command: ShortcutCommand) {
        let default = match self.default_keys(command) {
            Some(keys) => ShortcutOverride::Keys(keys),
            None => ShortcutOverride::NoKeys,
        };
        let is_default = chosen == Some(default);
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

/// A non-object fails, for a tolerant read.
impl<'de> Deserialize<'de> for ShortcutOverrides {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let object = Map::<String, Value>::deserialize(deserializer)?;
        Ok(ShortcutOverrides::read(&object, ShortcutPlatform::CURRENT))
    }
}

impl ShortcutOverrides {
    /// In command order: an unknown command, bad or refused keys, or keys an
    /// earlier entry or a fixed command holds cost that entry alone.
    fn read(object: &Map<String, Value>, platform: ShortcutPlatform) -> ShortcutOverrides {
        let mut overrides = ShortcutOverrides::on(platform);
        let mut held: HashSet<KeyCombination> = HashSet::new();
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
            let is_free = keys.refusal(platform).is_none()
                && ShortcutCommand::fixed_on(keys, platform).is_none();
            if is_free && held.insert(keys) {
                overrides.set(Some(ShortcutOverride::Keys(keys)), command);
            }
        }
        overrides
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
        ShortcutOverrides::read(&serde_json::from_str(json).unwrap(), ShortcutPlatform::Mac)
    }

    #[test]
    fn a_command_left_alone_has_its_default() {
        assert_eq!(
            ShortcutOverrides::on(ShortcutPlatform::Mac).keys(ShortcutCommand::SplitRight),
            Some(
                ShortcutCommand::SplitRight
                    .default_keys(ShortcutPlatform::Mac)
                    .unwrap()
            )
        );
    }

    #[test]
    fn an_override_of_no_keys_leaves_the_command_none() {
        let mut overrides = ShortcutOverrides::on(ShortcutPlatform::Mac);
        overrides.set(Some(ShortcutOverride::NoKeys), ShortcutCommand::CloseFind);
        assert_eq!(overrides.keys(ShortcutCommand::CloseFind), None);
        assert_eq!(
            overrides.get(ShortcutCommand::CloseFind),
            Some(ShortcutOverride::NoKeys)
        );
    }

    #[test]
    fn setting_a_command_back_to_its_default_removes_the_override() {
        let mut overrides = ShortcutOverrides::on(ShortcutPlatform::Mac);
        let split = ShortcutCommand::SplitRight;
        overrides.set(Some(ShortcutOverride::Keys(command_and('\\'))), split);
        overrides.set(
            Some(ShortcutOverride::Keys(
                split.default_keys(ShortcutPlatform::Mac).unwrap(),
            )),
            split,
        );
        assert!(overrides.is_empty());
        overrides.set(Some(ShortcutOverride::NoKeys), split);
        overrides.set(None, split);
        assert!(overrides.is_empty());
    }

    #[test]
    fn a_default_another_commands_override_holds_leaves_its_command_none() {
        let mut overrides = ShortcutOverrides::on(ShortcutPlatform::Mac);
        let split_down = ShortcutCommand::SplitDown
            .default_keys(ShortcutPlatform::Mac)
            .unwrap();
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
        let mut overrides = ShortcutOverrides::on(ShortcutPlatform::Mac);
        overrides.set(Some(ShortcutOverride::NoKeys), ShortcutCommand::Copy);
        assert!(overrides.is_empty());
        assert_eq!(
            overrides.keys(ShortcutCommand::Copy),
            ShortcutCommand::Copy.default_keys(ShortcutPlatform::Mac)
        );
    }

    #[test]
    fn overrides_are_written_as_command_to_keys_with_blank_for_none() {
        let mut overrides = ShortcutOverrides::on(ShortcutPlatform::Mac);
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

    #[test]
    fn on_linux_a_panes_copy_and_a_file_tabs_find_are_held_by_their_fixed_commands() {
        let overrides = ShortcutOverrides::on(ShortcutPlatform::Linux);
        for (spelling, holder) in [
            ("ctrl+shift+c", ShortcutCommand::Copy),
            ("ctrl+shift+v", ShortcutCommand::Paste),
            ("ctrl+f", ShortcutCommand::Find),
            ("ctrl+shift+g", ShortcutCommand::FindNext),
        ] {
            let keys = KeyCombination::from_spelling(spelling).unwrap();
            assert_eq!(overrides.command_holding(keys), Some(holder), "{spelling}");
        }
    }

    #[test]
    fn a_command_with_no_default_is_unchanged_by_having_no_keys() {
        let mut overrides = ShortcutOverrides::on(ShortcutPlatform::Linux);
        overrides.set(Some(ShortcutOverride::NoKeys), ShortcutCommand::CloseFind);
        assert!(overrides.is_empty());
    }
}
