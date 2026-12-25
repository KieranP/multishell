//! A project's settings written out as its repository's file, what a teammate
//! wrote that this build cannot read kept; see docs/design/settings/values-and-trust.md.

use std::collections::HashMap;

use serde_json::{Map, Value};

use super::SharedProjectSettings;
use super::trust::{TrustCoveredField, TrustCoveredStart};
use crate::model::settings::icon_tint::IconTint;
use crate::model::settings::{ProjectAction, ProjectSettings};
use crate::shared::hex_digest::sha256_hex;
use crate::shared::json::file_bytes;
use crate::trimming::trimmed_of_all_whitespace_or_none;

const ACTIONS_KEY: &str = "actions";

/// What the file holds past what its fields would write back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct UnreadParts {
    /// Keys this build has no field for, and values it could not read.
    keys: Map<String, Value>,
    /// The action entries as written, where they say more than `actions`.
    action_entries: Option<Vec<Value>>,
}

impl UnreadParts {
    pub(super) fn of(
        file: Map<String, Value>,
        read: &SharedProjectSettings,
    ) -> serde_json::Result<UnreadParts> {
        let fields = read.fields()?;
        let action_entries = match file.get(ACTIONS_KEY) {
            Some(Value::Array(entries)) if *entries != read.own_action_entries() => {
                Some(entries.clone())
            }
            _ => None,
        };
        Ok(UnreadParts {
            keys: file
                .into_iter()
                .filter(|(key, _)| !fields.contains_key(key))
                .collect(),
            action_entries,
        })
    }
}

/// The bytes to write, and the answer to hold against them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharedSettingsExport {
    pub text: String,
    pub digest: String,
    /// `None` leaves the question to be asked, or the file asking for nothing.
    pub trust_answer: Option<bool>,
}

impl ProjectSettings {
    /// The settings in force over `file`, which is as written and not as
    /// confined: a list a teammate wrote goes back whole.
    pub fn exported_over(
        &self,
        file: Option<&SharedProjectSettings>,
    ) -> serde_json::Result<SharedSettingsExport> {
        let in_force = SharedProjectSettings::exporting(self.layered(file));
        let kept = in_force.carrying_over(file);
        let text = String::from_utf8_lossy(&file_bytes(&kept.file_object()?)?).into_owned();
        // Every word the user's own answers itself; else the answer about the
        // file this rewrites travels.
        let trust_answer = match in_force.owns_everything_trust_covers_in(&kept) {
            true => Some(true),
            false => file.and_then(|it| self.trust_decision_about(it)),
        };
        Ok(SharedSettingsExport {
            digest: sha256_hex(text.as_bytes()),
            trust_answer: trust_answer.filter(|_| kept.asks_for_trust()),
            text,
        })
    }
}

impl SharedProjectSettings {
    fn exporting(settings: ProjectSettings) -> SharedProjectSettings {
        let icon_tint = settings.icon_tint().and_then(IconTint::of_slot);
        let script =
            |text: String| Some(text).filter(|it| trimmed_of_all_whitespace_or_none(it).is_some());
        let actions: Vec<ProjectAction> = settings
            .actions
            .into_iter()
            .filter(ProjectAction::is_filled_in)
            .collect();
        SharedProjectSettings {
            worktree_directory: settings.worktree_directory,
            branch_prefix: settings.branch_prefix,
            default_branch: settings.default_branch,
            auto_starts_agent: settings.auto_starts_agent,
            auto_starts_agent_on_create: settings.auto_starts_agent_on_create,
            opens_terminal_on_select: settings.opens_terminal_on_select,
            opens_terminal_on_create: settings.opens_terminal_on_create,
            pre_create_hook: script(settings.pre_create_hook),
            post_create_hook: script(settings.post_create_hook),
            pre_delete_hook: script(settings.pre_delete_hook),
            post_delete_hook: script(settings.post_delete_hook),
            linked_paths: script(settings.linked_paths),
            copied_paths: script(settings.copied_paths),
            worktree_sort_order: settings.worktree_sort_order,
            shows_active_worktrees_first: settings.shows_active_worktrees_first,
            icon_glyph: settings.icon_glyph,
            icon_tint,
            actions: (!actions.is_empty()).then_some(actions),
            ..SharedProjectSettings::default()
        }
    }

