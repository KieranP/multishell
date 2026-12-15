mod confinement;
mod export;
mod trust;

use serde::Deserialize;
use serde_json::{Map, Value};

use super::choices::WorktreeSortOrder;
use super::project::ProjectAction;
use crate::shared::decoding::{lossy, tolerant};
use crate::shared::hex_digest::sha256_hex;
use crate::trimming::trimmed_of_all_whitespace_or_none;

pub use confinement::ConfinedPaths;
pub use export::SharedSettingsExport;
pub use trust::{TrustCovered, TrustCoveredField, TrustCoveredStart};

/// What a repository's `.multishell.json` ships for everyone who adds it: defaults under the
/// user's own, what it runs or names on disk waiting for trust. See Docs/design/settings.md.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SharedProjectSettings {
    /// These three keep blank, their only spelling for "none"; absent leaves
    /// the user's value standing. Every reader trims.
    pub worktree_directory: Option<String>,
    pub branch_prefix: Option<String>,
    pub default_branch: Option<String>,
    pub auto_starts_agent: Option<bool>,
    pub auto_starts_agent_on_create: Option<bool>,
    pub opens_terminal_on_select: Option<bool>,
    pub opens_terminal_on_create: Option<bool>,
    pub pre_create_hook: Option<String>,
    pub post_create_hook: Option<String>,
    pub pre_delete_hook: Option<String>,
    pub post_delete_hook: Option<String>,
    /// Paths a new worktree links and copies; a repository may name only what
    /// is under it, and `confined` drops the rest.
    pub linked_paths: Option<String>,
    pub copied_paths: Option<String>,
    pub worktree_sort_order: Option<WorktreeSortOrder>,
    pub shows_active_worktrees_first: Option<bool>,
    pub icon_glyph: Option<String>,
    pub icon_tint: Option<i64>,
    /// In menu order, each name once; never empty.
    pub actions: Option<Vec<ProjectAction>>,
    /// Taken from the bytes read, as a trust answer is held against it.
    digest: Option<String>,
    /// For an export to put back.
    unread: export::UnreadParts,
}

impl SharedProjectSettings {
    pub const FILE_NAME: &str = ".multishell.json";

    /// A key of the wrong type costs that key, not the file a teammate committed;
    /// bytes that are not one JSON object fail.
    pub fn from_file_bytes(bytes: &[u8]) -> serde_json::Result<SharedProjectSettings> {
        // Read as an object first: a derived struct also takes a JSON array.
        let object: Map<String, Value> = serde_json::from_slice(bytes)?;
        let written: WrittenSharedSettings = serde_json::from_value(Value::Object(object.clone()))?;
        let read = SharedProjectSettings::from(written);
        Ok(SharedProjectSettings {
            digest: Some(sha256_hex(bytes)),
            unread: export::UnreadParts::of(object, &read),
            ..read
        })
    }

    /// The sha256 of the file's bytes; `None` for settings no file gave, which trust nothing.
    pub fn digest(&self) -> Option<&str> {
        self.digest.as_deref()
    }
}

/// The file's keys, Swift's own: the auto-start pair keeps the ones teams have committed.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WrittenSharedSettings {
    #[serde(default, deserialize_with = "tolerant")]
    worktree_directory: Option<String>,
    #[serde(default, deserialize_with = "tolerant")]
    branch_prefix: Option<String>,
    #[serde(default, deserialize_with = "tolerant")]
    default_branch: Option<String>,
    #[serde(rename = "autoStartAgent", default, deserialize_with = "tolerant")]
    auto_starts_agent: Option<bool>,
    #[serde(
        rename = "autoStartAgentOnCreate",
        default,
        deserialize_with = "tolerant"
    )]
    auto_starts_agent_on_create: Option<bool>,
    #[serde(default, deserialize_with = "tolerant")]
    opens_terminal_on_select: Option<bool>,
    #[serde(default, deserialize_with = "tolerant")]
    opens_terminal_on_create: Option<bool>,
    #[serde(default, deserialize_with = "tolerant")]
    pre_create_hook: Option<String>,
    #[serde(default, deserialize_with = "tolerant")]
    post_create_hook: Option<String>,
    #[serde(default, deserialize_with = "tolerant")]
    pre_delete_hook: Option<String>,
    #[serde(default, deserialize_with = "tolerant")]
    post_delete_hook: Option<String>,
    #[serde(default, deserialize_with = "tolerant")]
    linked_paths: Option<String>,
    #[serde(default, deserialize_with = "tolerant")]
    copied_paths: Option<String>,
    #[serde(default, deserialize_with = "tolerant")]
    worktree_sort_order: Option<WorktreeSortOrder>,
    #[serde(default, deserialize_with = "tolerant")]
    shows_active_worktrees_first: Option<bool>,
    #[serde(default, deserialize_with = "tolerant")]
    icon_glyph: Option<String>,
    #[serde(default, deserialize_with = "tolerant")]
    icon_tint: Option<i64>,
    #[serde(default, deserialize_with = "lossy")]
    actions: Vec<ProjectAction>,
}

