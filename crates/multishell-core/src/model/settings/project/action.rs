use std::collections::BTreeMap;

use serde::de::Error as _;
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};
use uuid::Uuid;

use super::super::shortcuts::{KeyCombination, ShortcutPlatform};
use crate::trimming::trimmed_of_all_whitespace_or_none;

/// A command a project's worktrees keep needing, such as Start Server, run on request in a
/// tab of its own; see Docs/design/actions.md. Saved as its name and command only.
#[derive(Clone, Debug, Serialize)]
pub struct ProjectAction {
    /// The Actions page's row, kept through an edit so its fields keep
    /// focus. Never saved, and no part of what makes two actions equal.
    #[serde(skip)]
    pub row: Uuid,
    pub name: String,
    /// An sh script, run as a hook runs, the worktree's values in variables.
    pub command: String,
}

impl ProjectAction {
    pub fn new(name: impl Into<String>, command: impl Into<String>) -> ProjectAction {
        ProjectAction {
            row: Uuid::new_v4(),
            name: name.into(),
            command: command.into(),
        }
    }

    /// A row added blank has none until named, so takes no keys yet.
    pub fn has_name(&self) -> bool {
        trimmed_of_all_whitespace_or_none(&self.name).is_some()
    }

    /// Whether it has a name and a command: a row the Actions page has not
    /// filled in yet runs nothing and is never exported.
    pub fn is_filled_in(&self) -> bool {
        self.has_name() && trimmed_of_all_whitespace_or_none(&self.command).is_some()
    }

    /// The first of each name, in order: a repeated name stands for nothing
    /// a second time.
    pub(crate) fn uniquely_named(actions: Vec<ProjectAction>) -> Vec<ProjectAction> {
        let mut seen = std::collections::HashSet::new();
        actions
            .into_iter()
            .filter(|it| seen.insert(it.name.clone()))
            .collect()
    }
}

impl PartialEq for ProjectAction {
    fn eq(&self, other: &ProjectAction) -> bool {
        self.name == other.name && self.command == other.command
    }
}

impl Eq for ProjectAction {}

/// A blank name or command fails, so a list's lossy read drops that entry:
/// neither can be shown or run. The name is read trimmed.
impl<'de> Deserialize<'de> for ProjectAction {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Saved {
            name: String,
            command: String,
        }
        let saved = Saved::deserialize(deserializer)?;
        let name = trimmed_of_all_whitespace_or_none(&saved.name)
            .filter(|_| trimmed_of_all_whitespace_or_none(&saved.command).is_some())
            .ok_or_else(|| D::Error::custom("an action needs a name and a command"))?;
        Ok(ProjectAction::new(name, saved.command))
    }
}

/// The keys the user gave a project's actions, by name; the repository's file carries none.
/// Saved as an object of name to keys, `"Start Server": "ctrl+alt+s"`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActionShortcuts {
    entries: BTreeMap<String, KeyCombination>,
}

impl ActionShortcuts {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn keys(&self, name: &str) -> Option<KeyCombination> {
        self.entries.get(name).copied()
    }

    /// The action whose keys these are, if any.
    pub fn name_holding(&self, keys: KeyCombination) -> Option<&str> {
        self.entries
            .iter()
            .find(|(_, it)| **it == keys)
            .map(|(name, _)| name.as_str())
    }

    /// Keys another action held move here, so no two actions share them.
    pub fn set(&mut self, keys: Option<KeyCombination>, name: &str) {
        match keys {
            Some(keys) => {
                self.entries.retain(|_, it| *it != keys);
                self.entries.insert(name.to_owned(), keys);
            }
            None => {
                self.entries.remove(name);
            }
        }
    }

    /// A renamed action keeps its keys, unless the new name holds keys already: those are a
    /// `.multishell.json` action's, which the renamed one now stands in for.
    pub fn rename(&mut self, old: &str, new: &str) {
        if old == new || self.entries.contains_key(new) {
            return;
        }
        if let Some(keys) = self.entries.remove(old) {
            self.entries.insert(new.to_owned(), keys);
        }
    }
}

impl Serialize for ActionShortcuts {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.entries.len()))?;
        for (name, keys) in &self.entries {
            map.serialize_entry(name, &keys.spelled())?;
        }
        map.end()
    }
}

/// Read entry by entry in name order, so a second claim on keys always
/// loses to the same one: unreadable or refused keys cost that entry alone.
impl<'de> Deserialize<'de> for ActionShortcuts {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let object = Map::<String, Value>::deserialize(deserializer)?;
        let mut names: Vec<&String> = object.keys().collect();
        names.sort();
        let mut shortcuts = ActionShortcuts::default();
        for name in names {
            let Some(keys) = object[name]
                .as_str()
                .and_then(KeyCombination::from_spelling)
            else {
                continue;
            };
            if keys.refusal(ShortcutPlatform::CURRENT).is_none()
                && shortcuts.name_holding(keys).is_none()
            {
                shortcuts.set(Some(keys), name);
            }
        }
        Ok(shortcuts)
    }
}