    /// Over what `file` asks trust for and what this build could not read:
    /// out of force, neither is the user's to drop.
    fn carrying_over(&self, file: Option<&SharedProjectSettings>) -> SharedProjectSettings {
        let mut kept = self.clone();
        let Some(file) = file else {
            return kept;
        };
        for &field in TrustCoveredField::ALL {
            if kept.covered_field(field).is_none() {
                *kept.covered_field_mut(field) = file.covered_field(field).clone();
            }
        }
        for &start in TrustCoveredStart::ALL {
            if kept.covered_start(start).is_none() {
                *kept.covered_start_mut(start) = *file.covered_start(start);
            }
        }
        let both = kept.actions.take().into_iter().flatten();
        let actions = ProjectAction::uniquely_named(
            both.chain(file.actions.iter().flatten().cloned()).collect(),
        );
        kept.actions = (!actions.is_empty()).then_some(actions);
        kept.unread = file.unread.clone();
        kept
    }

    /// An entry this build cannot read is a teammate's word a newer one runs.
    fn owns_everything_trust_covers_in(&self, kept: &SharedProjectSettings) -> bool {
        let own = self.own_action_entries();
        let (mine, all) = (self.trust_covered(), kept.trust_covered());
        mine.fields == all.fields
            && mine.starts == all.starts
            && kept.action_entries().iter().all(|it| own.contains(it))
            && !(kept.actions.is_none() && kept.unread.keys.contains_key(ACTIONS_KEY))
    }

    fn file_object(&self) -> serde_json::Result<Map<String, Value>> {
        let mut object = self.unread.keys.clone();
        object.extend(self.fields()?);
        if self.actions.is_some() {
            object.insert(ACTIONS_KEY.to_owned(), Value::Array(self.action_entries()));
        }
        Ok(object)
    }

    /// The keys the fields write, gaps left out.
    fn fields(&self) -> serde_json::Result<Map<String, Value>> {
        let mut fields: Map<String, Value> = serde_json::from_value(serde_json::to_value(self)?)?;
        fields.retain(|_, value| !value.is_null());
        Ok(fields)
    }

    fn own_action_entries(&self) -> Vec<Value> {
        self.actions
            .iter()
            .flatten()
            .map(|it| serde_json::json!({ "name": it.name, "command": it.command }))
            .collect()
    }

