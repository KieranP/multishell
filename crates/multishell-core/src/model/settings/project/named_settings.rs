//! A project's settings by their state file key, as `multishell config
//! project` reads and writes them.

use serde_json::{Map, Value};

use super::ProjectSettings;

/// Not the trust answers, the app's own question to ask, nor the actions and
/// their keys, which the Actions page judges.
const SETTABLE_KEYS: [&str; 22] = [
    "agentFlags",
    "autoStartAgent",
    "autoStartAgentOnCreate",
    "branchPrefix",
    "copiedPaths",
    "defaultBranch",
    "defaultShell",
    "disabledIntegrations",
    "iconGlyph",
    "iconTint",
    "linkedPaths",
    "opensTerminalOnCreate",
    "opensTerminalOnSelect",
    "postCreateHook",
    "postDeleteHook",
    "preCreateHook",
    "preDeleteHook",
    "preferredAgentID",
    "sendConflictsToPreferredAgent",
    "showsActiveWorktreesFirst",
    "worktreeDirectory",
    "worktreeSortOrder",
];

impl ProjectSettings {
    pub fn is_settable_key(key: &str) -> bool {
        SETTABLE_KEYS.contains(&key)
    }

    /// Every settable key, null where the project follows the global.
    pub fn named_settings(&self) -> Map<String, Value> {
        let mut fields = self.encoded();
        SETTABLE_KEYS
            .into_iter()
            .map(|key| (key.to_owned(), fields.remove(key).unwrap_or(Value::Null)))
            .collect()
    }

    /// `null` hands the key back to the global; else the text as typed where
    /// the key takes text, or as JSON. `None` where it would not be kept as given.
    pub fn with_named_setting(&self, key: &str, text: &str) -> Option<ProjectSettings> {
        if !Self::is_settable_key(key) {
            return None;
        }
        let candidates = match text {
            "null" => vec![Value::Null],
            _ => std::iter::once(Value::from(text))
                .chain(serde_json::from_str(text))
                .collect(),
        };
        candidates
            .into_iter()
            .find_map(|value| self.with_encoded(key, value))
    }

    /// A tolerant field reads a wrong type as unset, so what was read is
    /// compared with what was given.
    fn with_encoded(&self, key: &str, value: Value) -> Option<ProjectSettings> {
        let mut fields = self.encoded();
        match &value {
            Value::Null => fields.remove(key),
            _ => fields.insert(key.to_owned(), value.clone()),
        };
        let mut read: ProjectSettings = serde_json::from_value(Value::Object(fields)).ok()?;
        // The read drops an action row not filled in yet and renumbers the rest.
        read.actions = self.actions.clone();
        read.action_shortcuts = self.action_shortcuts.clone();
        let kept = read.encoded().remove(key).unwrap_or(Value::Null);
        if kept != value {
            return None;
        }
        read.put_disabled_integrations_in_order();
        Some(read)
    }

    fn encoded(&self) -> Map<String, Value> {
        match serde_json::to_value(self) {
            Ok(Value::Object(fields)) => fields,
            _ => Map::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{ProjectAction, ServiceIntegration};
    use super::*;

    fn set(key: &str, text: &str) -> Option<ProjectSettings> {
        ProjectSettings::default().with_named_setting(key, text)
    }

    #[test]
    fn a_key_following_the_global_is_null_and_the_apps_own_keys_are_left_out() {
        let named = ProjectSettings::default().named_settings();

        assert_eq!(named["autoStartAgent"], Value::Null);
        assert_eq!(named["preCreateHook"], Value::from(""));
        for key in ["sharedHooks", "actions", "actionShortcuts"] {
            assert!(!named.contains_key(key));
            assert!(set(key, "[]").is_none());
        }
    }

    #[test]
    fn text_is_kept_as_typed_where_the_key_takes_text_and_read_as_json_elsewhere() {
        assert_eq!(
            set("branchPrefix", "12").unwrap().branch_prefix.as_deref(),
            Some("12")
        );
        let quoted = "\"/Applications/My App/setup\"";
        assert_eq!(
            set("postCreateHook", quoted).unwrap().post_create_hook,
            quoted
        );
        assert_eq!(
            set("autoStartAgent", "true").unwrap().auto_starts_agent,
            Some(true)
        );
        assert_eq!(set("iconTint", "3").unwrap().icon_tint(), Some(3));
    }

    #[test]
    fn integrations_are_kept_once_each_and_in_the_order_the_page_writes_them() {
        let mut by_page = ProjectSettings::default();
        by_page.set_integration(ServiceIntegration::GitHub, false);
        by_page.set_integration(ServiceIntegration::CircleCi, false);

        let typed = r#"["github", "circleci", "github"]"#;
        assert_eq!(set("disabledIntegrations", typed), Some(by_page));
        assert!(set("disabledIntegrations", r#"["gitlab"]"#).is_none());
    }

    #[test]
    fn a_value_that_would_not_be_kept_is_refused() {
        for (key, text) in [
            ("autoStartAgent", "maybe"),
            ("worktreeSortOrder", "sideways"),
            ("iconTint", "-1e400"),
            ("iconTint", "99"),
            ("preCreateHook", "null"),
        ] {
            assert!(set(key, text).is_none(), "{key} {text}");
        }
    }

    #[test]
    fn null_hands_a_key_back_and_an_unfilled_action_row_is_kept() {
        let mut settings = ProjectSettings {
            auto_starts_agent: Some(true),
            ..ProjectSettings::default()
        };
        settings.actions.push(ProjectAction::new("", ""));
        let row = settings.actions[0].row;

        let written = settings
            .with_named_setting("autoStartAgent", "null")
            .unwrap();

        assert_eq!(written.auto_starts_agent, None);
        assert_eq!(written.actions[0].row, row);
    }
}