#[cfg(test)]
pub(crate) mod samples {
    use super::ProjectAction;

    pub(crate) fn serve() -> ProjectAction {
        ProjectAction::new("Start Server", "npm run dev")
    }

    pub(crate) fn migrate() -> ProjectAction {
        ProjectAction::new("Run Migrations", "bin/rails db:migrate")
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::shortcuts::{ShortcutKey, ShortcutModifiers};
    use super::samples::serve;
    use super::*;

    fn control_option_s() -> KeyCombination {
        KeyCombination::new(
            ShortcutKey::Character('s'),
            ShortcutModifiers::CONTROL.with_option(),
        )
    }

    #[test]
    fn a_blank_name_or_command_is_no_action_and_a_name_is_read_trimmed() {
        let read = |json: &str| serde_json::from_str::<ProjectAction>(json);
        assert!(read(r#"{ "name": " ", "command": "true" }"#).is_err());
        assert!(read(r#"{ "name": "Serve", "command": "\n" }"#).is_err());
        assert_eq!(
            read(r#"{ "name": " Serve ", "command": "bin/dev" }"#).unwrap(),
            ProjectAction::new("Serve", "bin/dev")
        );
    }

    #[test]
    fn a_row_is_filled_in_only_with_a_name_and_a_command() {
        assert!(ProjectAction::new("Serve", "").has_name());
        assert!(!ProjectAction::new(" ", "bin/dev").has_name());
        assert!(serve().is_filled_in());
        assert!(!ProjectAction::new("New Action", " ").is_filled_in());
        assert!(!ProjectAction::new("", "bin/dev").is_filled_in());
    }

    #[test]
    fn an_edited_action_keeps_its_row_but_equality_ignores_it() {
        let action = ProjectAction::new("", "");
        let edited = ProjectAction {
            name: "Serve".to_owned(),
            command: "bin/dev".to_owned(),
            ..action.clone()
        };
        assert_eq!(edited.row, action.row);
        assert_eq!(edited, ProjectAction::new("Serve", "bin/dev"));
        assert_ne!(ProjectAction::new("", "").row, action.row);
    }

    #[test]
    fn an_action_is_written_as_its_name_and_command_alone() {
        assert_eq!(
            serde_json::to_value(serve()).unwrap(),
            serde_json::json!({ "name": "Start Server", "command": "npm run dev" })
        );
    }

    #[test]
    fn keys_given_to_a_second_action_leave_the_first_with_none() {
        let mut shortcuts = ActionShortcuts::default();
        shortcuts.set(Some(control_option_s()), "Start Server");
        shortcuts.set(Some(control_option_s()), "Seed Database");
        assert_eq!(shortcuts.keys("Start Server"), None);
        assert_eq!(
            shortcuts.name_holding(control_option_s()),
            Some("Seed Database")
        );
    }

    #[test]
    fn a_renamed_action_keeps_its_keys_and_cleared_ones_are_free_again() {
        let mut shortcuts = ActionShortcuts::default();
        shortcuts.set(Some(control_option_s()), "Start Server");
        shortcuts.rename("Start Server", "Serve");
        assert_eq!(shortcuts.keys("Serve"), Some(control_option_s()));
        shortcuts.set(None, "Serve");
        assert_eq!(shortcuts, ActionShortcuts::default());
    }

    #[test]
    fn a_rename_onto_a_name_with_keys_of_its_own_keeps_those() {
        let mut shortcuts = ActionShortcuts::default();
        let other = KeyCombination::new(ShortcutKey::Function(6), ShortcutModifiers::NONE);
        shortcuts.set(Some(control_option_s()), "Mine");
        shortcuts.set(Some(other), "Theirs");
        shortcuts.rename("Mine", "Theirs");
        assert_eq!(shortcuts.keys("Theirs"), Some(other));
        assert_eq!(shortcuts.keys("Mine"), Some(control_option_s()));
    }

    #[test]
    fn read_back_each_entry_is_spelled_and_a_refused_or_second_claim_costs_that_entry_alone() {
        let decoded: ActionShortcuts = serde_json::from_str(
            r#"{
                "A Serve": "ctrl+alt+s",
                "B Seed": "ctrl+alt+s",
                "C Interrupt": "ctrl+c",
                "D Garbled": "cmd+nonsense",
                "E Number": 4
            }"#,
        )
        .unwrap();
        assert_eq!(decoded.keys("A Serve"), Some(control_option_s()));
        assert_eq!(decoded.keys("B Seed"), None);
        assert_eq!(decoded.keys("C Interrupt"), None);
        assert_eq!(
            serde_json::to_value(&decoded).unwrap(),
            serde_json::json!({ "A Serve": "ctrl+alt+s" })
        );
        let round_tripped: ActionShortcuts =
            serde_json::from_str(&serde_json::to_string(&decoded).unwrap()).unwrap();
        assert_eq!(round_tripped, decoded);
    }
}