    /// Each action over the file's entry of its name, keeping that entry's
    /// other keys, then the entries this build cannot read.
    fn action_entries(&self) -> Vec<Value> {
        let own = self.own_action_entries();
        let Some(written) = &self.unread.action_entries else {
            return own;
        };
        let names: Vec<&str> = self
            .actions
            .iter()
            .flatten()
            .map(|it| it.name.as_str())
            .collect();
        let mut written_by_name: HashMap<&str, &Map<String, Value>> = HashMap::new();
        let mut unread: Vec<Value> = Vec::new();
        for entry in written {
            let named = entry.as_object().and_then(|fields| {
                let name = trimmed_of_all_whitespace_or_none(fields.get("name")?.as_str()?)?;
                (names.contains(&name) && !written_by_name.contains_key(name))
                    .then_some((name, fields))
            });
            match named {
                Some((name, fields)) => {
                    written_by_name.insert(name, fields);
                }
                None => unread.push(entry.clone()),
            }
        }
        let merged = names.iter().zip(own).map(|(name, mine)| {
            let (Some(fields), Value::Object(mine)) = (written_by_name.get(name), &mine) else {
                return mine;
            };
            let mut merged = (*fields).clone();
            merged.extend(mine.clone());
            Value::Object(merged)
        });
        merged.chain(unread).collect()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::model::settings::WorktreeSettings;

    fn file(json: &Value) -> SharedProjectSettings {
        SharedProjectSettings::from_file_bytes(json.to_string().as_bytes()).unwrap()
    }

    fn written(export: &SharedSettingsExport) -> Value {
        serde_json::from_str(&export.text).unwrap()
    }

    fn own(prefix: &str, hook: &str) -> ProjectSettings {
        let mut settings = ProjectSettings::default();
        settings.branch_prefix = Some(prefix.to_owned());
        settings.post_create_hook = hook.to_owned();
        settings
    }

    #[test]
    fn a_first_export_writes_only_what_is_set_and_trusts_the_users_own_words() {
        let mut settings = own("kp/", "npm ci");
        settings.actions = vec![
            ProjectAction::new("Serve", "bin/dev"),
            ProjectAction::new("", ""),
        ];

        let export = settings.exported_over(None).unwrap();

        assert_eq!(
            written(&export),
            json!({ "branchPrefix": "kp/", "postCreateHook": "npm ci",
                    "actions": [{ "name": "Serve", "command": "bin/dev" }] })
        );
        assert_eq!(export.trust_answer, Some(true));
        let read = SharedProjectSettings::from_file_bytes(export.text.as_bytes()).unwrap();
        assert_eq!(read.digest(), Some(export.digest.as_str()));
    }

    #[test]
    fn keys_values_and_action_entries_this_build_cannot_read_go_back_as_written() {
        let file = file(&json!({
            "newerKey": { "a": [1, null] }, "branchPrefix": 12, "iconTint": "red",
            "actions": [{ "name": "Serve", "command": "old", "icon": "bolt" },
                        { "name": "Newer", "steps": [] }]
        }));
        let mut settings = own("kp/", "");
        settings.actions = vec![ProjectAction::new("Serve", "bin/dev")];

        let export = settings.exported_over(Some(&file)).unwrap();

        assert_eq!(
            written(&export),
            json!({
                "newerKey": { "a": [1, null] }, "branchPrefix": "kp/", "iconTint": "red",
                "actions": [{ "name": "Serve", "command": "bin/dev", "icon": "bolt" },
                            { "name": "Newer", "steps": [] }]
            })
        );
        assert_eq!(export.trust_answer, None);
    }

    #[test]
    fn every_key_of_a_trusted_file_goes_back_under_its_own_name() {
        let every_key = json!({
            "worktreeDirectory": ".worktrees", "branchPrefix": "team/",
            "defaultBranch": "develop", "autoStartAgent": true,
            "autoStartAgentOnCreate": false, "opensTerminalOnSelect": true,
            "opensTerminalOnCreate": false, "preCreateHook": "a", "postCreateHook": "b",
            "preDeleteHook": "c", "postDeleteHook": "d", "linkedPaths": "node_modules",
            "copiedPaths": ".env", "worktreeSortOrder": "createdOldestFirst",
            "showsActiveWorktreesFirst": false, "iconGlyph": "star", "iconTint": 3,
            "actions": [{ "name": "Start Server", "command": "npm run dev" }]
        });
        let file = file(&every_key);
        let mut settings = ProjectSettings::default();
        settings.record_trust_decision(file.digest().unwrap(), true);

        let export = settings.exported_over(Some(&file)).unwrap();

        assert_eq!(written(&export), every_key);
    }

    #[test]
    fn a_files_tint_number_off_the_palette_is_left_out_and_a_tint_of_another_type_stays() {
        for (tint, rewritten) in [
            (json!(15), Some(json!(15))),
            (json!(16), None),
            (json!(-1), None),
            (json!(-2), None),
            (json!(u64::MAX), Some(json!(u64::MAX))),
            (json!("red"), Some(json!("red"))),
        ] {
            let file = file(&json!({ "iconTint": tint, "branchPrefix": "team/" }));

            let export = own("kp/", "").exported_over(Some(&file)).unwrap();

            assert_eq!(
                written(&export).get("iconTint"),
                rewritten.as_ref(),
                "{tint}"
            );
        }
    }

    #[test]
    fn a_files_untrusted_words_are_kept_and_its_answer_travels_to_the_bytes_written() {
        let file = file(&json!({ "preDeleteHook": "exit 1", "autoStartAgent": true,
                                 "actions": [{ "name": "Migrate", "command": "rake" }] }));
        for answer in [None, Some(false)] {
            let mut settings = own("kp/", "npm ci");
            if let Some(answer) = answer {
                settings.record_trust_decision(file.digest().unwrap(), answer);
            }

            let export = settings.exported_over(Some(&file)).unwrap();

            assert_eq!(
                written(&export),
                json!({ "preDeleteHook": "exit 1", "autoStartAgent": true, "branchPrefix": "kp/",
                        "postCreateHook": "npm ci",
                        "actions": [{ "name": "Migrate", "command": "rake" }] })
            );
            assert_eq!(export.trust_answer, answer);
        }
    }

    #[test]
    fn a_trusted_file_stays_trusted_once_rewritten() {
        let file = file(&json!({ "preDeleteHook": "exit 1" }));
        let mut settings = own("kp/", "npm ci");
        settings.record_trust_decision(file.digest().unwrap(), true);

        let export = settings.exported_over(Some(&file)).unwrap();

        assert_eq!(export.trust_answer, Some(true));
        assert_ne!(Some(export.digest.as_str()), file.digest());
    }

    #[test]
    fn actions_no_build_here_can_read_are_never_trusted_as_the_users_own() {
        let file = file(&json!({ "actions": [{ "name": "Newer", "steps": [] }] }));

        let export = own("kp/", "npm ci").exported_over(Some(&file)).unwrap();

        assert_eq!(export.trust_answer, None);
        assert_eq!(
            written(&export)["actions"],
            json!([{ "name": "Newer", "steps": [] }])
        );
    }

    #[test]
    fn the_users_own_actions_are_wholly_theirs_in_any_order_and_not_beside_a_teammates() {
        let file = file(
            &json!({ "actions": [{ "name": "Migrate", "command": "rake" },
                                             { "name": "Serve", "command": "bin/dev" }] }),
        );
        let serve = ProjectAction::new("Serve", "bin/dev");
        let mut settings = ProjectSettings::default();
        let mut trust_answer = |actions: Vec<ProjectAction>| {
            settings.actions = actions;
            settings.exported_over(Some(&file)).unwrap().trust_answer
        };

        let both = vec![serve.clone(), ProjectAction::new("Migrate", "rake")];
        assert_eq!(trust_answer(both), Some(true));
        assert_eq!(trust_answer(vec![serve]), None);
    }

    #[test]
    fn an_own_action_is_written_over_an_entry_of_its_name_this_build_cannot_read() {
        let file = file(&json!({ "actions": [{ "name": " Deploy ", "steps": ["a"] }] }));
        let mut settings = ProjectSettings::default();
        settings.actions = vec![ProjectAction::new("Deploy", "make deploy")];

        let export = settings.exported_over(Some(&file)).unwrap();

        assert_eq!(
            written(&export)["actions"],
            json!([{ "name": "Deploy", "command": "make deploy", "steps": ["a"] }])
        );
    }

    #[test]
    fn a_blank_override_is_written_and_still_stands_over_the_readers_global() {
        let export = own("", "").exported_over(None).unwrap();
        assert_eq!(written(&export), json!({ "branchPrefix": "" }));

        let read = SharedProjectSettings::from_file_bytes(export.text.as_bytes()).unwrap();
        let globals = WorktreeSettings {
            branch_prefix: "kp/".to_owned(),
            ..WorktreeSettings::default()
        };
        let in_force = ProjectSettings::default()
            .layered(Some(&read))
            .effective_worktree_settings(&globals);
        assert_eq!(in_force.branch_prefix, "");
    }

    #[test]
    fn an_export_that_asks_for_nothing_carries_no_answer() {
        let export = own("kp/", " ").exported_over(None).unwrap();

        assert_eq!(written(&export), json!({ "branchPrefix": "kp/" }));
        assert_eq!(export.trust_answer, None);
    }
}