impl From<WrittenSharedSettings> for SharedProjectSettings {
    fn from(written: WrittenSharedSettings) -> SharedProjectSettings {
        // Blank is absent where "none" and "no opinion" come to the same
        // thing: a blank hook is no script to trust, a blank list links nothing.
        let non_blank = |text: Option<String>| {
            text.filter(|it| trimmed_of_all_whitespace_or_none(it).is_some())
        };
        let actions = ProjectAction::uniquely_named(written.actions);
        SharedProjectSettings {
            worktree_directory: written.worktree_directory,
            branch_prefix: written.branch_prefix,
            default_branch: written.default_branch,
            auto_starts_agent: written.auto_starts_agent,
            auto_starts_agent_on_create: written.auto_starts_agent_on_create,
            opens_terminal_on_select: written.opens_terminal_on_select,
            opens_terminal_on_create: written.opens_terminal_on_create,
            pre_create_hook: non_blank(written.pre_create_hook),
            post_create_hook: non_blank(written.post_create_hook),
            pre_delete_hook: non_blank(written.pre_delete_hook),
            post_delete_hook: non_blank(written.post_delete_hook),
            linked_paths: non_blank(written.linked_paths),
            copied_paths: non_blank(written.copied_paths),
            worktree_sort_order: written.worktree_sort_order,
            shows_active_worktrees_first: written.shows_active_worktrees_first,
            icon_glyph: non_blank(written.icon_glyph),
            icon_tint: written.icon_tint,
            actions: (!actions.is_empty()).then_some(actions),
            digest: None,
            unread: export::UnreadParts::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::project::action_samples::{migrate, serve};
    use super::*;

    fn read(json: &str) -> SharedProjectSettings {
        SharedProjectSettings::from_file_bytes(json.as_bytes()).unwrap()
    }

    fn fields_alone(settings: SharedProjectSettings) -> SharedProjectSettings {
        SharedProjectSettings {
            digest: None,
            unread: export::UnreadParts::default(),
            ..settings
        }
    }

    #[test]
    fn every_key_the_swift_build_wrote_is_read_under_its_own_name() {
        let shared = read(
            r#"{
                "worktreeDirectory": ".worktrees", "branchPrefix": "team/",
                "defaultBranch": "develop", "autoStartAgent": true,
                "autoStartAgentOnCreate": false, "opensTerminalOnSelect": true,
                "opensTerminalOnCreate": false, "preCreateHook": "a", "postCreateHook": "b",
                "preDeleteHook": "c", "postDeleteHook": "d", "linkedPaths": "node_modules",
                "copiedPaths": ".env", "worktreeSortOrder": "createdOldestFirst",
                "showsActiveWorktreesFirst": false, "iconGlyph": "star", "iconTint": 3,
                "actions": [{ "name": "Start Server", "command": "npm run dev" }]
            }"#,
        );
        assert_eq!(
            fields_alone(shared),
            SharedProjectSettings {
                worktree_directory: Some(".worktrees".to_owned()),
                branch_prefix: Some("team/".to_owned()),
                default_branch: Some("develop".to_owned()),
                auto_starts_agent: Some(true),
                auto_starts_agent_on_create: Some(false),
                opens_terminal_on_select: Some(true),
                opens_terminal_on_create: Some(false),
                pre_create_hook: Some("a".to_owned()),
                post_create_hook: Some("b".to_owned()),
                pre_delete_hook: Some("c".to_owned()),
                post_delete_hook: Some("d".to_owned()),
                linked_paths: Some("node_modules".to_owned()),
                copied_paths: Some(".env".to_owned()),
                worktree_sort_order: Some(WorktreeSortOrder::CreatedOldestFirst),
                shows_active_worktrees_first: Some(false),
                icon_glyph: Some("star".to_owned()),
                icon_tint: Some(3),
                actions: Some(vec![serve()]),
                digest: None,
                unread: export::UnreadParts::default(),
            }
        );
    }

    #[test]
    fn the_auto_start_pair_is_read_only_under_the_keys_teams_committed() {
        let shared = read(r#"{ "autoStartsAgent": true, "autoStartsAgentOnCreate": true }"#);
        assert_eq!(shared.auto_starts_agent, None);
        assert_eq!(shared.auto_starts_agent_on_create, None);
    }

    #[test]
    fn every_key_is_optional_and_a_wrong_type_costs_that_key_alone() {
        let shared = read(
            r#"{ "branchPrefix": "team/", "iconTint": "blue", "postCreateHook": ["npm"], "iconGlyph": "🚀" }"#,
        );
        assert_eq!(shared.branch_prefix.as_deref(), Some("team/"));
        assert_eq!((shared.icon_tint, shared.post_create_hook), (None, None));
        assert_eq!(shared.icon_glyph.as_deref(), Some("🚀"));
        assert_eq!(fields_alone(read("{}")), SharedProjectSettings::default());
        assert_eq!(
            fields_alone(read(r#"{ "branchPrefix": null }"#)),
            SharedProjectSettings::default()
        );
    }

    #[test]
    fn bytes_that_are_not_one_json_object_fail_the_file() {
        for text in [
            "[1, 2]",
            "3",
            "\"text\"",
            "null",
            "not json",
            "",
            "{ \"a\": 1 } {}",
        ] {
            assert!(
                SharedProjectSettings::from_file_bytes(text.as_bytes()).is_err(),
                "{text:?}"
            );
        }
    }

    #[test]
    fn a_blank_hook_list_or_glyph_reads_as_absent() {
        let shared = read(
            r#"{ "preCreateHook": "", "postCreateHook": "  ", "preDeleteHook": "\n",
                 "linkedPaths": "", "copiedPaths": " \t", "iconGlyph": "" }"#,
        );
        assert_eq!(fields_alone(shared), SharedProjectSettings::default());
    }

    #[test]
    fn a_blank_worktree_field_is_an_opinion_and_not_an_absence() {
        let shared =
            read(r#"{ "worktreeDirectory": "  ", "branchPrefix": "", "defaultBranch": "" }"#);
        assert_eq!(shared.worktree_directory.as_deref(), Some("  "));
        assert_eq!(shared.branch_prefix.as_deref(), Some(""));
        assert_eq!(shared.default_branch.as_deref(), Some(""));
    }

    #[test]
    fn an_order_this_build_does_not_know_costs_that_key_alone() {
        let shared = read(r#"{ "worktreeSortOrder": "byMergeState", "branchPrefix": "team/" }"#);
        assert_eq!(shared.worktree_sort_order, None);
        assert_eq!(shared.branch_prefix.as_deref(), Some("team/"));
        assert_eq!(
            read(r#"{ "worktreeSortOrder": 3 }"#).worktree_sort_order,
            None
        );
        let wrong_flag = read(
            r#"{ "showsActiveWorktreesFirst": "yes", "worktreeSortOrder": "createdOldestFirst" }"#,
        );
        assert_eq!(wrong_flag.shows_active_worktrees_first, None);
        assert_eq!(
            wrong_flag.worktree_sort_order,
            Some(WorktreeSortOrder::CreatedOldestFirst)
        );
    }

    #[test]
    fn a_flag_of_the_wrong_type_costs_that_flag_alone() {
        let shared = read(r#"{ "autoStartAgent": "yes", "opensTerminalOnCreate": false }"#);
        assert_eq!(shared.auto_starts_agent, None);
        assert_eq!(shared.opens_terminal_on_create, Some(false));
    }

    #[test]
    fn a_files_actions_read_in_order_and_a_blank_broken_or_repeated_entry_costs_itself_alone() {
        let shared = read(
            r#"{ "actions": [
                { "name": "Start Server", "command": "npm run dev" },
                { "name": "  ", "command": "true" },
                { "name": "Broken" },
                "not an action",
                { "name": "Run Migrations", "command": "bin/rails db:migrate" },
                { "name": "Start Server", "command": "a second claim on the name" }
            ] }"#,
        );
        assert_eq!(shared.actions, Some(vec![serve(), migrate()]));
    }

    #[test]
    fn actions_that_are_not_a_list_cost_the_key_and_an_empty_list_is_absent() {
        assert_eq!(read(r#"{ "actions": "x" }"#).actions, None);
        assert_eq!(read(r#"{ "actions": [] }"#).actions, None);
        assert_eq!(read(r#"{ "actions": [{ "name": " " }] }"#).actions, None);
    }

    #[test]
    fn the_digest_is_of_the_exact_bytes_so_any_edit_is_another_file() {
        let tight = br#"{"postCreateHook":"npm ci"}"#;
        let spaced = br#"{ "postCreateHook": "npm ci" }"#;
        let first = SharedProjectSettings::from_file_bytes(tight).unwrap();
        let second = SharedProjectSettings::from_file_bytes(spaced).unwrap();
        assert_eq!(first.digest(), Some(sha256_hex(tight).as_str()));
        assert_ne!(first.digest(), second.digest());
        assert_eq!(fields_alone(first), fields_alone(second));
        assert_eq!(SharedProjectSettings::default().digest(), None);
    }
}
